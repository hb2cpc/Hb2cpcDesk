use super::{installer_shell, run_cmds, wide_string, ResultType};
use hbb_common::{directories_next::BaseDirs, log};
use std::path::{Path, PathBuf};
use winapi::um::winuser::{MessageBoxW, IDYES, MB_ICONINFORMATION, MB_YESNO};
use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};

pub(super) fn paths_match(left: &Path, right: &Path) -> bool {
    let left: PathBuf = left.components().collect();
    let right: PathBuf = right.components().collect();
    left.as_os_str().eq_ignore_ascii_case(right.as_os_str())
}

fn is_legacy_service(image_path: &str, local: &Path) -> bool {
    image_path
        .strip_prefix('"')
        .and_then(|command| command.strip_suffix("\" --service"))
        .is_some_and(|exe| {
            paths_match(Path::new(exe), &local.join(r"rustdesk-personal-lite\rustdesk.exe"))
        })
}

pub(super) fn pending() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dirs = BaseDirs::new()?;
    let local = dirs.data_local_dir();
    if !paths_match(&exe, &local.join(r"Hb2cpcDesk\Hb2cpcDesk.exe")) {
        return None;
    }
    let key = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(format!(r"SYSTEM\CurrentControlSet\Services\{}", crate::get_app_name()))
        .ok()?;
    let image_path: String = key.get_value("ImagePath").ok()?;
    is_legacy_service(&image_path, local).then_some(exe)
}

pub(super) fn apply(exe: &Path) -> bool {
    let text = wide_string("后台服务仍在使用旧版程序。更新服务路径会重启后台服务，并可能中断正在进行的远程连接。现在更新？");
    let title = wide_string(crate::personal::APP_TITLE);
    let consent = unsafe {
        MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_YESNO | MB_ICONINFORMATION)
    };
    if consent != IDYES {
        return false;
    }

    match update_service_path(exe) {
        Ok(()) => true,
        Err(err) => {
            log::warn!("unattended: cannot update the legacy service path: {err}");
            false
        }
    }
}

fn update_service_path(exe: &Path) -> ResultType<()> {
    let exe = installer_shell::path_for_cmd_environment(exe)?;
    let app = crate::get_app_name();
    run_cmds(
        format!(
            r#"
set "Hb2cpcDeskServiceExe={exe}"
sc.exe stop {app} > nul
if errorlevel 1063 exit /b 1
if errorlevel 1 if not errorlevel 1062 exit /b 1
setlocal EnableDelayedExpansion
sc.exe config {app} binPath= "\"!Hb2cpcDeskServiceExe!\" --service" > nul || exit /b 1
for /L %%i in (1,1,10) do (
  sc.exe start {app} > nul && exit /b 0
  "%SystemRoot%\System32\PING.EXE" -n 2 127.0.0.1 > nul
)
exit /b 1
"#,
        ),
        false,
        "unattended-upgrade",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_current_users_legacy_personal_service_is_migrated() {
        let local = Path::new(r"C:\Users\Test User\AppData\Local");
        assert!(is_legacy_service(
            r#""c:\Users\Test User\AppData\Local\rustdesk-personal-lite\.\rustdesk.exe" --service"#,
            local,
        ));
        assert!(!is_legacy_service(
            r#""C:\Program Files\RustDesk\rustdesk.exe" --service"#,
            local,
        ));
        assert!(!is_legacy_service(
            r#""C:\Users\Other\AppData\Local\rustdesk-personal-lite\rustdesk.exe" --service"#,
            local,
        ));
        assert!(!is_legacy_service(
            r#""C:\Users\Test User\AppData\Local\Hb2cpcDesk\Hb2cpcDesk.exe" --service"#,
            local,
        ));
    }
}
