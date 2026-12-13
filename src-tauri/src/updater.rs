//! Auto-updater: GitHub Releases check -> download -> SHA-256 verify -> silent Inno Setup install.
//!
//! Intentionally lives in the Tauri adapter (never in `bitchord-core`).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::AsyncWriteExt;

use bitchord_core::CORE_VERSION;

use crate::state::{AppState, IpcError};

const REPO_OWNER: &str = "RifqiNabil-dev";
const REPO_NAME: &str = "BitChord-Desktop";
const CHECKSUM_ASSET_NAME: &str = "SHA256SUMS.txt";
const INSTALLER_SUFFIX: &str = "_x64-setup.exe";
const ALLOWED_HOSTS: [&str; 3] = [
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];
pub const PROGRESS_EVENT: &str = "updater://progress";

static DOWNLOAD_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_notes: Option<String>,
    pub release_url: String,
    pub installer_url: Option<String>,
    pub installer_name: Option<String>,
    pub checksum_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgressPayload {
    /// "downloading" | "verifying" | "installing"
    pub phase: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: Option<f32>,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    html_url: String,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

fn err(code: &str, message: impl Into<String>) -> IpcError {
    let message = message.into();
    tracing::warn!(code, %message, "updater error");
    IpcError {
        code: code.to_string(),
        message,
    }
}

fn user_agent() -> String {
    format!("BitChord-Desktop/{CORE_VERSION}")
}

/// Parses `major.minor.patch` (ignores leading `v`/`V`, pre-release/build suffixes).
fn parse_version(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().map_or(Some(0), |p| p.parse().ok())?;
    let patch = parts.next().map_or(Some(0), |p| p.parse().ok())?;
    Some((major, minor, patch))
}

fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

fn is_installer_asset(name: &str) -> bool {
    name.ends_with(INSTALLER_SUFFIX)
        && (name.starts_with("BitChord_") || name.len() > INSTALLER_SUFFIX.len())
}

/// Finds the hex digest for `file_name` in `SHA256SUMS.txt` content (`<hash>  <name>` per line).
fn find_checksum(sums: &str, file_name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let mut it = line.split_whitespace();
        let hash = it.next()?;
        let name = it.next()?.trim_start_matches('*');
        let valid = hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit());
        (valid && name.eq_ignore_ascii_case(file_name)).then(|| hash.to_ascii_lowercase())
    })
}

fn is_allowed_url(raw: &str) -> bool {
    match reqwest::Url::parse(raw) {
        Ok(url) => {
            url.scheme() == "https"
                && url
                    .host_str()
                    .is_some_and(|h| ALLOWED_HOSTS.contains(&h.to_ascii_lowercase().as_str()))
        }
        Err(_) => false,
    }
}

fn build_client(timeout: Option<Duration>) -> Result<reqwest::Client, IpcError> {
    let policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            attempt.error("too many redirects")
        } else if is_allowed_url(attempt.url().as_str()) {
            attempt.follow()
        } else {
            attempt.error("redirect to disallowed host")
        }
    });
    let mut builder = reqwest::Client::builder()
        .user_agent(user_agent())
        .redirect(policy);
    if let Some(t) = timeout {
        builder = builder.timeout(t);
    }
    builder
        .build()
        .map_err(|e| err("UPDATER_ERROR", format!("HTTP client error: {e}")))
}

pub async fn check_for_update() -> Result<UpdateCheckResult, IpcError> {
    let url = format!("https://api.github.com/repos/{REPO_OWNER}/{REPO_NAME}/releases/latest");
    let client = build_client(Some(Duration::from_secs(10)))?;
    let resp = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| err("UPDATER_NETWORK", format!("Could not reach GitHub: {e}")))?;
    if !resp.status().is_success() {
        return Err(err(
            "UPDATER_NETWORK",
            format!("GitHub returned HTTP {}", resp.status()),
        ));
    }
    let release: GithubRelease = resp
        .json()
        .await
        .map_err(|e| err("UPDATER_PARSE", format!("Invalid release response: {e}")))?;

    let latest_version = release.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
    let update_available = is_newer(&latest_version, CORE_VERSION);

    let installer = release.assets.iter().find(|a| is_installer_asset(&a.name));
    let checksum = release
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(CHECKSUM_ASSET_NAME));

    Ok(UpdateCheckResult {
        current_version: CORE_VERSION.to_string(),
        latest_version,
        update_available,
        release_notes: release.body.filter(|b| !b.trim().is_empty()),
        release_url: release.html_url,
        installer_url: installer.map(|a| a.browser_download_url.clone()),
        installer_name: installer.map(|a| a.name.clone()),
        checksum_url: checksum.map(|a| a.browser_download_url.clone()),
    })
}

struct DownloadGuard;
impl Drop for DownloadGuard {
    fn drop(&mut self) {
        DOWNLOAD_IN_PROGRESS.store(false, Ordering::SeqCst);
    }
}

fn emit_progress(app: &AppHandle, phase: &str, downloaded: u64, total: Option<u64>) {
    let percent = total
        .filter(|t| *t > 0)
        .map(|t| ((downloaded as f64 / t as f64) * 100.0).min(100.0) as f32);
    let _ = app.emit(
        PROGRESS_EVENT,
        UpdateProgressPayload {
            phase: phase.to_string(),
            downloaded_bytes: downloaded,
            total_bytes: total,
            percent,
        },
    );
}

async fn download_file(
    app: &AppHandle,
    client: &reqwest::Client,
    url: &str,
    dest: &PathBuf,
) -> Result<(), IpcError> {
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| err("UPDATER_NETWORK", format!("Download failed: {e}")))?;
    if !resp.status().is_success() {
        return Err(err(
            "UPDATER_NETWORK",
            format!("Download returned HTTP {}", resp.status()),
        ));
    }
    let total = resp.content_length();
    let mut file = tokio::fs::File::create(dest)
        .await
        .map_err(|e| err("UPDATER_IO", format!("Cannot create temp file: {e}")))?;
    let mut stream = resp.bytes_stream();
    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut last_percent: i32 = -1;
    emit_progress(app, "downloading", 0, total);
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| err("UPDATER_NETWORK", format!("Download interrupted: {e}")))?;
        file.write_all(&chunk)
            .await
            .map_err(|e| err("UPDATER_IO", format!("Write failed: {e}")))?;
        downloaded += chunk.len() as u64;
        let pct = total
            .filter(|t| *t > 0)
            .map_or(-1, |t| (downloaded * 100 / t) as i32);
        if last_emit.elapsed() >= Duration::from_millis(100) || pct != last_percent {
            // Throttle: only emit if 100ms elapsed or the integer percent changed.
            if last_emit.elapsed() >= Duration::from_millis(100) || pct > last_percent {
                emit_progress(app, "downloading", downloaded, total);
                last_emit = Instant::now();
                last_percent = pct;
            }
        }
    }
    file.flush()
        .await
        .map_err(|e| err("UPDATER_IO", format!("Flush failed: {e}")))?;
    emit_progress(app, "downloading", downloaded, total.or(Some(downloaded)));
    Ok(())
}

async fn sha256_of_file(path: &PathBuf) -> Result<String, IpcError> {
    let path = path.clone();
    tokio::task::spawn_blocking(move || -> std::io::Result<String> {
        use std::io::Read;
        let mut f = std::fs::File::open(path)?;
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        Ok(hex::encode(hasher.finalize()))
    })
    .await
    .map_err(|e| err("UPDATER_IO", format!("Hash task failed: {e}")))?
    .map_err(|e| err("UPDATER_IO", format!("Cannot hash installer: {e}")))
}

pub async fn download_and_install_update(
    app: AppHandle,
    installer_url: String,
    installer_name: String,
    checksum_url: Option<String>,
) -> Result<(), IpcError> {
    if !is_allowed_url(&installer_url) {
        return Err(err("UPDATER_INVALID_URL", "Installer URL is not an allowed HTTPS GitHub URL."));
    }
    if let Some(c) = &checksum_url {
        if !is_allowed_url(c) {
            return Err(err("UPDATER_INVALID_URL", "Checksum URL is not an allowed HTTPS GitHub URL."));
        }
    }
    if installer_name.contains(['/', '\\', ':']) || !installer_name.ends_with(INSTALLER_SUFFIX) {
        return Err(err("UPDATER_INVALID_NAME", "Unexpected installer file name."));
    }
    if DOWNLOAD_IN_PROGRESS
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err(err("UPDATER_BUSY", "An update download is already in progress."));
    }
    let _guard = DownloadGuard;

    let dir = std::env::temp_dir().join("BitChord-Update");
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| err("UPDATER_IO", format!("Cannot create temp dir: {e}")))?;
    let installer_path = dir.join(&installer_name);
    let client = build_client(None)?;

    if let Err(e) = download_file(&app, &client, &installer_url, &installer_path).await {
        let _ = tokio::fs::remove_file(&installer_path).await;
        return Err(e);
    }

    emit_progress(&app, "verifying", 0, None);
    if let Some(sums_url) = checksum_url {
        let verify = async {
            let sums = client
                .get(&sums_url)
                .timeout(Duration::from_secs(30))
                .send()
                .await
                .and_then(|r| r.error_for_status())
                .map_err(|e| err("UPDATER_NETWORK", format!("Checksum download failed: {e}")))?
                .text()
                .await
                .map_err(|e| err("UPDATER_NETWORK", format!("Checksum read failed: {e}")))?;
            let expected = find_checksum(&sums, &installer_name).ok_or_else(|| {
                err("UPDATER_CHECKSUM", "Installer not listed in SHA256SUMS.txt.")
            })?;
            let actual = sha256_of_file(&installer_path).await?;
            if !actual.eq_ignore_ascii_case(&expected) {
                return Err(err(
                    "UPDATER_CHECKSUM",
                    "Checksum mismatch: the downloaded installer was rejected.",
                ));
            }
            Ok::<(), IpcError>(())
        };
        if let Err(e) = verify.await {
            let _ = tokio::fs::remove_file(&installer_path).await;
            return Err(e);
        }
    }

    emit_progress(&app, "installing", 0, None);
    let mut cmd = std::process::Command::new(&installer_path);
    cmd.args(["/SILENT", "/SP-", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP so the installer outlives this process.
        cmd.creation_flags(0x0000_0008 | 0x0000_0200);
    }
    cmd.spawn()
        .map_err(|e| err("UPDATER_LAUNCH", format!("Could not launch installer: {e}")))?;

    if let Some(state) = app.try_state::<AppState>() {
        state.engine.shutdown_discord_rpc();
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    app.exit(0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_numeric_comparison() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("v0.10.0", "0.9.9"));
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.1.1"));
        assert!(!is_newer("0.9.0", "0.10.0"));
        assert!(!is_newer("garbage", "0.1.0"));
        assert_eq!(parse_version("V1.2.3-beta.1"), Some((1, 2, 3)));
    }

    #[test]
    fn installer_asset_matching() {
        assert!(is_installer_asset("BitChord_0.2.0_x64-setup.exe"));
        assert!(!is_installer_asset("BitChord_0.2.0_x64.msi"));
        assert!(!is_installer_asset("SHA256SUMS.txt"));
    }

    #[test]
    fn parses_sha256sums() {
        let h = "a".repeat(64);
        let h2 = "B".repeat(64);
        let sums = format!("{h}  BitChord_0.1.0_x64-setup.exe\n{h2} *BitChord_0.2.0_x64-setup.exe\n");
        assert_eq!(find_checksum(&sums, "BitChord_0.1.0_x64-setup.exe"), Some(h));
        assert_eq!(
            find_checksum(&sums, "bitchord_0.2.0_x64-setup.exe"),
            Some("b".repeat(64))
        );
        assert_eq!(find_checksum(&sums, "missing.exe"), None);
        assert_eq!(find_checksum("short  x_x64-setup.exe", "x_x64-setup.exe"), None);
    }

    #[test]
    fn url_allow_list() {
        assert!(is_allowed_url("https://github.com/a/b/releases/download/v1/x.exe"));
        assert!(is_allowed_url("https://objects.githubusercontent.com/x"));
        assert!(!is_allowed_url("http://github.com/x"));
        assert!(!is_allowed_url("https://evil.com/github.com"));
        assert!(!is_allowed_url("https://github.com.evil.com/x"));
    }
}
