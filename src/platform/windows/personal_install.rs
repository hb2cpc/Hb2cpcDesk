//! The installed form of the personal build: its files in Program Files, the shortcuts, the entry
//! in "Installed apps" and the service. The setup window (src/gui/installer.rs) runs as the user
//! and starts this same EXE elevated for the part that needs administrator rights.

use super::{
    installer_shell::{get_known_folder, run_elevated_and_wait, shortcut_bytes},
    is_self_service_running, maybe_auto_enable_unattended, personal_registered_install,
    personal_service_installed,
    personal_service_upgrade::paths_match,
    wide_string, ResultType, PERSONAL_AUTOSTART_VALUE,
};
use hbb_common::{
    allow_err,
    anyhow::{anyhow, ensure},
    directories_next::BaseDirs,
    log, rand,
    sysinfo::{Pid, System},
};
use std::{
    fs, io,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};
use windows::{
    core::PCWSTR,
    Win32::{
        Storage::FileSystem::{MoveFileExW, MOVEFILE_DELAY_UNTIL_REBOOT},
        UI::Shell::{
            FOLDERID_CommonPrograms, FOLDERID_Desktop, FOLDERID_ProgramFiles,
            FOLDERID_PublicDesktop,
        },
    },
};
use winreg::{enums::*, RegKey};

const APP: &str = crate::personal::APP_TITLE;
const EXE: &str = "Hb2cpcDesk.exe";
const SHORTCUT: &str = "Hb2cpcDesk.lnk";
/// The name before 1.0.
const OLD_SHORTCUT: &str = "Hb2cpcDesk 远程桌面.lnk";
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Hb2cpcDesk";
const APPLY: &str = "--setup-apply";
const REMOVE: &str = "--setup-remove";
const SERVICE: &str = "--setup-service";

pub fn personal_install_dir() -> ResultType<PathBuf> {
    Ok(get_known_folder(&FOLDERID_ProgramFiles)?.join(APP))
}

/// The installed program, if this computer has one.
pub fn personal_installed_exe() -> Option<PathBuf> {
    let exe = personal_install_dir().ok()?.join(EXE);
    exe.is_file().then_some(exe)
}

pub fn is_personal_installed_copy() -> bool {
    match (std::env::current_exe(), personal_installed_exe()) {
        (Ok(me), Some(exe)) => paths_match(&me, &exe),
        _ => false,
    }
}

/// The single-file EXE hands over to the installed program: the service only accepts a window that
/// runs from its own path. Returns true when this process should exit.
pub fn hand_over_to_installed_personal() -> bool {
    std::env::var_os("RUSTDESK_PERSONAL_LAUNCHER").is_some()
        && !crate::pe_host::use_native_ui()
        && !is_personal_installed_copy()
        && open_installed_personal(&std::env::args().skip(1).collect::<Vec<_>>())
}

/// Returns false when the program is not installed or does not start.
pub fn open_installed_personal(args: &[String]) -> bool {
    let Some(exe) = personal_installed_exe() else {
        return false;
    };
    // The removed variables describe the single-file launcher this process came from.
    let result = Command::new(exe)
        .args(args)
        .env_remove("RUSTDESK_PERSONAL_LAUNCHER")
        .env_remove(crate::common::PORTABLE_APPNAME_RUNTIME_ENV_KEY)
        .spawn();
    if let Err(err) = &result {
        log::error!("Cannot start the installed program: {err}");
    }
    result.is_ok()
}

/// Installs this copy's files, or removes the installed program, after one UAC prompt.
pub fn run_personal_setup(install: bool) -> Result<(), &'static str> {
    let command = if install { APPLY } else { REMOVE };
    let result = std::env::current_exe()
        .map_err(Into::into)
        .and_then(|exe| run_elevated_and_wait(&exe, command, false));
    match result {
        Ok(0) => {}
        Ok(_) => return Err("没有完成，请稍后重试"),
        Err(err) => {
            log::warn!("Setup did not get administrator rights: {err}");
            return Err("需要在授权窗口中选择“是”才能继续");
        }
    }
    if install {
        // What the single-file EXE unpacked; it does so again if it is ever used.
        if let Some(dirs) = BaseDirs::new() {
            allow_err!(remove_dir(&dirs.data_local_dir().join(APP)));
        }
    } else {
        remove_autostart();
    }
    Ok(())
}

fn remove_autostart() {
    let removed = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            KEY_SET_VALUE,
        )
        .and_then(|run| run.delete_value(PERSONAL_AUTOSTART_VALUE));
    allow_err!(ignore_missing(removed));
}

/// A running program cannot delete its own folder, so uninstalling continues from a copy in the
/// temporary folder. Returns true when this process should exit.
pub fn relocate_personal_uninstaller() -> bool {
    if !is_personal_installed_copy() {
        return false;
    }
    let started = std::env::current_exe().and_then(|me| {
        let dir = std::env::temp_dir().join(format!("{APP}-Uninstall-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        let copy = dir.join(EXE);
        fs::copy(me, &copy)?;
        Command::new(copy).arg("--setup-uninstall").spawn()
    });
    if let Err(err) = started {
        log::error!("Cannot start the uninstaller: {err}");
    }
    true
}

/// Starts the downloaded installer, which replaces this program and opens it again. The caller
/// exits on success; the service keeps running until the user allows the installation.
pub(super) fn start_installer_update(package: &[u8]) -> ResultType<()> {
    // `try_remove_temp_update_files` later deletes files with this prefix.
    let setup = std::env::temp_dir().join(format!(
        "rustdesk-hb2cpcdesk-{:016x}.exe",
        rand::random::<u64>()
    ));
    fs::write(&setup, package)?;
    Command::new(&setup).arg("--update").spawn()?;
    crate::tray::hide_personal_tray();
    Ok(())
}

/// The elevated half, started by `run_personal_setup`. Returns false for any other command.
pub fn run_personal_setup_worker(command: &str) -> bool {
    let result = match command {
        APPLY => apply(),
        REMOVE => remove(),
        SERVICE => {
            maybe_auto_enable_unattended();
            Ok(())
        }
        _ => return false,
    };
    if let Err(err) = result {
        log::error!("{command} failed: {err}");
        std::process::exit(1);
    }
    true
}

fn apply() -> ResultType<()> {
    let me = std::env::current_exe()?;
    let source = me.parent().ok_or_else(|| anyhow!("no source folder"))?;
    let dir = personal_install_dir()?;
    let (staged, old) = (dir.with_extension("new"), dir.with_extension("old"));
    remove_dir(&staged)?;
    remove_dir(&old)?;
    let size = copy_dir(source, &staged)?;

    let manage_service = !personal_registered_install();
    let replaced = stop_program(&dir, manage_service, true).and_then(|_| {
        replace_dir(&staged, &dir, &old)?;
        register(&dir, size)
    });
    if manage_service {
        if let Some(exe) = personal_installed_exe() {
            enable_service(&exe);
        }
    }
    allow_err!(remove_dir(&old));
    if replaced.is_err() {
        allow_err!(remove_dir(&staged));
    }
    replaced
}

fn remove() -> ResultType<()> {
    let dir = personal_install_dir()?;
    let service = service_runs_from(&dir);
    stop_program(&dir, service, false)?;
    if service {
        sc(&["delete", &crate::get_app_name()])?;
    }
    if let Err(err) = crate::virtual_display_manager::amyuni_idd::uninstall_driver() {
        log::info!("The virtual display driver was not removed: {err}");
    }
    retry(|| remove_dir(&dir))?;
    for shortcut in shortcuts(SHORTCUT)?.into_iter().chain(shortcuts(OLD_SHORTCUT)?) {
        ignore_missing(fs::remove_file(shortcut))?;
    }
    ignore_missing(RegKey::predef(HKEY_LOCAL_MACHINE).delete_subkey_all(UNINSTALL_KEY))?;
    let me = std::env::current_exe()?;
    for path in [Some(me.as_path()), me.parent()].into_iter().flatten() {
        let path = wide_string(&path.to_string_lossy());
        allow_err!(unsafe {
            MoveFileExW(
                PCWSTR(path.as_ptr()),
                PCWSTR::null(),
                MOVEFILE_DELAY_UNTIL_REBOOT,
            )
        });
    }
    Ok(())
}

fn copy_dir(from: &Path, to: &Path) -> ResultType<u64> {
    fs::create_dir_all(to)?;
    let mut size = 0;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            size += copy_dir(&entry.path(), &target)?;
        } else if entry.file_name() != "meta.toml" {
            size += fs::copy(entry.path(), target)?;
        }
    }
    Ok(size)
}

/// Swaps whole folders, so a failure leaves the previous version complete.
fn replace_dir(staged: &Path, dir: &Path, old: &Path) -> ResultType<()> {
    if dir.exists() {
        retry(|| fs::rename(dir, old))?;
    }
    if let Err(err) = retry(|| fs::rename(staged, dir)) {
        if old.exists() {
            fs::rename(old, dir)?;
        }
        return Err(err.into());
    }
    Ok(())
}

// A virus scanner may still hold files that were just written or closed.
fn retry<T>(mut action: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for _ in 0..40 {
        if let Ok(value) = action() {
            return Ok(value);
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    action()
}

fn ignore_missing(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
        _ => Ok(()),
    }
}

fn remove_dir(dir: &Path) -> io::Result<()> {
    ignore_missing(fs::remove_dir_all(dir))
}

// `unpacked` also matches what the single-file EXE unpacks for any user.
fn is_program(exe: &Path, dir: &Path, unpacked: bool) -> bool {
    paths_match(exe, &dir.join(EXE))
        || unpacked
            && exe
                .components()
                .collect::<PathBuf>()
                .ends_with(Path::new(r"AppData\Local").join(APP).join(EXE))
}

/// Ends every running copy: the service first, so that its server can clean up, then the windows.
fn stop_program(dir: &Path, service: bool, unpacked: bool) -> ResultType<()> {
    if service && personal_service_installed() && is_self_service_running() {
        sc(&["stop", &crate::get_app_name()])?;
        for _ in 0..60 {
            if !is_self_service_running() {
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
    let me = Pid::from_u32(std::process::id());
    for attempt in 0..20 {
        let system = System::new_all();
        let running: Vec<_> = system
            .processes()
            .iter()
            .filter(|(pid, process)| **pid != me && is_program(process.exe(), dir, unpacked))
            .map(|(_, process)| process)
            .collect();
        if running.is_empty() {
            return Ok(());
        }
        for process in running {
            let server = process.cmd().get(1).map(String::as_str) == Some("--server");
            if attempt >= 8 || !server {
                process.kill();
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Err(anyhow!("the program is still running"))
}

fn shortcuts(name: &str) -> ResultType<[PathBuf; 2]> {
    Ok([
        get_known_folder(&FOLDERID_PublicDesktop)?.join(name),
        get_known_folder(&FOLDERID_CommonPrograms)?.join(name),
    ])
}

/// A shortcut on the user's desktop that connects to `id`.
pub fn create_personal_peer_shortcut(id: &str) -> ResultType<()> {
    ensure!(crate::common::is_valid_untrusted_peer_id(id), "invalid ID");
    let exe = std::env::current_exe()?;
    let link = shortcut_bytes(&exe.to_string_lossy(), Some(&format!("--connect {id}")), None)?;
    let name = format!("{}.lnk", id.replace(':', "_"));
    fs::write(get_known_folder(&FOLDERID_Desktop)?.join(name), link)?;
    Ok(())
}

fn register(dir: &Path, size: u64) -> ResultType<()> {
    let exe = dir.join(EXE).to_string_lossy().into_owned();
    let shortcut = shortcut_bytes(&exe, None, None)?;
    for path in shortcuts(SHORTCUT)? {
        fs::write(path, &shortcut)?;
    }
    for path in shortcuts(OLD_SHORTCUT)? {
        allow_err!(ignore_missing(fs::remove_file(path)));
    }
    let (key, _) = RegKey::predef(HKEY_LOCAL_MACHINE).create_subkey(UNINSTALL_KEY)?;
    key.set_value("DisplayName", &APP)?;
    key.set_value("DisplayIcon", &exe)?;
    key.set_value("DisplayVersion", &crate::personal::update::VERSION.trim())?;
    key.set_value("Publisher", &"hb2cpc")?;
    key.set_value("InstallLocation", &dir.to_string_lossy().into_owned())?;
    key.set_value("UninstallString", &format!("\"{exe}\" --setup-uninstall"))?;
    key.set_value("EstimatedSize", &u32::try_from(size / 1024)?)?;
    key.set_value("NoModify", &1u32)?;
    key.set_value("NoRepair", &1u32)?;
    Ok(())
}

fn service_command(exe: &Path) -> String {
    format!("\"{}\" --service", exe.display())
}

fn service_runs_from(dir: &Path) -> bool {
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(format!(
            r"SYSTEM\CurrentControlSet\Services\{}",
            crate::get_app_name()
        ))
        .and_then(|key| key.get_value::<String, _>("ImagePath"))
        .is_ok_and(|path| path.eq_ignore_ascii_case(&service_command(&dir.join(EXE))))
}

// The installed EXE registers or starts the service itself, so that the service gets its path. A
// failure is not fatal: opening the program offers the same again.
fn enable_service(exe: &Path) {
    if personal_service_installed() {
        allow_err!(sc(&[
            "config",
            &crate::get_app_name(),
            "binPath=",
            &service_command(exe),
            "start=",
            "auto",
        ]));
    }
    match Command::new(exe).arg(SERVICE).status() {
        Ok(status) if status.success() => {}
        other => log::warn!("The service was not set up: {other:?}"),
    }
}

fn sc(args: &[&str]) -> ResultType<()> {
    let status = Command::new("sc.exe")
        .args(args)
        .creation_flags(winapi::um::winbase::CREATE_NO_WINDOW)
        .status()?;
    ensure!(status.success(), "sc {} failed: {status}", args[0]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_update_replaces_the_whole_folder() -> ResultType<()> {
        let root = std::env::temp_dir().join(format!("hb2cpc-install-{}", std::process::id()));
        let (source, dir) = (root.join("source"), root.join(APP));
        let (staged, old) = (dir.with_extension("new"), dir.with_extension("old"));
        fs::create_dir_all(source.join("driver"))?;
        fs::create_dir_all(&dir)?;
        fs::write(source.join(EXE), b"new")?;
        fs::write(source.join(r"driver\a.inf"), b"driver")?;
        fs::write(source.join("meta.toml"), b"launcher")?;
        fs::write(dir.join(EXE), b"old")?;
        fs::write(dir.join("dropped.dll"), b"old")?;
        assert_eq!(copy_dir(&source, &staged)?, 9);
        replace_dir(&staged, &dir, &old)?;
        let exe = fs::read(dir.join(EXE))?;
        let driver = dir.join(r"driver\a.inf").is_file();
        let stale = dir.join("dropped.dll").exists() || dir.join("meta.toml").exists();
        fs::remove_dir_all(&root)?;
        assert_eq!(exe, b"new");
        assert!(driver && !stale);
        Ok(())
    }

    #[test]
    fn only_this_programs_copies_are_stopped() {
        let dir = Path::new(r"C:\Program Files\Hb2cpcDesk");
        let unpacked = Path::new(r"C:\Users\a\AppData\Local\Hb2cpcDesk\.\Hb2cpcDesk.exe");
        assert!(is_program(&dir.join(EXE), dir, false));
        assert!(is_program(unpacked, dir, true));
        assert!(!is_program(unpacked, dir, false));
        assert!(!is_program(
            Path::new(r"C:\Program Files\RustDesk\rustdesk.exe"),
            dir,
            true
        ));
    }
}
