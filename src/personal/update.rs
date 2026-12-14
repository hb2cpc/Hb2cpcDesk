use base::config::keys;
use hbb_common::{
    anyhow::{anyhow, ensure},
    base64::{engine::general_purpose::STANDARD, Engine as _},
    config::LocalConfig,
    directories_next::UserDirs,
    log,
    sodiumoxide::crypto::sign,
    ResultType,
};
use reqwest::{blocking::Client, redirect::Policy};
use serde_derive::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
    sync::Mutex,
    time::Duration,
};

const VERSION: &str = include_str!("../../res/personal/version.txt");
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
    Saved { path: PathBuf },
    Error { message: &'static str },
}

static STATUS: Mutex<Status> = Mutex::new(Status::Idle);

fn version(value: &str) -> ResultType<[u32; 3]> {
    let mut parts = value.split('.');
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
    ensure!(release.platform == PLATFORM, "wrong platform");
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
    let url = format!("https://remote.hb2cpc.top/hb2cpcdesk/{PLATFORM}/{file}");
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

fn download(release: Release) -> ResultType<Status> {
    let name = format!("Hb2cpcDesk-{}-{}.{}", release.version, PLATFORM, EXT);
    let bytes = fetch(&name, release.size, 300)?;
    ensure!(
        bytes.len() as u64 == release.size && hex::encode(Sha256::digest(&bytes)) == release.sha256,
        "package verification failed"
    );
    let user = UserDirs::new().ok_or_else(|| anyhow!("missing user directory"))?;
    let dir = user.download_dir().unwrap_or_else(|| user.home_dir());
    fs::create_dir_all(dir)?;
    let path = dir.join(name);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    if let Err(err) = file.write_all(&bytes).and_then(|_| file.sync_all()) {
        drop(file);
        if let Err(e) = fs::remove_file(&path) {
            log::warn!("Failed to clean incomplete download: {e}");
        }
        return Err(err.into());
    }
    Ok(Status::Saved { path })
}

fn run(
    status: &mut Status,
    busy: Status,
    task: impl FnOnce() -> ResultType<Status> + Send + 'static,
) {
    let message = if matches!(busy, Status::Checking) {
        "检查失败，请确认网络和更新服务可用，且版本清单签名有效。"
    } else {
        "下载或校验失败，请检查网络、磁盘空间及下载目录中是否有同名文件。"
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
        "startup" | "check" if !matches!(*status, Status::Checking | Status::Downloading) => {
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
                run(&mut status, Status::Checking, check);
            }
        }
        "download" if matches!(*status, Status::Available { .. }) => {
            if let Status::Available { release } =
                std::mem::replace(&mut *status, Status::Downloading)
            {
                run(&mut status, Status::Downloading, move || download(release));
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
    }
}
