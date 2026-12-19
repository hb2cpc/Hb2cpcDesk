use super::{
    is_personal_installed_copy, is_self_service_running,
    personal_install::start_installer_update, personal_service_installed,
    request_personal_service_stop, start_personal_service, ResultType,
};
use hbb_common::{
    anyhow::{anyhow, ensure},
    log,
    sysinfo::{Pid, System},
};
use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

/// Puts `package` in place of the single-file EXE this copy was started from and starts it. The
/// caller exits on success; the new launcher waits for that before it unpacks itself.
pub fn install_personal_update(package: &[u8]) -> ResultType<()> {
    if is_personal_installed_copy() {
        return start_installer_update(package);
    }
    let launcher = std::env::var_os("RUSTDESK_PERSONAL_LAUNCHER")
        .map(PathBuf::from)
        .filter(|path| path.is_file())
        .ok_or_else(|| anyhow!("the original EXE is missing"))?;
    let staged = stage(package, &launcher)?;
    let service = personal_service_installed() && is_self_service_running();
    let result = stop_service().and_then(|_| {
        close_other_windows();
        replace(&staged, &launcher)?;
        Command::new(&launcher).arg("--after-update").spawn()?;
        crate::tray::hide_personal_tray();
        Ok(())
    });
    if result.is_err() {
        discard(&staged);
        if service {
            start_personal_service();
        }
    }
    result
}

// Beside the EXE, so that the final rename stays on one volume and a folder that cannot be
// written to is noticed before anything is stopped.
fn stage(package: &[u8], launcher: &Path) -> ResultType<PathBuf> {
    let staged = launcher.with_extension("exe.new");
    let written = File::create(&staged).and_then(|mut file| {
        file.write_all(package)?;
        file.sync_all()
    });
    if let Err(err) = written {
        discard(&staged);
        return Err(err.into());
    }
    Ok(staged)
}

fn discard(staged: &Path) {
    if let Err(err) = fs::remove_file(staged) {
        if err.kind() != std::io::ErrorKind::NotFound {
            log::warn!("Cannot remove the staged update: {err}");
        }
    }
}

fn stop_service() -> ResultType<()> {
    request_personal_service_stop();
    for _ in 0..60 {
        if !is_self_service_running() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Err(anyhow!("the service did not stop"))
}

// Session windows run from the same unpacked EXE and would keep it from being replaced. The
// service's `--server` is left to finish its own cleanup. The path comes from the same list, since
// Windows can report another one than `current_exe()` for the same file.
fn close_other_windows() {
    let system = System::new_all();
    let me = Pid::from_u32(std::process::id());
    let Some(exe) = system.process(me).map(|process| process.exe()) else {
        log::warn!("Cannot look for other windows before the update");
        return;
    };
    for (pid, process) in system.processes() {
        if *pid != me
            && process.exe() == exe
            && process.cmd().get(1).map(String::as_str) != Some("--server")
            && !process.kill()
        {
            log::warn!("Cannot close process {pid} before the update");
        }
    }
}

fn replace(staged: &Path, launcher: &Path) -> ResultType<()> {
    let mut attempts = 0;
    // A virus scanner may still hold the file that was just written.
    while let Err(err) = fs::rename(staged, launcher) {
        attempts += 1;
        ensure!(attempts < 20, "cannot replace the EXE: {err}");
        std::thread::sleep(Duration::from_millis(250));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_new_version_takes_the_place_and_name_of_the_old_one() -> ResultType<()> {
        let dir = std::env::temp_dir().join(format!("hb2cpc-update-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        let launcher = dir.join("远程控制.exe");
        fs::write(&launcher, b"old")?;
        replace(&stage(b"new", &launcher)?, &launcher)?;
        let content = fs::read(&launcher)?;
        let files = fs::read_dir(&dir)?.count();
        fs::remove_dir_all(&dir)?;
        assert_eq!(content, b"new");
        assert_eq!(files, 1);
        Ok(())
    }
}
