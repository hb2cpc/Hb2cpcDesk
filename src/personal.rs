use base::config::keys;
use hbb_common::{bail, config, rendezvous_proto::ConnType, ResultType};

pub const APP_TITLE: &str = "Hb2cpcDesk";
const SERVER: &str = "hb2cpc.top";

#[cfg(all(feature = "personal-lite", not(feature = "flutter")))]
pub mod background;

#[cfg(all(feature = "personal-lite", not(feature = "flutter")))]
pub mod connectivity;

#[cfg(all(feature = "personal-lite", target_arch = "x86_64", any(windows, target_os = "linux")))]
pub mod update;

// Salted SHA-256 in the hbb_common permanent-password storage format.
const PRESET_PASSWORD_SALT: &str = "83a84be3b13dc48a";
const PRESET_PASSWORD_STORAGE: &str = "00pMLp2mgMpT1jYv1b0PLj66+D483zCL1er+tiTQegYMY=";

const DISABLED_PERMISSIONS: &[&str] = &[
    keys::OPTION_ENABLE_REMOTE_PRINTER,
    keys::OPTION_ENABLE_CAMERA,
    keys::OPTION_ENABLE_TERMINAL,
    keys::OPTION_ENABLE_TUNNEL,
    #[cfg(not(feature = "personal-lite"))]
    keys::OPTION_ENABLE_RECORD_SESSION,
    keys::OPTION_ENABLE_BLOCK_INPUT,
    keys::OPTION_ENABLE_PRIVACY_MODE,
];

pub fn permission_disabled(key: &str) -> bool {
    DISABLED_PERMISSIONS.contains(&key)
}

pub fn check_session_type(conn_type: ConnType) -> ResultType<()> {
    if !matches!(
        conn_type,
        ConnType::DEFAULT_CONN | ConnType::FILE_TRANSFER | ConnType::RDP
    ) {
        bail!("Connection not allowed");
    }
    Ok(())
}

/// TCP tunneling stays off; a forward to this machine's own RDP listener is
/// the one target let through. `addr` is the normalized login target.
pub fn rdp_forward_allowed(addr: &str) -> bool {
    #[cfg(windows)]
    return addr == format!("localhost:{}", local_rdp_port());
    // GNOME Remote Desktop: remote login listens on 3389, and desktop sharing
    // moves to 3390 when remote login holds 3389.
    #[cfg(target_os = "linux")]
    return matches!(addr, "localhost:3389" | "localhost:3390");
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = addr;
        false
    }
}

#[cfg(windows)]
fn local_rdp_port() -> u32 {
    use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SYSTEM\CurrentControlSet\Control\Terminal Server\WinStations\RDP-Tcp")
        .and_then(|key| key.get_value::<u32, _>("PortNumber"))
        .unwrap_or(3389)
}

pub fn init() {
    config::HARD_SETTINGS.write().unwrap().extend([
        ("disable-account".to_owned(), "Y".to_owned()),
        ("disable-ab".to_owned(), "Y".to_owned()),
        ("disable-installation".to_owned(), "Y".to_owned()),
        // Default permanent password; a password set on the machine takes precedence.
        ("password".to_owned(), PRESET_PASSWORD_STORAGE.to_owned()),
        ("salt".to_owned(), PRESET_PASSWORD_SALT.to_owned()),
    ]);
    config::BUILTIN_SETTINGS.write().unwrap().extend([
        (keys::OPTION_PERSONAL_MODE.to_owned(), "Y".to_owned()),
        (keys::OPTION_HIDE_HELP_CARDS.to_owned(), "Y".to_owned()),
        (
            keys::OPTION_HIDE_REMOTE_PRINTER_SETTINGS.to_owned(),
            "Y".to_owned(),
        ),
    ]);
    config::OVERWRITE_SETTINGS.write().unwrap().extend(
        DISABLED_PERMISSIONS
            .iter()
            .map(|key| (key.to_string(), "N".to_owned())),
    );
    config::OVERWRITE_SETTINGS.write().unwrap().extend([
        (keys::OPTION_STOP_SERVICE.to_owned(), "N".to_owned()),
        #[cfg(not(feature = "personal-lite"))]
        (keys::OPTION_ENABLE_HWCODEC.to_owned(), "Y".to_owned()),
        // Full access would bypass the per-feature permission switches.
        (keys::OPTION_ACCESS_MODE.to_owned(), "custom".to_owned()),
        #[cfg(not(feature = "personal-lite"))]
        (
            keys::OPTION_ALLOW_AUTO_RECORD_INCOMING.to_owned(),
            "N".to_owned(),
        ),
        (keys::OPTION_ALLOW_AUTO_UPDATE.to_owned(), "N".to_owned()),
    ]);
    config::OVERWRITE_LOCAL_SETTINGS.write().unwrap().extend([
        (keys::OPTION_LANGUAGE.to_owned(), "zh-cn".to_owned()),
        (keys::OPTION_PRE_ELEVATE_SERVICE.to_owned(), "N".to_owned()),
        (keys::OPTION_DISABLE_GROUP_PANEL.to_owned(), "Y".to_owned()),
        (keys::OPTION_ENABLE_CHECK_UPDATE.to_owned(), "N".to_owned()),
        #[cfg(not(feature = "personal-lite"))]
        (
            keys::OPTION_ALLOW_AUTO_RECORD_OUTGOING.to_owned(),
            "N".to_owned(),
        ),
        #[cfg(not(feature = "personal-lite"))]
        (
            keys::OPTION_HIDE_RECORDING_BUTTON.to_owned(),
            "Y".to_owned(),
        ),
    ]);
    config::DEFAULT_SETTINGS.write().unwrap().extend([
        (
            keys::OPTION_CUSTOM_RENDEZVOUS_SERVER.to_owned(),
            SERVER.to_owned(),
        ),
        (
            keys::OPTION_RELAY_SERVER.to_owned(),
            SERVER.to_owned(),
        ),
        (keys::OPTION_API_SERVER.to_owned(), String::new()),
        (
            keys::OPTION_KEY.to_owned(),
            "63SgOQQn5ONgKICrCtA7XX8Q69yWm7M+QZYM6JQAsWE=".to_owned(),
        ),
        (keys::OPTION_APPROVE_MODE.to_owned(), "both".to_owned()),
        (
            keys::OPTION_VERIFICATION_METHOD.to_owned(),
            "use-both-passwords".to_owned(),
        ),
        (keys::OPTION_TEMPORARY_PASSWORD_LENGTH.to_owned(), "6".to_owned()),
        (
            keys::OPTION_ALLOW_NUMERNIC_ONE_TIME_PASSWORD.to_owned(),
            "N".to_owned(),
        ),
        (keys::OPTION_ENABLE_KEYBOARD.to_owned(), "Y".to_owned()),
        (keys::OPTION_ENABLE_CLIPBOARD.to_owned(), "Y".to_owned()),
        (keys::OPTION_ENABLE_FILE_TRANSFER.to_owned(), "Y".to_owned()),
        (keys::OPTION_ENABLE_AUDIO.to_owned(), "Y".to_owned()),
        (keys::OPTION_ENABLE_REMOTE_RESTART.to_owned(), "Y".to_owned()),
        (
            keys::OPTION_ALLOW_REMOTE_CONFIG_MODIFICATION.to_owned(),
            "Y".to_owned(),
        ),
        (keys::OPTION_ENABLE_LAN_DISCOVERY.to_owned(), "Y".to_owned()),
        (keys::OPTION_DIRECT_SERVER.to_owned(), "Y".to_owned()),
        (keys::OPTION_DIRECT_ACCESS_PORT.to_owned(), "21118".to_owned()),
        (
            keys::OPTION_KEEP_AWAKE_DURING_INCOMING_SESSIONS.to_owned(),
            "Y".to_owned(),
        ),
        (keys::OPTION_ALLOW_AUTO_DISCONNECT.to_owned(), "N".to_owned()),
        (
            keys::OPTION_ALLOW_ONLY_CONN_WINDOW_OPEN.to_owned(),
            "N".to_owned(),
        ),
        (keys::OPTION_WHITELIST.to_owned(), String::new()),
        (keys::OPTION_ID_WHITELIST.to_owned(), String::new()),
    ]);
    #[cfg(feature = "personal-lite")]
    config::DEFAULT_SETTINGS.write().unwrap().extend([
        (keys::OPTION_ENABLE_HWCODEC.to_owned(), "Y".to_owned()),
        (keys::OPTION_ENABLE_RECORD_SESSION.to_owned(), "N".to_owned()),
        (keys::OPTION_ENABLE_ABR.to_owned(), "Y".to_owned()),
        (keys::OPTION_ALLOW_REMOVE_WALLPAPER.to_owned(), "N".to_owned()),
        (keys::OPTION_ALLOW_WEBSOCKET.to_owned(), "N".to_owned()),
        (keys::OPTION_DISABLE_UDP.to_owned(), "N".to_owned()),
        (keys::OPTION_ALLOW_INSECURE_TLS_FALLBACK.to_owned(), "Y".to_owned()),
    ]);
    config::DEFAULT_LOCAL_SETTINGS
        .write()
        .unwrap()
        .insert(keys::OPTION_PERSONAL_AUTOSTART.to_owned(), "Y".to_owned());
    config::DEFAULT_DISPLAY_SETTINGS.write().unwrap().insert(
        keys::OPTION_LOCK_AFTER_SESSION_END.to_owned(),
        "N".to_owned(),
    );
    config::DEFAULT_DISPLAY_SETTINGS.write().unwrap().insert(
        keys::OPTION_VIEW_STYLE.to_owned(),
        "adaptive".to_owned(),
    );
    config::DEFAULT_DISPLAY_SETTINGS.write().unwrap().extend([
        (keys::OPTION_IMAGE_QUALITY.to_owned(), "custom".to_owned()),
        (keys::OPTION_CUSTOM_IMAGE_QUALITY.to_owned(), "70".to_owned()),
        (keys::OPTION_CUSTOM_FPS.to_owned(), "60".to_owned()),
    ]);
    config::OVERWRITE_DISPLAY_SETTINGS.write().unwrap().insert(
        keys::OPTION_PRIVACY_MODE.to_owned(),
        "N".to_owned(),
    );
}

// An unset theme follows the system, matching the main window's settings page.
#[cfg(feature = "personal-lite")]
pub fn is_dark_theme() -> bool {
    match hbb_common::config::LocalConfig::get_option("theme").as_str() {
        "dark" => true,
        "light" => false,
        #[cfg(windows)]
        _ => crate::platform::windows::is_system_dark_theme(),
        #[cfg(target_os = "linux")]
        _ => crate::platform::linux::is_system_dark_theme(),
        #[cfg(not(any(windows, target_os = "linux")))]
        _ => false,
    }
}

// Every Sciter window (main, incoming-connection, remote) gets the personal palette, and
// the saved theme is applied before the page's own scripts run.
#[cfg(feature = "personal-lite")]
pub fn decorate_html(html: String) -> String {
    let class = if is_dark_theme() {
        "personal-window darktheme"
    } else {
        "personal-window"
    };
    // The pages carry Chinese text; without a declared charset Sciter decodes the
    // embedded bytes with the system ANSI code page.
    html.replacen("<html", &format!("<html class=\"{class}\""), 1)
        .replacen(
            "<head>",
            "<head><meta http-equiv=\"Content-Type\" content=\"text/html; charset=utf-8\" />",
            1,
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use hbb_common::config::{Config, Config2, LocalConfig};

    #[test]
    fn personal_profile_locks_chinese_and_keeps_service_running() {
        init();
        assert_eq!(Config::get_option(keys::OPTION_STOP_SERVICE), "N");
        assert!(crate::ui_interface::is_option_fixed(keys::OPTION_STOP_SERVICE));
        assert_eq!(LocalConfig::get_option(keys::OPTION_LANGUAGE), "zh-cn");
        assert!(crate::ui_interface::is_option_fixed(keys::OPTION_LANGUAGE));
        #[cfg(not(feature = "personal-lite"))]
        {
            assert_eq!(Config::get_option(keys::OPTION_ENABLE_HWCODEC), "Y");
            assert!(crate::ui_interface::is_option_fixed(keys::OPTION_ENABLE_HWCODEC));
        }
        let languages: Vec<(String, String)> =
            serde_json::from_str(&crate::ui_interface::get_langs()).unwrap();
        assert_eq!(
            languages
                .iter()
                .map(|entry| entry.0.as_str())
                .collect::<Vec<_>>(),
            ["zh-cn"]
        );
        assert_eq!(
            crate::lang::translate_locale("Open".to_owned(), "de-DE"),
            "打开"
        );
    }

    #[test]
    fn personal_profile_defaults_to_private_servers_and_preserves_saved_settings() {
        let saved = Config2::get().options;
        init();
        let options = Config::get_options();
        for (key, default) in [
            (keys::OPTION_CUSTOM_RENDEZVOUS_SERVER, "hb2cpc.top"),
            (keys::OPTION_RELAY_SERVER, "hb2cpc.top"),
            (keys::OPTION_API_SERVER, ""),
            (
                keys::OPTION_KEY,
                "63SgOQQn5ONgKICrCtA7XX8Q69yWm7M+QZYM6JQAsWE=",
            ),
        ] {
            let expected = saved.get(key).map(String::as_str).unwrap_or(default);
            assert_eq!(options.get(key).map(String::as_str), Some(expected));
        }
    }

    #[test]
    fn personal_security_defaults_enable_direct_access_and_keep_password_preferences() {
        let saved = Config2::get().options;
        init();
        for (key, default) in [
            (keys::OPTION_APPROVE_MODE, "both"),
            (keys::OPTION_VERIFICATION_METHOD, "use-both-passwords"),
            (keys::OPTION_TEMPORARY_PASSWORD_LENGTH, "6"),
            (keys::OPTION_ALLOW_NUMERNIC_ONE_TIME_PASSWORD, "N"),
            (keys::OPTION_ALLOW_REMOTE_CONFIG_MODIFICATION, "Y"),
            (keys::OPTION_DIRECT_SERVER, "Y"),
            (keys::OPTION_DIRECT_ACCESS_PORT, "21118"),
            (keys::OPTION_KEEP_AWAKE_DURING_INCOMING_SESSIONS, "Y"),
            (keys::OPTION_ALLOW_AUTO_DISCONNECT, "N"),
            (keys::OPTION_ALLOW_ONLY_CONN_WINDOW_OPEN, "N"),
        ] {
            let expected = saved.get(key).map(String::as_str).unwrap_or(default);
            assert_eq!(Config::get_option(key), expected, "{key}");
        }
    }

    #[cfg(feature = "personal-lite")]
    #[test]
    fn personal_lite_defaults_for_video_and_network() {
        let saved = Config2::get().options;
        init();
        for (key, default) in [
            (keys::OPTION_ENABLE_HWCODEC, "Y"),
            (keys::OPTION_ENABLE_RECORD_SESSION, "N"),
            (keys::OPTION_ENABLE_ABR, "Y"),
            (keys::OPTION_ALLOW_REMOVE_WALLPAPER, "N"),
            (keys::OPTION_KEEP_AWAKE_DURING_INCOMING_SESSIONS, "Y"),
            (keys::OPTION_ALLOW_WEBSOCKET, "N"),
            (keys::OPTION_DISABLE_UDP, "N"),
            (keys::OPTION_ALLOW_INSECURE_TLS_FALLBACK, "Y"),
        ] {
            let expected = saved.get(key).map(String::as_str).unwrap_or(default);
            assert_eq!(Config::get_option(key), expected, "{key}");
        }
    }

    #[cfg(feature = "personal-lite")]
    #[test]
    fn personal_lite_exposes_codec_and_recording_settings() {
        init();
        for key in [
            keys::OPTION_ENABLE_HWCODEC,
            keys::OPTION_ENABLE_RECORD_SESSION,
            keys::OPTION_ALLOW_AUTO_RECORD_INCOMING,
            keys::OPTION_ALLOW_AUTO_RECORD_OUTGOING,
        ] {
            assert!(!crate::ui_interface::is_option_fixed(key), "{key}");
        }
        assert!(!permission_disabled(keys::OPTION_ENABLE_RECORD_SESSION));
    }

    #[cfg(all(feature = "personal-lite", target_pointer_width = "64"))]
    #[test]
    fn personal_lite_advertises_av1_decoding() {
        let supported = scrap::codec::Decoder::supported_decodings(None, false, None, &vec![]);
        assert!(supported.ability_av1 > 0);
    }

    #[test]
    fn personal_profile_presets_the_default_permanent_password() {
        init();
        let (storage, salt) = Config::get_preset_password_storage_and_salt();
        assert_eq!(
            config::decode_preset_password_h1_from_storage(&storage),
            Some(config::compute_permanent_password_h1("@Publish123", &salt))
        );
        assert!(config::preset_permanent_password_storage_is_usable_for_auth(&storage, &salt));
        assert!(Config::has_permanent_password());
    }

    #[test]
    fn personal_client_accepts_desktop_files_and_rdp_but_rejects_extra_sessions() {
        assert!(check_session_type(ConnType::DEFAULT_CONN).is_ok());
        assert!(check_session_type(ConnType::FILE_TRANSFER).is_ok());
        assert!(check_session_type(ConnType::RDP).is_ok());
        for conn_type in [
            ConnType::VIEW_CAMERA,
            ConnType::TERMINAL,
            ConnType::PORT_FORWARD,
        ] {
            assert_eq!(
                check_session_type(conn_type).unwrap_err().to_string(),
                "Connection not allowed"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn personal_server_forwards_only_to_the_local_rdp_port() {
        let rdp = format!("localhost:{}", local_rdp_port());
        assert!(rdp_forward_allowed(&rdp));
        assert!(!rdp_forward_allowed("localhost:445"));
        assert!(!rdp_forward_allowed(&rdp.replace("localhost", "192.168.1.2")));
    }

    #[test]
    fn personal_profile_disables_installation_and_startup_elevation() {
        init();
        assert!(config::is_disable_installation());
        assert_eq!(LocalConfig::get_option(keys::OPTION_PRE_ELEVATE_SERVICE), "N");
        assert!(crate::ui_interface::is_option_fixed(keys::OPTION_PRE_ELEVATE_SERVICE));
        #[cfg(windows)]
        {
            assert_eq!(
                crate::platform::windows::install_me("", String::new(), false, false)
                    .unwrap_err()
                    .to_string(),
                "Installation is disabled for the portable personal client"
            );
            assert!(crate::platform::install_service());
        }
    }

    #[test]
    fn personal_profile_disables_extras_and_keeps_core_permissions_available() {
        init();
        for key in DISABLED_PERMISSIONS {
            assert_eq!(Config::get_option(key), "N");
            assert!(permission_disabled(key));
        }
        for key in [
            keys::OPTION_ENABLE_KEYBOARD,
            keys::OPTION_ENABLE_CLIPBOARD,
            keys::OPTION_ENABLE_FILE_TRANSFER,
            keys::OPTION_ENABLE_AUDIO,
            keys::OPTION_ENABLE_REMOTE_RESTART,
            keys::OPTION_ENABLE_LAN_DISCOVERY,
        ] {
            assert!(!permission_disabled(key));
        }
        assert!(config::is_disable_account());
        assert!(config::is_disable_ab());
        assert!(config::is_disable_installation());
        assert_eq!(Config::get_option(keys::OPTION_ACCESS_MODE), "custom");
        assert_eq!(
            LocalConfig::get_option(keys::OPTION_ENABLE_CHECK_UPDATE),
            "N"
        );
        #[cfg(not(feature = "personal-lite"))]
        {
            assert_eq!(LocalConfig::get_option(keys::OPTION_HIDE_RECORDING_BUTTON), "Y");
            assert_eq!(Config::get_option(keys::OPTION_ALLOW_AUTO_RECORD_INCOMING), "N");
            assert_eq!(LocalConfig::get_option(keys::OPTION_ALLOW_AUTO_RECORD_OUTGOING), "N");
        }
    }

    #[test]
    fn new_peers_default_to_custom_quality_at_70_percent_and_60_fps() {
        init();
        let peer = config::PeerConfig::default();
        assert_eq!(peer.image_quality, "custom");
        assert_eq!(peer.custom_image_quality, vec![70]);
        assert_eq!(
            peer.options.get(keys::OPTION_CUSTOM_FPS).map(String::as_str),
            Some("60")
        );
    }
}
