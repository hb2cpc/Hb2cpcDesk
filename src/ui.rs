//! Entry point of the windows: every one of them is drawn with GPUI (src/gui/).

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use hbb_common::{log, tokio};

lazy_static::lazy_static! {
    pub(crate) static ref CUR_SESSION: Arc<Mutex<Option<crate::gui::GpuiSession>>> = Default::default();
}

pub fn start(args: &mut [String]) {
    if args.len() > 1 && args[0] == "--play" {
        args[0] = "--connect".to_owned();
        let path: std::path::PathBuf = (&args[1]).into();
        args[1] = path
            .file_stem()
            .map(|p| p.to_str().unwrap_or(""))
            .unwrap_or("")
            .to_owned();
    }
    match args.first().map(String::as_str) {
        None => crate::gui::run_main_window(),
        Some("--cm") => crate::gui::run_cm_window(),
        #[cfg(windows)]
        Some("--setup" | "--setup-uninstall") => crate::gui::run_installer_window(args),
        Some("--connect" | "--file-transfer" | "--port-forward" | "--rdp") if args.len() > 1 => {
            crate::gui::run_session_window(args)
        }
        _ => log::error!("Wrong command: {:?}", args),
    }
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn get_sound_inputs() -> Vec<String> {
    let mut out = Vec::new();
    use cpal::traits::{DeviceTrait, HostTrait};
    let host = cpal::default_host();
    if let Ok(devices) = host.devices() {
        for device in devices {
            if device.default_input_config().is_err() {
                continue;
            }
            if let Ok(name) = device.name() {
                out.push(name);
            }
        }
    }
    out
}

#[cfg(target_os = "linux")]
pub(crate) fn get_sound_inputs() -> Vec<String> {
    crate::platform::linux::get_pa_sources()
        .drain(..)
        .map(|x| x.1)
        .collect()
}

// The official client's shared server string: its JSON, base64url-encoded, characters reversed.
pub(crate) fn encode_server_config(host: &str, relay: &str, api: &str, key: &str) -> String {
    use hbb_common::base64::{engine::general_purpose::URL_SAFE, Engine as _};
    // Keys in the official order, so both clients produce the same string.
    let json = format!(
        "{{\"host\":{},\"relay\":{},\"api\":{},\"key\":{}}}",
        serde_json::Value::from(host.trim()),
        serde_json::Value::from(relay.trim()),
        serde_json::Value::from(api.trim()),
        serde_json::Value::from(key.trim()),
    );
    URL_SAFE.encode(json).chars().rev().collect()
}

// Accepts the shared string (either base64 alphabet, padded or not) or plain JSON, as the
// official client does. Returns [host, relay, api, key] when it names an ID server.
pub(crate) fn decode_server_config(text: &str) -> Option<[String; 4]> {
    use hbb_common::base64::{engine::general_purpose::STANDARD_NO_PAD, Engine as _};
    let text = text.trim();
    let json: serde_json::Value = serde_json::from_str(text).ok().or_else(|| {
        let normalized: String = text
            .chars()
            .rev()
            .filter(|c| !c.is_whitespace() && *c != '=')
            .map(|c| match c {
                '-' => '+',
                '_' => '/',
                c => c,
            })
            .collect();
        serde_json::from_slice(&STANDARD_NO_PAD.decode(normalized).ok()?).ok()
    })?;
    let field = |name: &str| {
        json.get(name)
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    let host = field("host");
    if host.is_empty() {
        return None;
    }
    Some([host, field("relay"), field("api"), field("key")])
}

lazy_static::lazy_static! {
    pub(crate) static ref PEER_ONLINE_STATES: Mutex<HashMap<String, bool>> = Default::default();
}
static QUERYING_ONLINES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

// The script polls `get_online_states`; one query runs at a time, on its own thread.
pub(crate) fn query_peer_online_states(ids: String) {
    use std::sync::atomic::Ordering;
    let ids: Vec<String> = ids
        .split(',')
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .collect();
    if ids.is_empty() || QUERYING_ONLINES.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        run_peer_online_query(ids);
        QUERYING_ONLINES.store(false, Ordering::SeqCst);
    });
}

#[tokio::main(flavor = "current_thread")]
async fn run_peer_online_query(ids: Vec<String>) {
    crate::client::peer_online::query_online_states(ids, |onlines, offlines| {
        let mut states = PEER_ONLINE_STATES.lock().unwrap();
        states.extend(onlines.into_iter().map(|id| (id, true)));
        states.extend(offlines.into_iter().map(|id| (id, false)));
    })
    .await;
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHARED: &str = "=0nI9MmYhtST302V5ljNRhDWYdTQ0NkcDx2Sn50T14WUR90ZTNjNiojI5V2aiwiIiojIpBXYiwiIwUjMugTOuYDMy4yMyEjI6ISehxWZyJCLiATNy4CO54iNwIjLzITMiojI0N3boJye";

    #[test]
    fn server_config_round_trips_in_official_format() {
        let key = "63SgOQQn5ONgKlCrCtA7XX8Q69yWm7M+abc=";
        assert_eq!(
            encode_server_config("123.206.98.250", "123.206.98.250", "", key),
            SHARED
        );
        let fields = [
            "123.206.98.250".to_owned(),
            "123.206.98.250".to_owned(),
            String::new(),
            key.to_owned(),
        ];
        assert_eq!(decode_server_config(SHARED), Some(fields.clone()));
        let json = format!(
            "{{\"host\":\"123.206.98.250\",\"relay\":\"123.206.98.250\",\"api\":\"\",\"key\":\"{key}\"}}"
        );
        assert_eq!(decode_server_config(&json), Some(fields));
        assert_eq!(decode_server_config("not a config"), None);
    }
}
