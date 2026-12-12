use std::collections::{HashSet, VecDeque};
use std::time::Duration;

use chrono::Utc;
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, LOCATION, RANGE, USER_AGENT};
use reqwest::redirect::Policy;
use reqwest::Method;
use url::Url;

use crate::error::{CoreError, CoreResult};
use crate::local_library::metadata::{base64_encode, extract_metadata_from_bytes};
use crate::local_library::{derive_local_track_id, is_supported_audio_extension};
use crate::models::{LocalFolder, LocalSourceKind, LocalTrack};

const MAX_WEBDAV_DEPTH: usize = 8;
const MAX_WEBDAV_FILES: usize = 5000;
const WEBDAV_PROBE_BYTES: u64 = 131_072; // 128 KiB initial header/tag probe
const MAX_WEBDAV_REDIRECTS: usize = 5;
/// Maximum XML response body size accepted from WebDAV `PROPFIND` (4 MiB).
pub const MAX_WEBDAV_XML_BYTES: usize = 4 * 1024 * 1024;

pub(crate) fn is_same_origin(a: &Url, b: &Url) -> bool {
    a.scheme() == b.scheme()
        && a.host_str() == b.host_str()
        && a.port_or_known_default() == b.port_or_known_default()
}

/// Returns `true` if `candidate` has the exact same origin (`scheme`, `host`, `port_or_known_default`)
/// as `root_url` and its path stays within `root_url.path()` (preventing cross-origin leaks and
/// directory traversal outside the configured WebDAV folder).
pub fn is_within_webdav_root(root_url: &Url, candidate: &Url) -> bool {
    if !is_same_origin(root_url, candidate) {
        return false;
    }
    let trimmed_root = root_url.path().trim_end_matches('/');
    let cand_path = candidate.path();
    if trimmed_root.is_empty() {
        return cand_path.starts_with('/');
    }
    cand_path == trimmed_root
        || (cand_path.starts_with(trimmed_root)
            && cand_path.as_bytes().get(trimmed_root.len()) == Some(&b'/'))
}

/// Resolves a WebDAV `<d:href>` relative to `dir_url` and rejects any result that escapes
/// `root_url`'s origin or path prefix.
pub fn resolve_webdav_href(root_url: &Url, dir_url: &Url, href: &str) -> Option<Url> {
    let resolved = dir_url.join(href).ok()?;
    if !is_within_webdav_root(root_url, &resolved) {
        return None;
    }
    Some(resolved)
}

async fn read_text_bounded(
    mut resp: reqwest::Response,
    max_bytes: usize,
) -> Result<String, String> {
    if let Some(len) = resp.content_length() {
        if len > max_bytes as u64 {
            return Err(format!(
                "WebDAV XML response too large ({len} bytes > {max_bytes} byte limit)"
            ));
        }
    }

    let initial_cap = resp
        .content_length()
        .map(|l| (l as usize).min(max_bytes))
        .unwrap_or(0);
    let mut buf = Vec::with_capacity(initial_cap);
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Failed to read WebDAV XML response chunk: {e}"))?
    {
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            return Err(format!(
                "WebDAV XML response exceeded {max_bytes} byte limit"
            ));
        }
        buf.extend_from_slice(&chunk);
    }

    Ok(String::from_utf8_lossy(&buf).into_owned())
}

fn build_no_redirect_client() -> CoreResult<reqwest::Client> {
    reqwest::Client::builder()
        .redirect(Policy::none())
        .build()
        .map_err(CoreError::Network)
}

pub(crate) async fn validate_webdav_redirect_target(
    root_url: &Url,
    next_url: &Url,
) -> Result<(), String> {
    if !matches!(next_url.scheme(), "http" | "https") {
        return Err(format!(
            "Blocked WebDAV redirect to unsupported scheme '{}'",
            next_url.scheme()
        ));
    }

    if !is_same_origin(root_url, next_url) {
        if let Some(host) = next_url.host_str() {
            let normalized = host.trim_end_matches('.').to_ascii_lowercase();
            if normalized.ends_with(".local") {
                return Err(format!(
                    "Blocked cross-origin WebDAV redirect to local mDNS host '{host}'"
                ));
            }
        }
        crate::addons::validate_public_http_url_and_dns(next_url)
            .await
            .map_err(|e| format!("Blocked cross-origin WebDAV redirect: {e}"))?;
    }

    Ok(())
}

async fn send_propfind_safe(
    client: &reqwest::Client,
    propfind_method: &Method,
    root_url: &Url,
    initial_url: Url,
    auth_header: Option<&str>,
) -> Result<reqwest::Response, String> {
    let mut current_url = initial_url;
    let mut current_auth = auth_header
        .filter(|_| is_same_origin(root_url, &current_url))
        .map(str::to_string);

    for _hop in 0..=MAX_WEBDAV_REDIRECTS {
        let mut req = client
            .request(propfind_method.clone(), current_url.clone())
            .timeout(Duration::from_secs(15))
            .header("Depth", "1")
            .header(CONTENT_TYPE, "application/xml; charset=utf-8")
            .header(USER_AGENT, "BitChord/0.1")
            .body(PROPFIND_BODY);
        if is_same_origin(root_url, &current_url) {
            if let Some(auth) = current_auth.as_deref() {
                req = req.header(AUTHORIZATION, auth);
            }
        }

        let resp = req
            .send()
            .await
            .map_err(|e| format!("WebDAV PROPFIND failed for {current_url}: {e}"))?;

        if resp.status().is_redirection() {
            if let Some(loc) = resp.headers().get(LOCATION).and_then(|v| v.to_str().ok()) {
                let next_url = current_url
                    .join(loc)
                    .map_err(|e| format!("Invalid WebDAV redirect URL '{loc}': {e}"))?;
                validate_webdav_redirect_target(root_url, &next_url).await?;
                if !is_same_origin(root_url, &next_url) {
                    current_auth = None;
                }
                current_url = next_url;
                continue;
            }
        }

        return Ok(resp);
    }

    Err(format!(
        "WebDAV PROPFIND exceeded {MAX_WEBDAV_REDIRECTS} redirects for {current_url}"
    ))
}

const PROPFIND_BODY: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<d:propfind xmlns:d="DAV:">
  <d:prop>
    <d:resourcetype/>
    <d:getcontentlength/>
    <d:getlastmodified/>
    <d:displayname/>
  </d:prop>
</d:propfind>"#;

#[derive(Debug, Clone)]
pub struct WebDavEntry {
    pub href: String,
    pub is_collection: bool,
    pub content_length: Option<u64>,
    pub display_name: Option<String>,
}

/// Builds an HTTP Basic Authorization header value when a username is provided.
pub fn build_basic_auth_header(username: Option<&str>, password: Option<&str>) -> Option<String> {
    let user = username.map(str::trim).filter(|s| !s.is_empty())?;
    let pass = password.unwrap_or("");
    let encoded = base64_encode(format!("{user}:{pass}").as_bytes());
    Some(format!("Basic {encoded}"))
}

/// Percent-decodes a UTF-8 URL path segment for clean fallback display names.
pub fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn unescape_xml(raw: &str) -> String {
    raw.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

/// Extracts all inner blocks matching `<[prefix:]tag ...>...</[prefix:]tag>` case-insensitively.
fn extract_xml_blocks(xml: &str, local_tag: &str) -> Vec<String> {
    let lower = xml.to_ascii_lowercase();
    let tag_lower = local_tag.to_ascii_lowercase();
    let mut results = Vec::new();
    let mut cursor = 0usize;

    while let Some(rel_lt) = lower[cursor..].find('<') {
        let open_start = cursor + rel_lt;
        let Some(rel_gt) = lower[open_start..].find('>') else {
            break;
        };
        let open_end = open_start + rel_gt;
        let tag_header = lower[open_start + 1..open_end].trim();

        if tag_header.starts_with('/') || tag_header.starts_with('?') || tag_header.starts_with('!') {
            cursor = open_end + 1;
            continue;
        }

        let self_closing = tag_header.ends_with('/');
        let name_token = tag_header
            .trim_end_matches('/')
            .split_whitespace()
            .next()
            .unwrap_or("");
        let stripped = name_token.rsplit(':').next().unwrap_or(name_token);

        if stripped == tag_lower {
            if self_closing {
                results.push(String::new());
                cursor = open_end + 1;
                continue;
            }
            // Find matching closing tag `</...local_tag>`
            let content_start = open_end + 1;
            let mut search_pos = content_start;
            let mut found_end = None;
            while let Some(rel_close) = lower[search_pos..].find("</") {
                let close_start = search_pos + rel_close;
                let Some(rel_close_gt) = lower[close_start..].find('>') else {
                    break;
                };
                let close_end = close_start + rel_close_gt;
                let close_name = lower[close_start + 2..close_end].trim();
                let close_local = close_name.rsplit(':').next().unwrap_or(close_name);
                if close_local == tag_lower {
                    found_end = Some((close_start, close_end + 1));
                    break;
                }
                search_pos = close_end + 1;
            }

            if let Some((close_start, next_cursor)) = found_end {
                results.push(xml[content_start..close_start].to_string());
                cursor = next_cursor;
                continue;
            }
        }

        cursor = open_end + 1;
    }

    results
}

fn has_xml_tag(xml: &str, local_tag: &str) -> bool {
    !extract_xml_blocks(xml, local_tag).is_empty()
}

/// Parses a WebDAV `207 Multi-Status` XML response body into a list of `WebDavEntry` items.
pub fn parse_propfind_xml(xml: &str) -> Vec<WebDavEntry> {
    let mut entries = Vec::new();
    for block in extract_xml_blocks(xml, "response") {
        let Some(href_raw) = extract_xml_blocks(&block, "href").into_iter().next() else {
            continue;
        };
        let href = unescape_xml(href_raw.trim());
        if href.is_empty() {
            continue;
        }
        let resource_type_block = extract_xml_blocks(&block, "resourcetype")
            .into_iter()
            .next()
            .unwrap_or_default();
        let is_collection = has_xml_tag(&resource_type_block, "collection");

        let content_length = extract_xml_blocks(&block, "getcontentlength")
            .into_iter()
            .next()
            .and_then(|s| s.trim().parse::<u64>().ok());

        let display_name = extract_xml_blocks(&block, "displayname")
            .into_iter()
            .next()
            .map(|s| unescape_xml(s.trim()))
            .filter(|s| !s.is_empty());

        entries.push(WebDavEntry {
            href,
            is_collection,
            content_length,
            display_name,
        });
    }
    entries
}

fn normalize_dir_url(url: &Url) -> String {
    let mut s = url.to_string();
    if !s.ends_with('/') {
        s.push('/');
    }
    s
}

/// Recursively scans a WebDAV server directory via `PROPFIND (Depth: 1)` and probes
/// discovered audio files for tag metadata and format telemetry.
pub async fn scan_webdav_folder(
    _http: &reqwest::Client,
    folder: &LocalFolder,
) -> CoreResult<(Vec<LocalTrack>, Vec<String>)> {
    let root_url = Url::parse(&folder.path).map_err(|e| {
        CoreError::InvalidInput(format!("Invalid WebDAV URL '{}': {e}", folder.path))
    })?;
    let safe_http = build_no_redirect_client()?;
    let auth_header =
        build_basic_auth_header(folder.username.as_deref(), folder.password.as_deref());
    let propfind_method = Method::from_bytes(b"PROPFIND")
        .map_err(|e| CoreError::InvalidInput(format!("Failed to build PROPFIND method: {e}")))?;

    let mut queue: VecDeque<(Url, usize)> = VecDeque::new();
    let mut visited_dirs: HashSet<String> = HashSet::new();
    let mut visited_files: HashSet<String> = HashSet::new();
    let mut tracks: Vec<LocalTrack> = Vec::new();
    let mut errors: Vec<String> = Vec::new();

    let root_norm = normalize_dir_url(&root_url);
    visited_dirs.insert(root_norm);
    queue.push_back((root_url.clone(), 0));

    let now = Utc::now().timestamp();

    while let Some((dir_url, depth)) = queue.pop_front() {
        if tracks.len() >= MAX_WEBDAV_FILES {
            break;
        }

        let dir_auth = auth_header
            .as_deref()
            .filter(|_| is_same_origin(&root_url, &dir_url));

        let resp = match send_propfind_safe(
            &safe_http,
            &propfind_method,
            &root_url,
            dir_url.clone(),
            dir_auth,
        )
        .await
        {
            Ok(r) => r,
            Err(e) => {
                errors.push(e);
                continue;
            }
        };

        let status = resp.status();
        if !status.is_success() && status.as_u16() != 207 {
            errors.push(format!("WebDAV PROPFIND returned HTTP {status} for {dir_url}"));
            continue;
        }

        let body = match read_text_bounded(resp, MAX_WEBDAV_XML_BYTES).await {
            Ok(t) => t,
            Err(e) => {
                errors.push(format!("Failed to read WebDAV response for {dir_url}: {e}"));
                continue;
            }
        };

        let dir_norm = normalize_dir_url(&dir_url);
        for entry in parse_propfind_xml(&body) {
            let Some(resolved) = resolve_webdav_href(&root_url, &dir_url, &entry.href) else {
                continue;
            };

            if entry.is_collection || entry.href.ends_with('/') {
                let child_norm = normalize_dir_url(&resolved);
                if child_norm == dir_norm || depth >= MAX_WEBDAV_DEPTH {
                    continue;
                }
                if visited_dirs.insert(child_norm) {
                    queue.push_back((resolved, depth + 1));
                }
                continue;
            }

            let file_url_str = resolved.to_string();
            let filename = resolved
                .path_segments()
                .and_then(|mut segs| segs.next_back())
                .map(percent_decode)
                .filter(|s| !s.is_empty())
                .or_else(|| entry.display_name.clone())
                .unwrap_or_else(|| "Untitled Track".to_string());

            let ext = std::path::Path::new(&filename)
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase());

            let Some(ext_str) = ext.as_deref() else {
                continue;
            };
            if !is_supported_audio_extension(ext_str) {
                continue;
            }
            if !visited_files.insert(file_url_str.clone()) {
                continue;
            }

            // Probe initial bytes with HTTP Range request to extract tags & format without downloading whole file.
            let file_auth = auth_header
                .as_deref()
                .filter(|_| is_same_origin(&root_url, &resolved));
            let probed_bytes = fetch_webdav_probe_bytes(
                &safe_http,
                &root_url,
                &file_url_str,
                file_auth,
            )
            .await
            .unwrap_or_default();

            let meta = extract_metadata_from_bytes(
                &probed_bytes,
                Some(ext_str),
                &filename,
                entry.content_length,
            );

            tracks.push(LocalTrack {
                id: derive_local_track_id(&file_url_str),
                folder_id: folder.id.clone(),
                source_kind: LocalSourceKind::WebDav,
                file_path: file_url_str,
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
                file_size: entry.content_length,
                modified_at: None,
                artwork_data_url: meta.artwork_data_url,
                indexed_at: now,
            });

            if tracks.len() >= MAX_WEBDAV_FILES {
                break;
            }
        }
    }

    Ok((tracks, errors))
}

async fn fetch_webdav_probe_bytes(
    http: &reqwest::Client,
    root_url: &Url,
    url: &str,
    auth_header: Option<&str>,
) -> Option<Vec<u8>> {
    let mut current_url = Url::parse(url).ok()?;
    if !matches!(current_url.scheme(), "http" | "https") {
        return None;
    }
    let mut current_auth = auth_header
        .filter(|_| is_same_origin(root_url, &current_url))
        .map(str::to_string);

    let mut resp = 'redirects: {
        for _hop in 0..=MAX_WEBDAV_REDIRECTS {
            let mut req = http
                .get(current_url.clone())
                .timeout(Duration::from_secs(10))
                .header(USER_AGENT, "BitChord/0.1")
                .header(RANGE, format!("bytes=0-{}", WEBDAV_PROBE_BYTES - 1));
            if is_same_origin(root_url, &current_url) {
                if let Some(auth) = current_auth.as_deref() {
                    req = req.header(AUTHORIZATION, auth);
                }
            }
            let resp = req.send().await.ok()?;
            if resp.status().is_redirection() {
                if let Some(loc) = resp.headers().get(LOCATION).and_then(|v| v.to_str().ok()) {
                    let next_url = current_url.join(loc).ok()?;
                    if validate_webdav_redirect_target(root_url, &next_url)
                        .await
                        .is_err()
                    {
                        return None;
                    }
                    if !is_same_origin(root_url, &next_url) {
                        current_auth = None;
                    }
                    current_url = next_url;
                    continue;
                }
            }
            break 'redirects resp;
        }
        return None;
    };

    if !resp.status().is_success() {
        return None;
    }
    let max_bytes = WEBDAV_PROBE_BYTES as usize;
    let mut buf = Vec::with_capacity(max_bytes.min(32_768));
    while let Some(chunk) = resp.chunk().await.ok()? {
        let remaining = max_bytes.saturating_sub(buf.len());
        if remaining == 0 {
            break;
        }
        let take = chunk.len().min(remaining);
        buf.extend_from_slice(&chunk[..take]);
        if buf.len() >= max_bytes {
            break;
        }
    }
    Some(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_webdav_href_origin_and_path_prefix_lock() {
        let root = Url::parse("https://nas.example.com/dav/Music").unwrap();
        let dir = Url::parse("https://nas.example.com/dav/Music/Album/").unwrap();

        // Valid same-origin paths within the configured WebDAV root prefix
        assert!(resolve_webdav_href(&root, &dir, "/dav/Music/01.flac").is_some());
        assert!(resolve_webdav_href(&root, &dir, "/dav/Music/Album/02.flac").is_some());
        assert!(resolve_webdav_href(&root, &dir, "03.flac").is_some());
        assert!(resolve_webdav_href(&root, &dir, "/dav/Music/").is_some());
        assert!(resolve_webdav_href(&root, &dir, "/dav/Music").is_some());

        // Cross-origin, scheme mismatch, or port mismatch must be rejected
        assert!(
            resolve_webdav_href(&root, &dir, "https://evil.example.com/dav/Music/01.flac").is_none()
        );
        assert!(
            resolve_webdav_href(&root, &dir, "http://nas.example.com/dav/Music/01.flac").is_none()
        );
        assert!(
            resolve_webdav_href(&root, &dir, "https://nas.example.com:8443/dav/Music/01.flac")
                .is_none()
        );

        // Path traversal or sibling prefix escapes outside root_url.path() must be rejected
        assert!(resolve_webdav_href(&root, &dir, "/dav/Music/../Secrets/key.flac").is_none());
        assert!(resolve_webdav_href(&root, &dir, "../../Secrets/key.flac").is_none());
        assert!(resolve_webdav_href(&root, &dir, "/dav/Music2/01.flac").is_none());
        assert!(resolve_webdav_href(&root, &dir, "/dav/Other/01.flac").is_none());
        assert!(resolve_webdav_href(&root, &dir, "/").is_none());
    }

    #[tokio::test]
    async fn test_webdav_redirect_target_blocks_cross_origin_ssrf_and_bad_schemes() {
        let lan_root = Url::parse("http://192.168.1.50:8080/dav/Music").unwrap();

        // Same-origin redirect on LAN root is allowed
        let same_origin = Url::parse("http://192.168.1.50:8080/dav/Music/sub/").unwrap();
        assert!(validate_webdav_redirect_target(&lan_root, &same_origin)
            .await
            .is_ok());

        // Unsupported schemes and cross-origin private/loopback/metadata targets must be blocked
        for blocked in [
            "file:///etc/passwd",
            "ftp://example.com/file.flac",
            "http://127.0.0.1/admin",
            "http://localhost:8080/secret",
            "http://169.254.169.254/latest/meta-data/",
            "http://10.0.0.1/internal",
            "http://192.168.1.1/router",
            "http://[::1]/secret",
            "http://[fe80::1]/meta",
            "http://[fc00::1]/ula",
            "http://other-nas.local/dav",
        ] {
            let next = Url::parse(blocked).unwrap();
            assert!(
                validate_webdav_redirect_target(&lan_root, &next)
                    .await
                    .is_err(),
                "expected WebDAV redirect target to be blocked: {blocked}"
            );
        }

        // Cross-origin redirect to a public IP is permitted (without auth header)
        let public_cdn = Url::parse("https://1.1.1.1/cdn/01.flac").unwrap();
        assert!(validate_webdav_redirect_target(&lan_root, &public_cdn)
            .await
            .is_ok());
    }

    #[tokio::test]
    async fn test_webdav_propfind_and_probe_block_redirect_to_metadata_and_file() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        async fn spawn_redirect_server(location: &'static str) -> (u16, tokio::task::JoinHandle<()>) {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let handle = tokio::spawn(async move {
                for _ in 0..2 {
                    if let Ok((mut sock, _)) = listener.accept().await {
                        let mut buf = [0u8; 2048];
                        let _ = sock.read(&mut buf).await;
                        let resp = format!(
                            "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        );
                        let _ = sock.write_all(resp.as_bytes()).await;
                        let _ = sock.shutdown().await;
                    }
                }
            });
            (port, handle)
        }

        let client = reqwest::Client::builder()
            .redirect(Policy::none())
            .no_proxy()
            .build()
            .unwrap();
        let propfind = Method::from_bytes(b"PROPFIND").unwrap();

        for target in [
            "http://169.254.169.254/latest/meta-data/",
            "file:///etc/passwd",
        ] {
            let (port, handle) = spawn_redirect_server(target).await;
            let root = Url::parse(&format!("http://127.0.0.1:{port}/dav")).unwrap();

            let propfind_res =
                send_propfind_safe(&client, &propfind, &root, root.clone(), None).await;
            assert!(
                propfind_res.is_err(),
                "expected PROPFIND redirect to {target} to be blocked"
            );

            let probe_res = fetch_webdav_probe_bytes(
                &client,
                &root,
                &format!("http://127.0.0.1:{port}/dav/track.flac"),
                None,
            )
            .await;
            assert!(
                probe_res.is_none(),
                "expected probe redirect to {target} to be blocked"
            );

            let _ = handle.await;
        }
    }
}
