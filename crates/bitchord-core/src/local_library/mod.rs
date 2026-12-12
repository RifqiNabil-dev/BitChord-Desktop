pub mod metadata;
pub mod webdav;

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use chrono::Utc;
use sha1::{Digest, Sha1};
use url::{Host, Url};

use crate::audio::AudioSourceSpec;
use crate::error::{CoreError, CoreResult};
use crate::local_library::metadata::extract_metadata_from_file;
use crate::local_library::webdav::{build_basic_auth_header, scan_webdav_folder};
use crate::models::{
    LocalFolder, LocalLibrarySettings, LocalScanSummary, LocalSourceKind, LocalTrack,
    NetworkShareConfig, NON_MUSIC_FILTER_MIN_DURATION_MS,
};
use crate::storage::Database;

/// Supported audio file extensions for local folders, SMB shares, and WebDAV servers.
pub const SUPPORTED_AUDIO_EXTENSIONS: &[&str] =
    &["flac", "wav", "alac", "mp3", "m4a", "opus", "ogg"];

const MAX_DIR_DEPTH: usize = 16;

/// Returns `true` if `ext` (case-insensitive, with or without leading dot) is a supported audio format.
pub fn is_supported_audio_extension(ext: &str) -> bool {
    let clean = ext.trim().trim_start_matches('.');
    SUPPORTED_AUDIO_EXTENSIONS
        .iter()
        .any(|supported| supported.eq_ignore_ascii_case(clean))
}

/// Returns `true` if `video_id` identifies an indexed local/SMB/WebDAV track (`local:...`).
pub fn is_local_track_id(video_id: &str) -> bool {
    video_id.starts_with("local:")
}

/// Derives a deterministic `local:<16-hex>` ID for a file path or WebDAV URL.
pub fn derive_local_track_id(uri: &str) -> String {
    let mut hasher = Sha1::new();
    hasher.update(uri.trim().as_bytes());
    let digest = hex::encode(hasher.finalize());
    format!("local:{}", &digest[..16])
}

/// Derives a deterministic folder ID from `(kind, normalized_path)`.
pub fn derive_folder_id(kind: LocalSourceKind, normalized_path: &str) -> String {
    let mut hasher = Sha1::new();
    hasher.update(kind.as_db_str().as_bytes());
    hasher.update(b"::");
    hasher.update(normalized_path.to_ascii_lowercase().as_bytes());
    let digest = hex::encode(hasher.finalize());
    format!("fld_{}", &digest[..16])
}

/// Normalizes a local Windows directory path or SMB UNC path (`\\server\share` or `smb://server/share`).
pub fn normalize_local_or_smb_path(raw: &str) -> CoreResult<(LocalSourceKind, String)> {
    let trimmed = raw.trim().trim_matches('"');
    if trimmed.is_empty() {
        return Err(CoreError::InvalidInput(
            "Folder path cannot be empty".to_string(),
        ));
    }

    // Support `smb://server/share/subpath` by translating to Windows UNC `\\server\share\subpath`.
    if trimmed.to_ascii_lowercase().starts_with("smb://") {
        let rest = &trimmed[6..];
        let cleaned = rest.trim_matches('/').replace('/', "\\");
        let parts: Vec<&str> = cleaned.split('\\').filter(|s| !s.is_empty()).collect();
        if parts.len() < 2 {
            return Err(CoreError::InvalidInput(
                "SMB path must include both server and share (e.g. \\\\server\\share)".to_string(),
            ));
        }
        return Ok((LocalSourceKind::Smb, format!("\\\\{}", parts.join("\\"))));
    }

    // Standard Windows UNC path `\\server\share`
    if trimmed.starts_with("\\\\") {
        let rest = trimmed.trim_start_matches('\\').replace('/', "\\");
        let parts: Vec<&str> = rest.split('\\').filter(|s| !s.is_empty()).collect();
        if parts.len() < 2 {
            return Err(CoreError::InvalidInput(
                "SMB UNC path must include both server and share (e.g. \\\\server\\share)"
                    .to_string(),
            ));
        }
        return Ok((LocalSourceKind::Smb, format!("\\\\{}", parts.join("\\"))));
    }

    // Reject HTTP/HTTPS URLs here (those belong to WebDAV).
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Err(CoreError::InvalidInput(
            "Use WebDAV network share configuration for http(s):// URLs".to_string(),
        ));
    }

    let normalized = trimmed
        .trim_end_matches(['\\', '/'])
        .to_string();
    // Preserve drive root like `C:\`
    let final_path = if normalized.len() == 2 && normalized.ends_with(':') {
        format!("{normalized}\\")
    } else {
        normalized
    };
    Ok((LocalSourceKind::Local, final_path))
}

fn is_local_or_lan_ipv4(ip: Ipv4Addr) -> bool {
    ip.is_loopback() || ip.is_private() || ip.is_link_local()
}

fn is_local_or_lan_ipv6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_local_or_lan_ipv4(v4);
    }
    let seg0 = ip.segments()[0];
    ip.is_loopback()
        || (seg0 & 0xfe00) == 0xfc00 // fc00::/7 unique-local (ULA)
        || (seg0 & 0xffc0) == 0xfe80 // fe80::/10 link-local
}

fn is_local_or_lan_webdav_host(url: &Url) -> bool {
    let Some(host) = url.host() else {
        return false;
    };
    match host {
        Host::Domain(domain) => {
            let normalized = domain.trim_end_matches('.').to_ascii_lowercase();
            if normalized == "localhost"
                || normalized.ends_with(".localhost")
                || (normalized.len() > 6 && normalized.ends_with(".local"))
            {
                return true;
            }
            if let Ok(ip) = normalized.parse::<IpAddr>() {
                return match ip {
                    IpAddr::V4(v4) => is_local_or_lan_ipv4(v4),
                    IpAddr::V6(v6) => is_local_or_lan_ipv6(v6),
                };
            }
            false
        }
        Host::Ipv4(v4) => is_local_or_lan_ipv4(v4),
        Host::Ipv6(v6) => is_local_or_lan_ipv6(v6),
    }
}

/// Normalizes and validates a WebDAV `http://` or `https://` URL.
/// Rejects plaintext `http://` for public hosts so HTTP Basic Auth credentials are never sent unencrypted over the internet.
pub fn normalize_webdav_url(raw: &str) -> CoreResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CoreError::InvalidInput(
            "WebDAV URL cannot be empty".to_string(),
        ));
    }
    let parsed = Url::parse(trimmed)
        .map_err(|e| CoreError::InvalidInput(format!("Invalid WebDAV URL: {e}")))?;
    if parsed.host().is_none() {
        return Err(CoreError::InvalidInput(
            "WebDAV URL must contain a valid host".to_string(),
        ));
    }
    match parsed.scheme() {
        "https" => Ok(parsed.to_string().trim_end_matches('/').to_string()),
        "http" => {
            if is_local_or_lan_webdav_host(&parsed) {
                Ok(parsed.to_string().trim_end_matches('/').to_string())
            } else {
                Err(CoreError::InvalidInput(
                    "Plaintext http:// WebDAV is only permitted for local/LAN hosts; use https:// for public hosts".to_string(),
                ))
            }
        }
        other => Err(CoreError::InvalidInput(format!(
            "Unsupported WebDAV scheme '{other}'; expected http:// or https://"
        ))),
    }
}

fn default_folder_display_name(kind: LocalSourceKind, normalized_path: &str) -> String {
    match kind {
        LocalSourceKind::WebDav => Url::parse(normalized_path)
            .ok()
            .and_then(|u| {
                let seg = u
                    .path_segments()
                    .and_then(|mut s| s.rfind(|part| !part.is_empty()))
                    .map(webdav::percent_decode);
                match (u.host_str(), seg) {
                    (Some(host), Some(folder)) => Some(format!("{host} / {folder}")),
                    (Some(host), None) => Some(host.to_string()),
                    _ => None,
                }
            })
            .unwrap_or_else(|| normalized_path.to_string()),
        LocalSourceKind::Smb => {
            let parts: Vec<&str> = normalized_path
                .trim_start_matches('\\')
                .split('\\')
                .filter(|s| !s.is_empty())
                .collect();
            if parts.len() >= 2 {
                format!("{} ({})", parts.last().unwrap(), parts[0])
            } else {
                normalized_path.to_string()
            }
        }
        LocalSourceKind::Local => Path::new(normalized_path)
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| normalized_path.to_string()),
    }
}

/// Pure-Rust recursive directory scanner for local Windows folders and SMB UNC shares.
pub fn scan_filesystem_folder(folder: &LocalFolder) -> (Vec<LocalTrack>, Vec<String>) {
    let root = PathBuf::from(&folder.path);
    let mut tracks = Vec::new();
    let mut errors = Vec::new();

    if !root.exists() {
        errors.push(format!(
            "Folder or SMB share is unreachable or does not exist: {}",
            folder.path
        ));
        return (tracks, errors);
    }

    let now = Utc::now().timestamp();
    let mut visited_dirs: HashSet<PathBuf> = HashSet::new();
    let mut stack: Vec<(PathBuf, usize)> = vec![(root, 0)];

    while let Some((dir, depth)) = stack.pop() {
        let canonical_key = std::fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
        if !visited_dirs.insert(canonical_key) {
            continue;
        }

        let entries = match std::fs::read_dir(&dir) {
            Ok(rd) => rd,
            Err(e) => {
                errors.push(format!("Cannot read directory '{}': {e}", dir.display()));
                continue;
            }
        };

        for entry_res in entries {
            let Ok(entry) = entry_res else {
                continue;
            };
            let path = entry.path();
            let Ok(file_type) = entry.file_type() else {
                continue;
            };

            if file_type.is_dir() {
                if depth < MAX_DIR_DEPTH {
                    stack.push((path, depth + 1));
                }
                continue;
            }

            if !file_type.is_file() {
                continue;
            }

            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            if !is_supported_audio_extension(ext) {
                continue;
            }

            let file_path_str = path.to_string_lossy().into_owned();
            let fs_meta = entry.metadata().ok();
            let file_size = fs_meta.as_ref().map(|m| m.len());
            let modified_at = fs_meta
                .as_ref()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64);

            let meta = extract_metadata_from_file(&path);
            tracks.push(LocalTrack {
                id: derive_local_track_id(&file_path_str),
                folder_id: folder.id.clone(),
                source_kind: folder.kind,
                file_path: file_path_str,
                title: meta.title,
                artist: meta.artist,
                album: meta.album,
                track_number: meta.track_number,
                duration_ms: meta.duration_ms,
                codec: meta.codec,
                sample_rate_hz: meta.sample_rate_hz,
                bit_depth: meta.bit_depth,
                channels: meta.channels,
                bitrate_kbps: meta.bitrate_kbps,
                file_size,
                modified_at,
                artwork_data_url: meta.artwork_data_url,
                indexed_at: now,
            });
        }
    }

    (tracks, errors)
}

/// Manages configured local folders, SMB shares, WebDAV servers, indexing, and playback source resolution.
pub struct LocalLibraryManager {
    db: Arc<Database>,
    http: reqwest::Client,
}

impl LocalLibraryManager {
    pub fn new(db: Arc<Database>) -> CoreResult<Self> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(20))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self { db, http })
    }

    pub fn list_folders(&self) -> CoreResult<Vec<LocalFolder>> {
        self.db.list_local_folders()
    }

    /// Adds a local Windows folder (or SMB UNC path if `\\server\share` is passed).
    pub fn add_local_folder(
        &self,
        raw_path: &str,
        custom_name: Option<&str>,
    ) -> CoreResult<LocalFolder> {
        let (kind, normalized_path) = normalize_local_or_smb_path(raw_path)?;
        let name = custom_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| default_folder_display_name(kind, &normalized_path));
        let now = Utc::now().timestamp();
        let folder = LocalFolder {
            id: derive_folder_id(kind, &normalized_path),
            kind,
            name,
            path: normalized_path,
            username: None,
            password: None,
            has_password: false,
            enabled: true,
            last_scanned_at: None,
            track_count: 0,
            created_at: now,
            updated_at: now,
        };
        self.db.upsert_local_folder(&folder)
    }

    /// Configures an SMB (`\\server\share` / `smb://...`) or WebDAV (`http(s)://...`) network share.
    pub fn configure_network_share(&self, cfg: NetworkShareConfig) -> CoreResult<LocalFolder> {
        let (kind, normalized_path) = match cfg.kind {
            LocalSourceKind::WebDav => (LocalSourceKind::WebDav, normalize_webdav_url(&cfg.path)?),
            LocalSourceKind::Smb => {
                let (detected, norm) = normalize_local_or_smb_path(&cfg.path)?;
                if detected != LocalSourceKind::Smb {
                    return Err(CoreError::InvalidInput(
                        "SMB share path must start with \\\\server\\share or smb://server/share"
                            .to_string(),
                    ));
                }
                (LocalSourceKind::Smb, norm)
            }
            LocalSourceKind::Local => normalize_local_or_smb_path(&cfg.path)?,
        };

        let name = cfg
            .name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| default_folder_display_name(kind, &normalized_path));

        let username = cfg
            .username
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let password = cfg.password.filter(|p| !p.is_empty());
        let has_password = password.is_some();
        let now = Utc::now().timestamp();

        let folder = LocalFolder {
            id: derive_folder_id(kind, &normalized_path),
            kind,
            name,
            path: normalized_path,
            username,
            password,
            has_password,
            enabled: true,
            last_scanned_at: None,
            track_count: 0,
            created_at: now,
            updated_at: now,
        };
        self.db.upsert_local_folder(&folder)
    }

    pub fn remove_folder(&self, folder_id: &str) -> CoreResult<bool> {
        self.db.remove_local_folder(folder_id)
    }

    pub fn get_settings(&self) -> CoreResult<LocalLibrarySettings> {
        self.db.get_local_library_settings()
    }

    pub fn set_filter_non_music(&self, enabled: bool) -> CoreResult<LocalLibrarySettings> {
        self.db.set_local_filter_non_music(enabled)
    }

    /// Returns indexed tracks applying the persisted (or overridden) `filter_non_music_audio` rule.
    pub fn get_tracks(&self, filter_non_music_override: Option<bool>) -> CoreResult<Vec<LocalTrack>> {
        let filter = match filter_non_music_override {
            Some(v) => v,
            None => self.db.get_local_library_settings()?.filter_non_music_audio,
        };
        self.db.list_local_tracks(filter)
    }

    /// Scans all enabled local folders, SMB shares, and WebDAV servers and updates the SQLite index.
    pub async fn scan_library(&self, folder_id: Option<&str>) -> CoreResult<LocalScanSummary> {
        let all_folders = self.db.list_local_folders()?;
        let targets: Vec<LocalFolder> = match folder_id {
            Some(id) => all_folders.into_iter().filter(|f| f.id == id).collect(),
            None => all_folders.into_iter().filter(|f| f.enabled).collect(),
        };

        let filter_non_music = self.db.get_local_library_settings()?.filter_non_music_audio;
        let mut summary = LocalScanSummary::default();

        for folder in targets {
            summary.folders_scanned += 1;
            let scanned_at = Utc::now().timestamp();

            let (tracks, errs) = match folder.kind {
                LocalSourceKind::Local | LocalSourceKind::Smb => {
                    let folder_clone = folder.clone();
                    tokio::task::spawn_blocking(move || scan_filesystem_folder(&folder_clone))
                        .await
                        .map_err(|e| {
                            CoreError::InvalidInput(format!("Local scan worker failed: {e}"))
                        })?
                }
                LocalSourceKind::WebDav => match scan_webdav_folder(&self.http, &folder).await {
                    Ok(res) => res,
                    Err(e) => (Vec::new(), vec![e.to_string()]),
                },
            };

            summary.errors.extend(errs);

            let filtered_out = if filter_non_music {
                tracks
                    .iter()
                    .filter(|t| {
                        t.duration_ms
                            .is_some_and(|ms| ms < NON_MUSIC_FILTER_MIN_DURATION_MS)
                    })
                    .count()
            } else {
                0
            };

            let indexed = self
                .db
                .replace_folder_tracks(&folder.id, &tracks, scanned_at)?;
            summary.tracks_indexed += indexed;
            summary.tracks_filtered_out += filtered_out;
        }

        Ok(summary)
    }

    /// Resolves an indexed `local:...` track into an `AudioSourceSpec` ready for `AudioEngine`.
    pub fn resolve_audio_source(&self, track_id: &str) -> CoreResult<AudioSourceSpec> {
        let track = self.db.get_local_track(track_id)?.ok_or_else(|| {
            CoreError::InvalidInput(format!("Local library track not found: {track_id}"))
        })?;

        match track.source_kind {
            LocalSourceKind::Local | LocalSourceKind::Smb => Ok(AudioSourceSpec::File {
                path: PathBuf::from(&track.file_path),
                source_name: track.source_kind.display_source_name().to_string(),
            }),
            LocalSourceKind::WebDav => {
                let mut headers = HashMap::new();
                headers.insert("User-Agent".to_string(), "BitChord/0.1".to_string());
                let mut allow_private_origin = false;
                if let Ok(Some(folder)) = self.db.get_local_folder(&track.folder_id) {
                    let same_origin = Url::parse(&folder.path)
                        .ok()
                        .zip(Url::parse(&track.file_path).ok())
                        .is_some_and(|(root, target)| webdav::is_within_webdav_root(&root, &target));
                    allow_private_origin = same_origin;
                    if same_origin {
                        if let Some(auth) = build_basic_auth_header(
                            folder.username.as_deref(),
                            folder.password.as_deref(),
                        ) {
                            headers.insert("Authorization".to_string(), auth);
                        }
                    }
                }
                let hint_ext = Path::new(&track.file_path)
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|s| s.to_ascii_lowercase());
                Ok(AudioSourceSpec::Http {
                    url: track.file_path,
                    headers,
                    content_length: track.file_size,
                    source_name: LocalSourceKind::WebDav.display_source_name().to_string(),
                    claimed_bitrate_kbps: track.bitrate_kbps,
                    hint_extension: hint_ext,
                    loudness_db: None,
                    allow_private_origin,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local_library::metadata::{base64_decode, base64_encode, extract_metadata_from_bytes};
    use crate::local_library::webdav::parse_propfind_xml;

    /// Builds a valid PCM 16-bit 44.1 kHz stereo WAV buffer of `duration_secs` seconds with LIST/INFO tags.
    fn build_test_wav_with_tags(duration_secs: u32, title: &str, artist: &str, album: &str) -> Vec<u8> {
        let sample_rate: u32 = 44_100;
        let channels: u16 = 2;
        let bits_per_sample: u16 = 16;
        let byte_rate: u32 = sample_rate * channels as u32 * (bits_per_sample as u32 / 8);
        let block_align: u16 = channels * (bits_per_sample / 8);
        let data_bytes: u32 = byte_rate * duration_secs;

        let mut info_subchunks = Vec::new();
        for (tag, val) in [(b"INAM", title), (b"IART", artist), (b"IPRD", album), (b"ITRK", "4")] {
            let mut bytes = val.as_bytes().to_vec();
            bytes.push(0);
            info_subchunks.extend_from_slice(tag);
            info_subchunks.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            info_subchunks.extend_from_slice(&bytes);
            if bytes.len() % 2 == 1 {
                info_subchunks.push(0);
            }
        }

        let list_len = 4 + info_subchunks.len() as u32;
        // For fast tests we declare `data` chunk length = `data_bytes` in header while only writing 64 bytes of PCM.
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + 8 + list_len + data_bytes).to_le_bytes());
        out.extend_from_slice(b"WAVE");

        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes()); // PCM
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&sample_rate.to_le_bytes());
        out.extend_from_slice(&byte_rate.to_le_bytes());
        out.extend_from_slice(&block_align.to_le_bytes());
        out.extend_from_slice(&bits_per_sample.to_le_bytes());

        out.extend_from_slice(b"LIST");
        out.extend_from_slice(&list_len.to_le_bytes());
        out.extend_from_slice(b"INFO");
        out.extend_from_slice(&info_subchunks);

        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_bytes.to_le_bytes());
        out.extend_from_slice(&[0u8; 64]);
        out
    }

    #[test]
    fn test_base64_roundtrip() {
        let raw = b"BitChord:WebDAV-Secret-2026!";
        let enc = base64_encode(raw);
        assert_eq!(base64_decode(&enc).unwrap(), raw);
    }

    #[test]
    fn test_supported_audio_extensions() {
        for ext in ["flac", "WAV", "Alac", "mp3", "m4a", "opus", "ogg", ".FLAC"] {
            assert!(is_supported_audio_extension(ext), "expected {ext} supported");
        }
        for ext in ["txt", "jpg", "mp4", "exe", ""] {
            assert!(!is_supported_audio_extension(ext), "expected {ext} unsupported");
        }
    }

    #[test]
    fn test_path_normalization_local_smb_and_webdav() {
        let (kind, path) = normalize_local_or_smb_path(r"\\nas.local\music\FLAC\").unwrap();
        assert_eq!(kind, LocalSourceKind::Smb);
        assert_eq!(path, r"\\nas.local\music\FLAC");

        let (kind2, path2) = normalize_local_or_smb_path("smb://192.168.1.10/Media/Songs").unwrap();
        assert_eq!(kind2, LocalSourceKind::Smb);
        assert_eq!(path2, r"\\192.168.1.10\Media\Songs");

        let (kind3, path3) = normalize_local_or_smb_path(r"C:\Users\Test\Music\").unwrap();
        assert_eq!(kind3, LocalSourceKind::Local);
        assert_eq!(path3, r"C:\Users\Test\Music");

        let dav = normalize_webdav_url("https://cloud.example.com/remote.php/dav/files/user/Music/").unwrap();
        assert_eq!(dav, "https://cloud.example.com/remote.php/dav/files/user/Music");
        assert!(normalize_webdav_url("ftp://cloud.example.com/music").is_err());

        // Plaintext http:// must be rejected for public hosts
        for public_http in [
            "http://cloud.example.com/dav/music",
            "http://8.8.8.8/dav",
            "http://[2606:4700:4700::1111]/dav",
        ] {
            assert!(
                normalize_webdav_url(public_http).is_err(),
                "expected public plaintext http:// WebDAV to be rejected: {public_http}"
            );
        }

        // Plaintext http:// is allowed for localhost, *.local, loopback, RFC1918/link-local IPv4, and ULA/link-local IPv6
        for lan_http in [
            "http://localhost:8080/dav/",
            "http://nas.local/webdav/Music",
            "http://127.0.0.1:8080/dav",
            "http://10.0.0.5/dav",
            "http://172.16.0.10/dav",
            "http://192.168.1.50/dav",
            "http://169.254.1.10/dav",
            "http://[::1]:8080/dav",
            "http://[fd12:3456::1]/dav",
            "http://[fe80::1]/dav",
        ] {
            assert!(
                normalize_webdav_url(lan_http).is_ok(),
                "expected local/LAN http:// WebDAV to be allowed: {lan_http}"
            );
        }
    }

    #[test]
    fn test_webdav_propfind_xml_parser() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
        <D:multistatus xmlns:D="DAV:">
          <D:response>
            <D:href>/dav/Music/</D:href>
            <D:propstat>
              <D:prop>
                <D:resourcetype><D:collection/></D:resourcetype>
              </D:prop>
            </D:propstat>
          </D:response>
          <D:response>
            <D:href>/dav/Music/01%20Midnight%20City.flac</D:href>
            <D:propstat>
              <D:prop>
                <D:resourcetype/>
                <D:getcontentlength>34819200</D:getcontentlength>
                <D:displayname>01 Midnight City.flac</D:displayname>
              </D:prop>
            </D:propstat>
          </D:response>
        </D:multistatus>"#;

        let entries = parse_propfind_xml(xml);
        assert_eq!(entries.len(), 2);
        assert!(entries[0].is_collection);
        assert!(!entries[1].is_collection);
        assert_eq!(entries[1].content_length, Some(34_819_200));
        assert_eq!(entries[1].display_name.as_deref(), Some("01 Midnight City.flac"));
    }

    #[test]
    fn test_wav_metadata_extraction() {
        let wav = build_test_wav_with_tags(185, "Starlight", "Muse", "Black Holes");
        let meta = extract_metadata_from_bytes(&wav, Some("wav"), "04 Starlight.wav", Some(wav.len() as u64));
        assert_eq!(meta.title, "Starlight");
        assert_eq!(meta.artist, "Muse");
        assert_eq!(meta.album.as_deref(), Some("Black Holes"));
        assert_eq!(meta.track_number, Some(4));
        assert_eq!(meta.duration_ms, Some(185_000));
        assert_eq!(meta.codec.as_deref(), Some("WAV"));
        assert_eq!(meta.sample_rate_hz, Some(44_100));
        assert_eq!(meta.bit_depth, Some(16));
        assert_eq!(meta.channels, Some(2));
    }

    #[tokio::test]
    async fn test_local_folder_scan_and_30s_non_music_filter() {
        let tmp_dir = std::env::temp_dir().join(format!("bitchord-local-scan-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp_dir).unwrap();

        let short_clip = tmp_dir.join("notification_ding.wav");
        let full_song = tmp_dir.join("midnight_drive.wav");
        let ignored_txt = tmp_dir.join("notes.txt");

        std::fs::write(&short_clip, build_test_wav_with_tags(12, "Ping", "System", "SFX")).unwrap();
        std::fs::write(&full_song, build_test_wav_with_tags(210, "Midnight Drive", "Synthwave", "Night")).unwrap();
        std::fs::write(&ignored_txt, b"not audio").unwrap();

        let db = Arc::new(Database::open_in_memory().unwrap());
        let mgr = LocalLibraryManager::new(db).unwrap();

        // Default filter_non_music_audio must be true.
        assert!(mgr.get_settings().unwrap().filter_non_music_audio);

        let folder = mgr
            .add_local_folder(&tmp_dir.to_string_lossy(), Some("Test Music"))
            .unwrap();
        assert_eq!(folder.kind, LocalSourceKind::Local);

        let summary = mgr.scan_library(None).await.unwrap();
        assert_eq!(summary.folders_scanned, 1);
        assert_eq!(summary.tracks_indexed, 2);
        assert_eq!(summary.tracks_filtered_out, 1);

        // With default filter ON (<30s hidden): only the 210s song is returned.
        let filtered_tracks = mgr.get_tracks(None).unwrap();
        assert_eq!(filtered_tracks.len(), 1);
        assert_eq!(filtered_tracks[0].title, "Midnight Drive");
        assert!(is_local_track_id(&filtered_tracks[0].id));

        // Turn filter OFF -> both 12s and 210s clips are returned without rescanning.
        mgr.set_filter_non_music(false).unwrap();
        let all_tracks = mgr.get_tracks(None).unwrap();
        assert_eq!(all_tracks.len(), 2);

        // Resolving audio source spec produces AudioSourceSpec::File with "Local Music" source name.
        let spec = mgr.resolve_audio_source(&filtered_tracks[0].id).unwrap();
        match spec {
            AudioSourceSpec::File { path, source_name } => {
                assert_eq!(source_name, "Local Music");
                assert_eq!(path, full_song);
            }
            other => panic!("expected File spec, got {other:?}"),
        }

        // Removing folder cascades track deletion.
        assert!(mgr.remove_folder(&folder.id).unwrap());
        assert!(mgr.get_tracks(Some(false)).unwrap().is_empty());

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
