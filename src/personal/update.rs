use base::config::keys;
use hbb_common::{
    anyhow::{anyhow, ensure},
    base64::{engine::general_purpose::STANDARD, Engine as _},
    config::LocalConfig,
    log,
    sodiumoxide::crypto::sign,
    ResultType,
};
use reqwest::{blocking::Client, redirect::Policy};
use serde_derive::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{io::Read, sync::Mutex, time::Duration};

pub(crate) const VERSION: &str = include_str!("../../res/personal/version.txt");
const PUBLIC_KEY: &str = include_str!("../../res/personal/update.pub");
const PLATFORM: &str = if cfg!(windows) {
    "windows-x64"
} else {
    "linux-x64"
};
const EXT: &str = if cfg!(windows) { "exe" } else { "deb" };
const MAX_SIZE: u64 = 128 * 1024 * 1024;

#[derive(Deserialize)]
struct Envelope {
    payload: String,
    signature: String,
}

#[derive(Deserialize, Serialize)]
struct Release {
    version: String,
    platform: String,
    notes: String,
    size: u64,
    sha256: String,
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
enum Status {
    Idle,
    Checking,
    Current,
    Available { release: Release },
    Downloading,
    Installing,
    Error { message: &'static str },
}

static STATUS: Mutex<Status> = Mutex::new(Status::Idle);

// An installed copy updates with the installer, the single-file EXE with its own kind.
fn platform() -> &'static str {
    #[cfg(windows)]
    if crate::platform::windows::is_personal_installed_copy() {
        return "windows-x64-setup";
    }
    PLATFORM
}

/// `1.0` is the same version as `1.0.0`.
fn version(value: &str) -> ResultType<[u32; 3]> {
    let padded = if value.matches('.').count() == 1 {
        format!("{value}.0")
    } else {
        value.to_owned()
    };
    let mut parts = padded.split('.');
    let mut result = [0; 3];
    for number in &mut result {
        let part = parts
            .next()
            .ok_or_else(|| anyhow!("missing version component"))?;
        *number = part.parse()?;
        ensure!(number.to_string() == part, "invalid version");
    }
    ensure!(parts.next().is_none(), "invalid version");
    Ok(result)
}

fn verify(data: &[u8], key: &sign::PublicKey) -> ResultType<Status> {
    let envelope: Envelope = serde_json::from_slice(data)?;
    let signature = sign::Signature::from_bytes(&STANDARD.decode(envelope.signature)?)
        .map_err(|_| anyhow!("invalid signature"))?;
    ensure!(
        sign::verify_detached(&signature, envelope.payload.as_bytes(), key),
        "untrusted update"
    );
    let release: Release = serde_json::from_str(&envelope.payload)?;
    ensure!(release.platform == platform(), "wrong platform");
    ensure!(
        (1..=MAX_SIZE).contains(&release.size),
        "invalid package size"
    );
    ensure!(
        release.sha256.len() == 64 && release.sha256.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid hash"
    );
    if version(&release.version)? > version(VERSION.trim())? {
        Ok(Status::Available { release })
    } else {
        Ok(Status::Current)
    }
}

fn fetch(file: &str, limit: u64, timeout: u64) -> ResultType<Vec<u8>> {
    let url = format!("https://update.hb2cpc.top/hb2cpcdesk/{}/{file}", platform());
    let response = Client::builder()
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(timeout))
        .build()?
        .get(url)
        .send()?;
    ensure!(response.status() == 200, "HTTP {}", response.status());
    let mut bytes = Vec::new();
    response.take(limit + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= limit, "response too large");
    Ok(bytes)
}

fn check() -> ResultType<Status> {
    let key = sign::PublicKey::from_slice(&STANDARD.decode(PUBLIC_KEY.trim())?)
        .ok_or_else(|| anyhow!("invalid update key"))?;
    let data = fetch("latest.json", 32768, 12)?;
    verify(&data, &key)
}

fn download(release: &Release) -> ResultType<Vec<u8>> {
    let name = format!("Hb2cpcDesk-{}-{}.{}", release.version, platform(), EXT);
    let bytes = fetch(&name, release.size, 300)?;
    ensure!(
        bytes.len() as u64 == release.size && hex::encode(Sha256::digest(&bytes)) == release.sha256,
        "package verification failed"
    );
    Ok(bytes)
}

fn install(release: Release) -> ResultType<Status> {
    let package = download(&release)?;
    *STATUS.lock().unwrap() = Status::Installing;
    if let Err(err) = crate::platform::install_personal_update(&package) {
        log::error!("Personal update: {err}");
        return Ok(Status::Error {
            message: if cfg!(windows) {
                "安装失败，仍在使用当前版本。请确认程序所在的文件夹可以写入，然后重试。"
            } else {
                "安装失败或已取消授权，仍在使用当前版本。"
            },
        });
    }
    crate::input_service::fix_key_down_timeout_at_exit();
    std::process::exit(0);
}

fn run(
    status: &mut Status,
    busy: Status,
    task: impl FnOnce() -> ResultType<Status> + Send + 'static,
) {
    let message = if matches!(busy, Status::Checking) {
        "检查失败，请确认网络和更新服务可用，且版本清单签名有效。"
    } else {
        "下载或校验失败，请检查网络后重试。"
    };
    *status = busy;
    let result = std::thread::Builder::new().spawn(move || {
        let next = task().unwrap_or_else(|err| {
            log::trace!("Personal update: {err}");
            Status::Error { message }
        });
        *STATUS.lock().unwrap() = next;
    });
    if let Err(err) = result {
        log::warn!("Cannot start update worker: {err}");
        *status = Status::Error { message };
    }
}

pub fn handle(action: &str) -> String {
    let mut status = STATUS.lock().unwrap();
    match action {
        "startup" | "check"
            if !matches!(
                *status,
                Status::Checking | Status::Downloading | Status::Installing
            ) && (action == "check" || !matches!(*status, Status::Available { .. })) =>
        {
            let now = chrono::Utc::now().timestamp();
            let last = LocalConfig::get_option(keys::OPTION_PERSONAL_LAST_CHECK)
                .parse::<i64>()
                .unwrap_or_default();
            if action == "check"
                || (LocalConfig::get_option(keys::OPTION_PERSONAL_CHECK_UPDATE) != "N"
                    && !(0..86400).contains(&now.saturating_sub(last)))
            {
                LocalConfig::set_option(
                    keys::OPTION_PERSONAL_LAST_CHECK.to_owned(),
                    now.to_string(),
                );
                let automatic = action == "startup";
                run(&mut status, Status::Checking, move || {
                    let result = check();
                    if automatic && result.is_err() {
                        // The network may not be up yet at login: try again in an hour.
                        LocalConfig::set_option(
                            keys::OPTION_PERSONAL_LAST_CHECK.to_owned(),
                            (now - 86400 + 3600).to_string(),
                        );
                    }
                    result
                });
            }
        }
        "install" if matches!(*status, Status::Available { .. }) => {
            if let Status::Available { release } =
                std::mem::replace(&mut *status, Status::Downloading)
            {
                run(&mut status, Status::Downloading, move || install(release));
            }
        }
        _ => {}
    }
    serde_json::json!({"version": VERSION.trim(), "update": &*status}).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_signed_newer_releases_for_this_platform() {
        let (pk, sk) = sign::gen_keypair();
        let manifest = |v: &str, platform: &str| {
            let payload = serde_json::json!({
                "version": v, "platform": platform, "notes": "更新", "size": 1, "sha256": "a".repeat(64)
            }).to_string();
            let signature = STANDARD.encode(sign::sign_detached(payload.as_bytes(), &sk));
            serde_json::json!({"payload": payload, "signature": signature}).to_string()
        };
        let latest = manifest("9999.10.0", PLATFORM);
        assert!(matches!(
            verify(latest.as_bytes(), &pk),
            Ok(Status::Available { .. })
        ));
        assert!(verify(latest.replace("9999", "9998").as_bytes(), &pk).is_err());
        assert!(verify(manifest("9999.10.0", "other").as_bytes(), &pk).is_err());
        assert!(matches!(
            verify(manifest(VERSION.trim(), PLATFORM).as_bytes(), &pk),
            Ok(Status::Current)
        ));
        assert!(version("1.10.0").unwrap() > version("1.9.9").unwrap());
        assert_eq!(version("1.0").unwrap(), version("1.0.0").unwrap());
        assert!(version("1.1").unwrap() > version("1.0.9").unwrap());
        assert!(version("1").is_err() && version("1.").is_err() && version("1.0.0.0").is_err());
    }
}
