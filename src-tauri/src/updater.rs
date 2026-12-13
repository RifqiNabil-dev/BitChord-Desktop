//! Auto-updater: GitHub Releases check -> download -> SHA-256 verify -> silent Inno Setup install.
//!
//! Intentionally lives in the Tauri adapter (never in `bitchord-core`).
//!
//! Security model:
//! * Asset URLs are accepted only from the official repository's `releases/download/` path.
//! * `check_for_update` caches the verified result in Rust; the IPC install command takes **no**
//!   URL/name parameters, so a compromised WebView cannot choose what gets downloaded.
//! * SHA-256 verification is mandatory (fail-closed): the installer is deleted on any failure.
//! * Downloads are size-capped and the installer file name is strictly validated.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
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
const INSTALLER_PREFIX: &str = "BitChord_";
const INSTALLER_SUFFIX: &str = "_x64-setup.exe";
/// Hard cap for the installer download (250 MB).
const MAX_DOWNLOAD_BYTES: u64 = 250 * 1024 * 1024;
/// Hard cap for `SHA256SUMS.txt` (64 KB).
const MAX_CHECKSUM_BYTES: usize = 64 * 1024;
/// Hosts GitHub redirects release assets to.
const REDIRECT_CDN_HOSTS: [&str; 2] = [
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];
pub const PROGRESS_EVENT: &str = "updater://progress";

static DOWNLOAD_IN_PROGRESS: AtomicBool = AtomicBool::new(false);
/// Last verified result of `check_for_update()`; the only source of truth for installs.
static LAST_CHECK: Mutex<Option<UpdateCheckResult>> = Mutex::new(None);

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

/// Strict installer file name check: `BitChord_<ver>_x64-setup.exe`, no path components.
fn is_valid_installer_name(name: &str) -> bool {
    name.len() > INSTALLER_PREFIX.len() + INSTALLER_SUFFIX.len()
        && name.len() <= 128
        && name.starts_with(INSTALLER_PREFIX)
        && name.ends_with(INSTALLER_SUFFIX)
        && !name.contains("..")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '+'))
}

fn is_installer_asset(name: &str) -> bool {
    is_valid_installer_name(name)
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

/// Fail-closed digest check against `SHA256SUMS.txt` content.
fn verify_digest(sums: &str, installer_name: &str, actual_hex: &str) -> Result<(), IpcError> {
    let expected = find_checksum(sums, installer_name)
        .ok_or_else(|| err("UPDATER_CHECKSUM", "Installer not listed in SHA256SUMS.txt."))?;
    if !actual_hex.eq_ignore_ascii_case(&expected) {
        return Err(err(
            "UPDATER_CHECKSUM",
            "Checksum mismatch: the downloaded installer was rejected.",
        ));
    }
    Ok(())
}

/// Only `https://github.com/<owner>/<repo>/releases/download/...` of the official repository.
fn is_official_release_url(raw: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(raw) else {
        return false;
    };
    let prefix = format!("/{REPO_OWNER}/{REPO_NAME}/releases/download/");
    url.scheme() == "https"
        && url.host_str() == Some("github.com")
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.path().starts_with(&prefix)
        && !url.path().contains("..")
}

/// Redirect targets: the official release path on github.com, or GitHub's asset CDN hosts.
fn is_allowed_redirect_url(raw: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(raw) else {
        return false;
    };
    if url.scheme() != "https" || !url.username().is_empty() || url.port().is_some() {
        return false;
    }
    match url.host_str().map(str::to_ascii_lowercase).as_deref() {
        Some("github.com") => is_official_release_url(raw),
        Some(h) => REDIRECT_CDN_HOSTS.contains(&h),
        None => false,
    }
}

fn build_client(timeout: Option<Duration>) -> Result<reqwest::Client, IpcError> {
    let policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            attempt.error("too many redirects")
        } else if is_allowed_redirect_url(attempt.url().as_str()) {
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

    let result = build_result(release);
    *LAST_CHECK.lock().unwrap_or_else(|p| p.into_inner()) = Some(result.clone());
    Ok(result)
}

fn build_result(release: GithubRelease) -> UpdateCheckResult {
    let latest_version = release.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
    let update_available = is_newer(&latest_version, CORE_VERSION);

    // Only assets whose URL points at the official repository are ever exposed/cached.
    let installer = release
        .assets
        .iter()
        .find(|a| is_installer_asset(&a.name) && is_official_release_url(&a.browser_download_url));
    let checksum = release.assets.iter().find(|a| {
        a.name.eq_ignore_ascii_case(CHECKSUM_ASSET_NAME)
            && is_official_release_url(&a.browser_download_url)
    });
    let release_url = if release
        .html_url
        .starts_with(&format!("https://github.com/{REPO_OWNER}/{REPO_NAME}/"))
    {
        release.html_url
    } else {
        format!("https://github.com/{REPO_OWNER}/{REPO_NAME}/releases")
    };

    UpdateCheckResult {
        current_version: CORE_VERSION.to_string(),
        latest_version,
        update_available,
        release_notes: release.body.filter(|b| !b.trim().is_empty()),
        release_url,
        installer_url: installer.map(|a| a.browser_download_url.clone()),
        installer_name: installer.map(|a| a.name.clone()),
        checksum_url: checksum.map(|a| a.browser_download_url.clone()),
    }
}

/// Validated, install-ready request derived from a cached check result. Fail-closed.
#[derive(Debug, PartialEq, Eq)]
struct InstallRequest {
    installer_url: String,
    installer_name: String,
    checksum_url: String,
}

fn resolve_install_request(cached: Option<&UpdateCheckResult>) -> Result<InstallRequest, IpcError> {
    let c = cached.ok_or_else(|| {
        err("UPDATER_NO_CHECK", "Check for updates before installing.")
    })?;
    if !c.update_available {
        return Err(err("UPDATER_NO_UPDATE", "No newer version is available."));
    }
    let installer_url = c
        .installer_url
        .clone()
        .ok_or_else(|| err("UPDATER_INVALID_URL", "No installer in the release."))?;
    let installer_name = c
        .installer_name
        .clone()
        .ok_or_else(|| err("UPDATER_INVALID_NAME", "No installer in the release."))?;
    let checksum_url = c.checksum_url.clone().ok_or_else(|| {
        err(
            "UPDATER_CHECKSUM",
            "Release has no SHA256SUMS.txt; refusing to install an unverified update.",
        )
    })?;
    if !is_official_release_url(&installer_url) {
        return Err(err("UPDATER_INVALID_URL", "Installer URL is not from the official repository."));
    }
    if !is_official_release_url(&checksum_url) {
        return Err(err("UPDATER_INVALID_URL", "Checksum URL is not from the official repository."));
    }
    if !is_valid_installer_name(&installer_name) {
        return Err(err("UPDATER_INVALID_NAME", "Unexpected installer file name."));
    }
    Ok(InstallRequest {
        installer_url,
        installer_name,
        checksum_url,
    })
}

/// Returns an error if `downloaded` bytes exceed the cap.
fn enforce_size_cap(downloaded: u64, max: u64) -> Result<(), IpcError> {
    if downloaded > max {
        Err(err(
            "UPDATER_TOO_LARGE",
            format!("Download exceeds the maximum allowed size ({max} bytes)."),
        ))
    } else {
        Ok(())
    }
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
    dest: &Path,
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
    if let Some(t) = total {
        enforce_size_cap(t, MAX_DOWNLOAD_BYTES)?;
    }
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
        downloaded += chunk.len() as u64;
        enforce_size_cap(downloaded, MAX_DOWNLOAD_BYTES)?;
        file.write_all(&chunk)
            .await
            .map_err(|e| err("UPDATER_IO", format!("Write failed: {e}")))?;
        let pct = total
            .filter(|t| *t > 0)
            .map_or(-1, |t| (downloaded * 100 / t) as i32);
        if last_emit.elapsed() >= Duration::from_millis(100) || pct > last_percent {
            emit_progress(app, "downloading", downloaded, total);
            last_emit = Instant::now();
            last_percent = pct;
        }
    }
    file.flush()
        .await
        .map_err(|e| err("UPDATER_IO", format!("Flush failed: {e}")))?;
    emit_progress(app, "downloading", downloaded, total.or(Some(downloaded)));
    Ok(())
}

async fn sha256_of_file(path: &Path) -> Result<String, IpcError> {
    let path = path.to_path_buf();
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

/// Removes any stale `.exe` files left in the update directory.
async fn clean_stale_installers(dir: &Path) {
    if let Ok(mut rd) = tokio::fs::read_dir(dir).await {
        while let Ok(Some(entry)) = rd.next_entry().await {
            let p = entry.path();
            let is_exe = p
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
            if is_exe {
                let _ = tokio::fs::remove_file(&p).await;
            }
        }
    }
}

async fn fetch_checksums(client: &reqwest::Client, url: &str) -> Result<String, IpcError> {
    let resp = client
        .get(url)
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| err("UPDATER_NETWORK", format!("Checksum download failed: {e}")))?;
    if resp
        .content_length()
        .is_some_and(|l| l > MAX_CHECKSUM_BYTES as u64)
    {
        return Err(err("UPDATER_CHECKSUM", "SHA256SUMS.txt is unexpectedly large."));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| err("UPDATER_NETWORK", format!("Checksum read failed: {e}")))?;
    if bytes.len() > MAX_CHECKSUM_BYTES {
        return Err(err("UPDATER_CHECKSUM", "SHA256SUMS.txt is unexpectedly large."));
    }
    String::from_utf8(bytes.to_vec())
        .map_err(|_| err("UPDATER_CHECKSUM", "SHA256SUMS.txt is not valid UTF-8."))
}

/// Installs the update last returned by [`check_for_update`]. Takes no caller-supplied URLs.
pub async fn download_and_install_update(app: AppHandle) -> Result<(), IpcError> {
    let req = {
        let guard = LAST_CHECK.lock().unwrap_or_else(|p| p.into_inner());
        resolve_install_request(guard.as_ref())?
    };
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
    clean_stale_installers(&dir).await;
    let installer_path = dir.join(&req.installer_name);
    let client = build_client(None)?;

    // Fetch the expected digest first: fail-closed before downloading anything large.
    emit_progress(&app, "verifying", 0, None);
    let sums = fetch_checksums(&client, &req.checksum_url).await?;
    if find_checksum(&sums, &req.installer_name).is_none() {
        return Err(err("UPDATER_CHECKSUM", "Installer not listed in SHA256SUMS.txt."));
    }

    if let Err(e) = download_file(&app, &client, &req.installer_url, &installer_path).await {
        let _ = tokio::fs::remove_file(&installer_path).await;
        return Err(e);
    }

    emit_progress(&app, "verifying", 0, None);
    let verify = async {
        let actual = sha256_of_file(&installer_path).await?;
        verify_digest(&sums, &req.installer_name, &actual)
    };
    if let Err(e) = verify.await {
        let _ = tokio::fs::remove_file(&installer_path).await;
        return Err(e);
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
    if let Err(e) = cmd.spawn() {
        let _ = tokio::fs::remove_file(&installer_path).await;
        return Err(err("UPDATER_LAUNCH", format!("Could not launch installer: {e}")));
    }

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

    const GOOD_URL: &str =
        "https://github.com/RifqiNabil-dev/BitChord-Desktop/releases/download/v9.0.0/BitChord_9.0.0_x64-setup.exe";
    const GOOD_SUMS: &str =
        "https://github.com/RifqiNabil-dev/BitChord-Desktop/releases/download/v9.0.0/SHA256SUMS.txt";

    fn cached(installer: Option<&str>, checksum: Option<&str>) -> UpdateCheckResult {
        UpdateCheckResult {
            current_version: "0.1.0".into(),
            latest_version: "9.0.0".into(),
            update_available: true,
            release_notes: None,
            release_url: String::new(),
            installer_url: installer.map(String::from),
            installer_name: Some("BitChord_9.0.0_x64-setup.exe".into()),
            checksum_url: checksum.map(String::from),
        }
    }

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
    fn official_url_only() {
        assert!(is_official_release_url(GOOD_URL));
        // Other GitHub repository.
        assert!(!is_official_release_url(
            "https://github.com/evil/repo/releases/download/v1.0.0/BitChord_1.0.0_x64-setup.exe"
        ));
        // Same repo, but not a release download.
        assert!(!is_official_release_url(
            "https://github.com/RifqiNabil-dev/BitChord-Desktop/raw/main/x.exe"
        ));
        // Repo-prefix lookalike, http, userinfo, port, lookalike hosts, traversal.
        assert!(!is_official_release_url(
            "https://github.com/RifqiNabil-dev/BitChord-Desktop-evil/releases/download/v1/x.exe"
        ));
        assert!(!is_official_release_url(&GOOD_URL.replace("https", "http")));
        assert!(!is_official_release_url(&GOOD_URL.replace("github.com", "evil@github.com")));
        assert!(!is_official_release_url(&GOOD_URL.replace("github.com", "github.com:444")));
        assert!(!is_official_release_url("https://github.com.evil.com/RifqiNabil-dev/BitChord-Desktop/releases/download/a"));
        assert!(!is_official_release_url("https://objects.githubusercontent.com/x"));
        assert!(!is_official_release_url(
            "https://github.com/RifqiNabil-dev/BitChord-Desktop/releases/download/../../../evil/x.exe"
        ));
    }

    #[test]
    fn redirect_allow_list() {
        assert!(is_allowed_redirect_url(GOOD_URL));
        assert!(is_allowed_redirect_url("https://objects.githubusercontent.com/x"));
        assert!(is_allowed_redirect_url("https://release-assets.githubusercontent.com/x"));
        assert!(!is_allowed_redirect_url("http://objects.githubusercontent.com/x"));
        assert!(!is_allowed_redirect_url("https://github.com/evil/repo/releases/download/v1/x.exe"));
        assert!(!is_allowed_redirect_url("https://evil.com/github.com"));
        assert!(!is_allowed_redirect_url("https://githubusercontent.com.evil.com/x"));
    }

    #[test]
    fn installer_name_validation() {
        assert!(is_valid_installer_name("BitChord_1.2.3_x64-setup.exe"));
        assert!(is_valid_installer_name("BitChord_1.2.3-beta.1_x64-setup.exe"));
        for bad in [
            "../BitChord_1.0.0_x64-setup.exe",
            "BitChord_1.0.0/../x_x64-setup.exe",
            "dir/BitChord_1.0.0_x64-setup.exe",
            "dir\\BitChord_1.0.0_x64-setup.exe",
            "BitChord_..1_x64-setup.exe",
            "BitChord_1.0.0_x64-setup.exe\0.txt",
            "BitChord_1.0.0\0_x64-setup.exe",
            "Other_1.0.0_x64-setup.exe",
            "BitChord_1.0.0_x64-setup.msi",
            "BitChord__x64-setup.exe",
            "C:BitChord_1.0.0_x64-setup.exe",
            "",
        ] {
            assert!(!is_valid_installer_name(bad), "should reject {bad:?}");
        }
    }

    #[test]
    fn rejects_foreign_repo_assets_in_release() {
        let release = GithubRelease {
            tag_name: "v9.0.0".into(),
            body: None,
            html_url: "https://evil.example/x".into(),
            assets: vec![
                GithubAsset {
                    name: "BitChord_9.0.0_x64-setup.exe".into(),
                    browser_download_url:
                        "https://github.com/evil/repo/releases/download/v1.0.0/BitChord_1.0.0_x64-setup.exe"
                            .into(),
                },
                GithubAsset {
                    name: "SHA256SUMS.txt".into(),
                    browser_download_url: GOOD_SUMS.into(),
                },
            ],
        };
        let r = build_result(release);
        assert!(r.installer_url.is_none());
        assert!(r.release_url.starts_with("https://github.com/RifqiNabil-dev/BitChord-Desktop/"));
        assert!(resolve_install_request(Some(&r)).is_err());
    }

    #[test]
    fn install_request_fail_closed() {
        // Happy path.
        let ok = cached(Some(GOOD_URL), Some(GOOD_SUMS));
        assert!(resolve_install_request(Some(&ok)).is_ok());
        // No prior check.
        assert!(resolve_install_request(None).is_err());
        // Missing checksum URL => refuse.
        let no_sum = cached(Some(GOOD_URL), None);
        assert_eq!(resolve_install_request(Some(&no_sum)).unwrap_err().code, "UPDATER_CHECKSUM");
        // Foreign installer / checksum URL.
        let evil = "https://github.com/evil/repo/releases/download/v1.0.0/BitChord_1.0.0_x64-setup.exe";
        assert!(resolve_install_request(Some(&cached(Some(evil), Some(GOOD_SUMS)))).is_err());
        assert!(resolve_install_request(Some(&cached(Some(GOOD_URL), Some(evil)))).is_err());
        // Bad name.
        let mut bad = cached(Some(GOOD_URL), Some(GOOD_SUMS));
        bad.installer_name = Some("..\\evil.exe".into());
        assert!(resolve_install_request(Some(&bad)).is_err());
        // No update available.
        let mut none = cached(Some(GOOD_URL), Some(GOOD_SUMS));
        none.update_available = false;
        assert!(resolve_install_request(Some(&none)).is_err());
    }

    #[test]
    fn digest_verification_fail_closed() {
        let name = "BitChord_9.0.0_x64-setup.exe";
        let h = "ab".repeat(32);
        let sums = format!("{h}  {name}\n");
        assert!(verify_digest(&sums, name, &h).is_ok());
        assert!(verify_digest(&sums, name, &h.to_uppercase()).is_ok());
        // Mismatch.
        let other = "cd".repeat(32);
        assert_eq!(verify_digest(&sums, name, &other).unwrap_err().code, "UPDATER_CHECKSUM");
        // Name missing from SHA256SUMS.txt.
        assert!(verify_digest(&sums, "BitChord_8.0.0_x64-setup.exe", &h).is_err());
        assert!(verify_digest("", name, &h).is_err());
    }

    #[test]
    fn size_cap_enforced() {
        assert!(enforce_size_cap(MAX_DOWNLOAD_BYTES, MAX_DOWNLOAD_BYTES).is_ok());
        let e = enforce_size_cap(MAX_DOWNLOAD_BYTES + 1, MAX_DOWNLOAD_BYTES).unwrap_err();
        assert_eq!(e.code, "UPDATER_TOO_LARGE");
        assert_eq!(MAX_DOWNLOAD_BYTES, 250 * 1024 * 1024);
    }
}
