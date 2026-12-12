//! Apple Music public metadata: editorial artist art, logos, accent colors and animated
//! (motion) album artwork. Pure Rust, no login required. Results are cached in SQLite
//! (`apple_music_cache`, 24h TTL).

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{CoreError, CoreResult};
use crate::storage::{Database, APPLE_MUSIC_CACHE_TTL_SECS};

const ITUNES_SEARCH_URL: &str = "https://itunes.apple.com/search";
const APPLE_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36";
const SERVER_DATA_MARKER: &str = "id=\"serialized-server-data\"";
/// Hard cap on downloaded Apple Music page size to keep memory low.
const MAX_PAGE_BYTES: usize = 6 * 1024 * 1024;

/// Editorial artist imagery from Apple Music.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppleArtistArt {
    pub artist_name: String,
    pub apple_url: Option<String>,
    /// High-resolution editorial photo (JPEG/WebP).
    pub photo_url: Option<String>,
    /// Transparent artist logo (PNG), when available.
    pub logo_url: Option<String>,
    /// Accent color as `#rrggbb`.
    pub accent_color: Option<String>,
}

/// Animated (motion) album artwork from Apple Music.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppleAlbumArtwork {
    pub album_title: String,
    pub artist_name: String,
    pub apple_url: Option<String>,
    /// Motion cover URL (MP4 when available, otherwise an HLS `.m3u8`).
    pub animated_video_url: Option<String>,
    /// First-frame / static cover for the poster attribute.
    pub poster_url: Option<String>,
    pub accent_color: Option<String>,
}

/// Replaces Apple artwork URL template tokens (`{w}`, `{h}`, `{c}`, `{f}`).
pub fn render_artwork_template(template: &str, width: u32, height: u32, format: &str) -> String {
    template
        .replace("{w}", &width.to_string())
        .replace("{h}", &height.to_string())
        .replace("{c}", "bb")
        .replace("{f}", format)
}

fn normalize_hex_color(v: &str) -> Option<String> {
    let s = v.trim().trim_start_matches('#');
    if s.len() == 6 && s.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(format!("#{}", s.to_ascii_lowercase()))
    } else {
        None
    }
}

fn artwork_url(obj: &Value, max_w: u32) -> Option<String> {
    let template = obj.get("url").and_then(Value::as_str)?;
    let w = obj.get("width").and_then(Value::as_u64).unwrap_or(max_w as u64) as u32;
    let h = obj.get("height").and_then(Value::as_u64).unwrap_or(max_w as u64) as u32;
    let (w, h) = if w > max_w && w > 0 {
        (max_w, ((h as u64 * max_w as u64) / w as u64).max(1) as u32)
    } else {
        (w.max(1), h.max(1))
    };
    Some(render_artwork_template(template, w, h, "jpg"))
}

/// Finds the first object stored under `key` anywhere in the JSON tree (depth-first).
fn find_key<'a>(root: &'a Value, key: &str) -> Option<&'a Value> {
    match root {
        Value::Object(map) => {
            if let Some(v) = map.get(key) {
                if v.is_object() {
                    return Some(v);
                }
            }
            map.values().find_map(|v| find_key(v, key))
        }
        Value::Array(arr) => arr.iter().find_map(|v| find_key(v, key)),
        _ => None,
    }
}

/// Extracts the JSON inside `<script id="serialized-server-data">…</script>`.
pub fn extract_server_data(html: &str) -> Option<Value> {
    let marker = html.find(SERVER_DATA_MARKER)?;
    let rest = &html[marker..];
    let start = rest.find('>')? + 1;
    let end = rest[start..].find("</script>")?;
    serde_json::from_str(rest[start..start + end].trim()).ok()
}

/// Parses an Apple Music artist page's server data.
pub fn parse_artist_page(data: &Value) -> AppleArtistArt {
    let mut out = AppleArtistArt::default();
    if let Some(editorial) = find_key(data, "editorialArtwork") {
        for key in [
            "centeredFullscreenBackground",
            "bannerUber",
            "storeFlowcase",
            "subscriptionHero",
            "staticDetailTall",
            "staticDetailSquare",
        ] {
            if let Some(art) = editorial.get(key) {
                if let Some(url) = artwork_url(art, 1800) {
                    out.photo_url = Some(url);
                    out.accent_color = art
                        .get("bgColor")
                        .and_then(Value::as_str)
                        .and_then(normalize_hex_color);
                    break;
                }
            }
        }
        for key in ["artistLogo", "brandLogo", "logo"] {
            if let Some(art) = editorial.get(key) {
                if let Some(url) = artwork_url(art, 1000) {
                    out.logo_url = Some(url.replace(".jpg", ".png"));
                    break;
                }
            }
        }
    }
    if out.photo_url.is_none() {
        if let Some(art) = find_key(data, "artwork") {
            out.photo_url = artwork_url(art, 1200);
            out.accent_color = art
                .get("bgColor")
                .and_then(Value::as_str)
                .and_then(normalize_hex_color);
        }
    }
    out
}

/// Parses an Apple Music album page's server data for motion artwork.
pub fn parse_album_page(data: &Value) -> AppleAlbumArtwork {
    let mut out = AppleAlbumArtwork::default();
    if let Some(video) = find_key(data, "editorialVideo") {
        for key in [
            "motionDetailSquare",
            "motionSquareVideo1x1",
            "motionDetailTall",
            "motionTallVideo3x4",
        ] {
            if let Some(entry) = video.get(key) {
                if let Some(url) = entry
                    .get("video")
                    .and_then(Value::as_str)
                    .filter(|u| u.starts_with("https://"))
                {
                    out.animated_video_url = Some(url.to_string());
                    if let Some(frame) = entry.get("previewFrame") {
                        out.poster_url = artwork_url(frame, 1000);
                        out.accent_color = frame
                            .get("bgColor")
                            .and_then(Value::as_str)
                            .and_then(normalize_hex_color);
                    }
                    break;
                }
            }
        }
    }
    if out.poster_url.is_none() {
        if let Some(art) = find_key(data, "artwork") {
            out.poster_url = artwork_url(art, 1000);
            if out.accent_color.is_none() {
                out.accent_color = art
                    .get("bgColor")
                    .and_then(Value::as_str)
                    .and_then(normalize_hex_color);
            }
        }
    }
    out
}

fn cache_key_part(s: &str) -> String {
    s.trim().to_lowercase()
}

/// Returns `true` only for `https` URLs without userinfo whose host is `apple.com` or `*.apple.com`.
pub fn is_allowed_apple_url(raw: &str) -> bool {
    let Ok(url) = url::Url::parse(raw.trim()) else {
        return false;
    };
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    let Some(url::Host::Domain(host)) = url.host() else {
        return false;
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    host == "apple.com" || host.ends_with(".apple.com")
}

/// Reads a response body chunk-by-chunk, returning `Ok(None)` as soon as `max_bytes` is exceeded
/// (checking `Content-Length` first) so oversized bodies are never fully buffered.
async fn read_body_bounded(mut resp: reqwest::Response, max_bytes: usize) -> CoreResult<Option<Vec<u8>>> {
    if resp.content_length().is_some_and(|l| l > max_bytes as u64) {
        return Ok(None);
    }
    let cap = resp
        .content_length()
        .map_or(0, |l| (l as usize).min(max_bytes));
    let mut buf = Vec::with_capacity(cap);
    while let Some(chunk) = resp.chunk().await? {
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            return Ok(None);
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(Some(buf))
}

/// Lightweight Apple Music public-metadata client.
#[derive(Clone)]
pub struct AppleMusicClient {
    http: reqwest::Client,
}

impl AppleMusicClient {
    pub fn new() -> CoreResult<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                if attempt.previous().len() >= 5 || !is_allowed_apple_url(attempt.url().as_str()) {
                    attempt.stop()
                } else {
                    attempt.follow()
                }
            }))
            .user_agent(APPLE_USER_AGENT)
            .build()?;
        Ok(Self { http })
    }

    async fn itunes_search(&self, term: &str, entity: &str) -> CoreResult<Vec<Value>> {
        let resp = self
            .http
            .get(ITUNES_SEARCH_URL)
            .query(&[
                ("term", term),
                ("entity", entity),
                ("media", "music"),
                ("limit", "5"),
            ])
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(CoreError::InvalidInput(format!(
                "iTunes search returned HTTP {}",
                resp.status()
            )));
        }
        let v: Value = resp.json().await?;
        Ok(v.get("results")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default())
    }

    async fn fetch_server_data(&self, url: &str) -> CoreResult<Option<Value>> {
        if !is_allowed_apple_url(url) {
            tracing::debug!(url, "refusing Apple Music fetch for non-apple.com URL");
            return Ok(None);
        }
        let resp = self.http.get(url).send().await?;
        if !resp.status().is_success() {
            return Ok(None);
        }
        let Some(bytes) = read_body_bounded(resp, MAX_PAGE_BYTES).await? else {
            return Ok(None);
        };
        let html = String::from_utf8_lossy(&bytes);
        Ok(extract_server_data(&html))
    }

    /// Looks up editorial artist art (uncached).
    pub async fn fetch_artist_art(&self, artist: &str) -> CoreResult<AppleArtistArt> {
        let mut out = AppleArtistArt {
            artist_name: artist.trim().to_string(),
            ..Default::default()
        };
        let results = self.itunes_search(artist, "musicArtist").await?;
        let wanted = cache_key_part(artist);
        let hit = results
            .iter()
            .find(|r| {
                r.get("artistName")
                    .and_then(Value::as_str)
                    .is_some_and(|n| cache_key_part(n) == wanted)
            })
            .or_else(|| results.first());
        let Some(url) = hit
            .and_then(|r| r.get("artistLinkUrl"))
            .and_then(Value::as_str)
        else {
            return Ok(out);
        };
        out.apple_url = Some(url.to_string());
        if let Some(data) = self.fetch_server_data(url).await? {
            let parsed = parse_artist_page(&data);
            out.photo_url = parsed.photo_url;
            out.logo_url = parsed.logo_url;
            out.accent_color = parsed.accent_color;
        }
        Ok(out)
    }

    /// Looks up animated album artwork (uncached).
    pub async fn fetch_album_artwork(
        &self,
        album: &str,
        artist: &str,
    ) -> CoreResult<AppleAlbumArtwork> {
        let mut out = AppleAlbumArtwork {
            album_title: album.trim().to_string(),
            artist_name: artist.trim().to_string(),
            ..Default::default()
        };
        let term = format!("{} {}", album.trim(), artist.trim());
        let results = self.itunes_search(term.trim(), "album").await?;
        let wanted = cache_key_part(album);
        let hit = results
            .iter()
            .find(|r| {
                r.get("collectionName")
                    .and_then(Value::as_str)
                    .is_some_and(|n| cache_key_part(n).contains(&wanted) || wanted.contains(&cache_key_part(n)))
            })
            .or_else(|| results.first());
        let Some(url) = hit
            .and_then(|r| r.get("collectionViewUrl"))
            .and_then(Value::as_str)
        else {
            return Ok(out);
        };
        out.apple_url = Some(url.to_string());
        if let Some(data) = self.fetch_server_data(url).await? {
            let parsed = parse_album_page(&data);
            out.animated_video_url = parsed.animated_video_url;
            out.poster_url = parsed.poster_url;
            out.accent_color = parsed.accent_color;
        }
        Ok(out)
    }

    /// Cached artist art lookup (24h TTL, negative results cached too).
    pub async fn get_artist_art(&self, db: &Database, artist: &str) -> CoreResult<AppleArtistArt> {
        let name = artist.trim();
        if name.is_empty() {
            return Err(CoreError::InvalidInput("artist name cannot be empty".into()));
        }
        let key = format!("artist:{}", cache_key_part(name));
        if let Some(raw) = db.get_apple_music_cache(&key)? {
            if let Ok(hit) = serde_json::from_str::<AppleArtistArt>(&raw) {
                return Ok(hit);
            }
        }
        let fresh = self.fetch_artist_art(name).await?;
        if let Ok(json) = serde_json::to_string(&fresh) {
            db.put_apple_music_cache(&key, &json, APPLE_MUSIC_CACHE_TTL_SECS)?;
        }
        Ok(fresh)
    }

    /// Cached animated album artwork lookup (24h TTL).
    pub async fn get_album_artwork(
        &self,
        db: &Database,
        album: &str,
        artist: &str,
    ) -> CoreResult<AppleAlbumArtwork> {
        if album.trim().is_empty() {
            return Err(CoreError::InvalidInput("album title cannot be empty".into()));
        }
        let key = format!("album:{}|{}", cache_key_part(album), cache_key_part(artist));
        if let Some(raw) = db.get_apple_music_cache(&key)? {
            if let Ok(hit) = serde_json::from_str::<AppleAlbumArtwork>(&raw) {
                return Ok(hit);
            }
        }
        let fresh = self.fetch_album_artwork(album, artist).await?;
        if let Ok(json) = serde_json::to_string(&fresh) {
            db.put_apple_music_cache(&key, &json, APPLE_MUSIC_CACHE_TTL_SECS)?;
        }
        Ok(fresh)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn test_apple_url_host_validation() {
        for ok in [
            "https://music.apple.com/us/artist/x/1",
            "https://itunes.apple.com/lookup",
            "https://apple.com/a",
        ] {
            assert!(is_allowed_apple_url(ok), "{ok}");
        }
        for bad in [
            "http://music.apple.com/a",
            "https://apple.com.evil.com/a",
            "https://evilapple.com/a",
            "https://music.apple.com@evil.com/a",
            "https://u:p@music.apple.com/a",
            "https://127.0.0.1/a",
            "https://169.254.169.254/",
            "ftp://music.apple.com/a",
        ] {
            assert!(!is_allowed_apple_url(bad), "{bad}");
        }
    }

    async fn serve_once(body: Vec<u8>, chunked: bool) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            if let Ok((mut s, _)) = listener.accept().await {
                let mut buf = [0u8; 2048];
                let _ = s.read(&mut buf).await;
                if chunked {
                    let _ = s
                        .write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n")
                        .await;
                    for part in body.chunks(1024) {
                        let head = format!("{:x}\r\n", part.len());
                        if s.write_all(head.as_bytes()).await.is_err()
                            || s.write_all(part).await.is_err()
                            || s.write_all(b"\r\n").await.is_err()
                        {
                            return;
                        }
                    }
                    let _ = s.write_all(b"0\r\n\r\n").await;
                } else {
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = s.write_all(head.as_bytes()).await;
                    let _ = s.write_all(&body).await;
                }
            }
        });
        format!("http://{addr}/")
    }

    #[tokio::test]
    async fn test_read_body_bounded_limits() {
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        // Within limit.
        let url = serve_once(vec![7u8; 500], false).await;
        let resp = client.get(&url).send().await.unwrap();
        assert_eq!(read_body_bounded(resp, 1000).await.unwrap().unwrap().len(), 500);
        // Content-Length above limit.
        let url = serve_once(vec![7u8; 5000], false).await;
        let resp = client.get(&url).send().await.unwrap();
        assert!(read_body_bounded(resp, 1000).await.unwrap().is_none());
        // Chunked (no Content-Length) body exceeding limit.
        let url = serve_once(vec![7u8; 5000], true).await;
        let resp = client.get(&url).send().await.unwrap();
        assert!(read_body_bounded(resp, 1000).await.unwrap().is_none());
    }

    #[test]
    fn test_extract_and_parse_artist_page() {
        let html = r#"<html><script type="application/json" id="serialized-server-data">{"data":[{"x":{"editorialArtwork":{"centeredFullscreenBackground":{"url":"https://is1.mzstatic.com/a/{w}x{h}{c}.{f}","width":3000,"height":2000,"bgColor":"AABBCC"},"artistLogo":{"url":"https://is1.mzstatic.com/l/{w}x{h}{c}.{f}","width":800,"height":300}}}}]}</script></html>"#;
        let data = extract_server_data(html).expect("server data");
        let art = parse_artist_page(&data);
        assert_eq!(art.photo_url.as_deref(), Some("https://is1.mzstatic.com/a/1800x1200bb.jpg"));
        assert_eq!(art.accent_color.as_deref(), Some("#aabbcc"));
        assert!(art.logo_url.unwrap().ends_with(".png"));
    }

    #[test]
    fn test_parse_album_motion() {
        let data = json!({"a": {"editorialVideo": {"motionDetailSquare": {
            "video": "https://mvod.itunes.apple.com/x/master.m3u8",
            "previewFrame": {"url": "https://is1.mzstatic.com/p/{w}x{h}{c}.{f}", "width": 1000, "height": 1000, "bgColor": "112233"}
        }}}});
        let art = parse_album_page(&data);
        assert!(art.animated_video_url.unwrap().ends_with(".m3u8"));
        assert_eq!(art.accent_color.as_deref(), Some("#112233"));
        assert!(art.poster_url.is_some());
    }

    #[test]
    fn test_apple_cache_roundtrip() {
        let db = Database::open_in_memory().unwrap();
        assert!(db.get_apple_music_cache("k").unwrap().is_none());
        db.put_apple_music_cache("k", "{}", 3600).unwrap();
        assert_eq!(db.get_apple_music_cache("k").unwrap().as_deref(), Some("{}"));
    }
}