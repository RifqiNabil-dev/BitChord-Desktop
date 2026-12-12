use std::sync::{Arc, RwLock};
use std::time::Duration;

use chrono::Utc;
use reqwest::header::{ACCEPT, CONTENT_TYPE, COOKIE, ORIGIN, REFERER, USER_AGENT};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use tokio::sync::Mutex as AsyncMutex;

use crate::error::{CoreError, CoreResult};
use crate::innertube::WEB_USER_AGENT;

pub const SPOTIFY_OPEN_ORIGIN: &str = "https://open.spotify.com";
pub const SPOTIFY_API_TOKEN_URL: &str = "https://open.spotify.com/api/token";
pub const SPOTIFY_LEGACY_TOKEN_URL: &str = "https://open.spotify.com/get_access_token";
pub const SPOTIFY_SERVER_TIME_URL: &str = "https://open.spotify.com/api/server-time";
pub const SPOTIFY_CLIENT_TOKEN_URL: &str = "https://clienttoken.spotify.com/v1/clienttoken";

const TOKEN_REFRESH_MARGIN_MS: i64 = 60_000;
const DEFAULT_TOKEN_LIFETIME_MS: i64 = 3_600_000;
const FALLBACK_CLIENT_VERSION: &str = "1.2.52.442.g0e0e0e0e";

/// Known Spotify Web Player TOTP cipher secret table (`(version, cipher_bytes)`).
const SPOTIFY_TOTP_VER: u32 = 61;
const SPOTIFY_TOTP_CIPHER: &[u8] = &[
    44, 55, 47, 42, 70, 40, 34, 114, 76, 74, 50, 111, 120, 97, 75, 76, 94, 102, 43, 69, 49, 120,
    118, 80, 64, 78,
];

/// Parsed response returned by Spotify's web player token endpoint (`/api/token` or `/get_access_token`).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpotifyTokenResponse {
    pub access_token: String,
    #[serde(default)]
    pub access_token_expiration_timestamp_ms: i64,
    #[serde(default)]
    pub client_id: Option<String>,
    #[serde(default)]
    pub is_anonymous: bool,
}

impl std::fmt::Debug for SpotifyTokenResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpotifyTokenResponse")
            .field("access_token", &"[REDACTED]")
            .field(
                "access_token_expiration_timestamp_ms",
                &self.access_token_expiration_timestamp_ms,
            )
            .field("client_id", &self.client_id)
            .field("is_anonymous", &self.is_anonymous)
            .finish()
    }
}

/// Active bearer + optional client-token pair for authenticated Spotify API calls.
#[derive(Clone, PartialEq, Eq)]
pub struct SpotifyAuthTokens {
    pub access_token: String,
    pub client_token: Option<String>,
    pub client_id: Option<String>,
}

impl std::fmt::Debug for SpotifyAuthTokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let redacted_client_token: Option<&str> = self.client_token.as_ref().map(|_| "[REDACTED]");
        f.debug_struct("SpotifyAuthTokens")
            .field("access_token", &"[REDACTED]")
            .field("client_token", &redacted_client_token)
            .field("client_id", &self.client_id)
            .finish()
    }
}

#[derive(Clone)]
struct CachedAccessToken {
    access_token: String,
    expires_at_ms: i64,
    client_id: Option<String>,
}

impl std::fmt::Debug for CachedAccessToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CachedAccessToken")
            .field("access_token", &"[REDACTED]")
            .field("expires_at_ms", &self.expires_at_ms)
            .field("client_id", &self.client_id)
            .finish()
    }
}

#[derive(Clone)]
struct CachedClientToken {
    token: String,
    expires_at_ms: i64,
}

impl std::fmt::Debug for CachedClientToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CachedClientToken")
            .field("token", &"[REDACTED]")
            .field("expires_at_ms", &self.expires_at_ms)
            .finish()
    }
}

#[derive(Debug, Clone)]
struct WebSessionInfo {
    client_version: String,
    device_id: String,
}

/// Extracts the `sp_dc` cookie value from either a raw token string or a full `Cookie:` header.
pub fn extract_sp_dc(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }

    if trimmed.contains('=') {
        for pair in trimmed.split(';') {
            let Some((k, v)) = pair.trim().split_once('=') else {
                continue;
            };
            if k.trim().eq_ignore_ascii_case("sp_dc") {
                let val = v.trim();
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
        return None;
    }

    Some(trimmed.to_string())
}

/// Parses a Spotify web token JSON payload and rejects anonymous or empty tokens.
pub fn parse_token_response(raw_json: &str) -> CoreResult<SpotifyTokenResponse> {
    let mut parsed: SpotifyTokenResponse = serde_json::from_str(raw_json).map_err(|e| {
        CoreError::Spotify(format!("Failed to parse Spotify token response JSON: {e}"))
    })?;

    parsed.access_token = parsed.access_token.trim().to_string();
    if parsed.is_anonymous {
        return Err(CoreError::Spotify(
            "Spotify returned an anonymous token; sp_dc session cookie may have expired".to_string(),
        ));
    }
    if parsed.access_token.is_empty() {
        return Err(CoreError::Spotify(
            "Spotify token response did not contain an accessToken".to_string(),
        ));
    }

    let now_ms = Utc::now().timestamp_millis();
    if parsed.access_token_expiration_timestamp_ms <= now_ms {
        parsed.access_token_expiration_timestamp_ms = now_ms + DEFAULT_TOKEN_LIFETIME_MS;
    }

    parsed.client_id = parsed
        .client_id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    Ok(parsed)
}

/// Parses `POST https://clienttoken.spotify.com/v1/clienttoken` response returning `(token, ttl_secs)`.
pub fn parse_client_token_response(raw_json: &str) -> CoreResult<(String, i64)> {
    let root: Value = serde_json::from_str(raw_json).map_err(|e| {
        CoreError::Spotify(format!("Failed to parse Spotify client-token JSON: {e}"))
    })?;

    let response_type = root
        .get("response_type")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if response_type != "RESPONSE_GRANTED_TOKEN_RESPONSE" {
        return Err(CoreError::Spotify(format!(
            "Spotify client-token request rejected: {response_type}"
        )));
    }

    let granted = root
        .get("granted_token")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            CoreError::Spotify("Spotify client-token response missing granted_token".to_string())
        })?;

    let token = granted
        .get("token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            CoreError::Spotify(
                "Spotify client-token response missing granted_token.token".to_string(),
            )
        })?
        .to_string();

    let ttl_secs = granted
        .get("expires_after_seconds")
        .and_then(Value::as_i64)
        .filter(|&s| s > 0)
        .unwrap_or(3600);

    Ok((token, ttl_secs))
}

/// Extracts `clientVersion` from the base64-encoded `<script id="appServerConfig">` block
/// embedded in `https://open.spotify.com/`.
pub fn parse_app_server_config_client_version(html: &str) -> Option<String> {
    let marker = r#"id="appServerConfig""#;
    let idx = html.find(marker)?;
    let after_marker = &html[idx..];
    let start_content = after_marker.find('>')? + 1;
    let rest = &after_marker[start_content..];
    let end_content = rest.find("</script>")?;
    let b64 = rest[..end_content].trim();
    if b64.is_empty() {
        return None;
    }
    let decoded = decode_base64_standard(b64)?;
    let json_val: Value = serde_json::from_slice(&decoded).ok()?;
    json_val
        .get("clientVersion")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

/// Extracts an embedded `<script id="session" type="application/json">` token payload from
/// `https://open.spotify.com/` HTML when present.
pub fn parse_embedded_session_token(html: &str) -> Option<SpotifyTokenResponse> {
    let marker = r#"id="session""#;
    let idx = html.find(marker)?;
    let after_marker = &html[idx..];
    let start_content = after_marker.find('>')? + 1;
    let rest = &after_marker[start_content..];
    let end_content = rest.find("</script>")?;
    let raw_json = rest[..end_content].trim();
    if raw_json.is_empty() {
        return None;
    }
    parse_token_response(raw_json).ok()
}

/// Pure-Rust standard Base64 decoder (RFC 4648) with whitespace tolerance.
fn decode_base64_standard(input: &str) -> Option<Vec<u8>> {
    let mut vals = Vec::with_capacity(input.len());
    let mut padding = 0usize;
    for b in input.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'=' {
            padding += 1;
            vals.push(0u8);
            continue;
        }
        if padding > 0 {
            return None;
        }
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        vals.push(v);
    }

    if vals.is_empty() {
        return Some(Vec::new());
    }
    // Pad unpadded base64url strings if needed.
    while vals.len() % 4 != 0 {
        vals.push(0);
        padding += 1;
    }

    let mut out = Vec::with_capacity((vals.len() / 4) * 3);
    for chunk in vals.chunks_exact(4) {
        let n = ((chunk[0] as u32) << 18)
            | ((chunk[1] as u32) << 12)
            | ((chunk[2] as u32) << 6)
            | (chunk[3] as u32);
        out.push(((n >> 16) & 0xFF) as u8);
        out.push(((n >> 8) & 0xFF) as u8);
        out.push((n & 0xFF) as u8);
    }
    if padding > 0 && padding <= 2 && out.len() >= padding {
        out.truncate(out.len() - padding);
    }
    Some(out)
}

/// Pure-Rust HMAC-SHA1 (RFC 2104) built directly on `sha1::Sha1`.
fn hmac_sha1(key: &[u8], message: &[u8]) -> [u8; 20] {
    const BLOCK_SIZE: usize = 64;
    let mut key_block = [0u8; BLOCK_SIZE];
    if key.len() > BLOCK_SIZE {
        let digest = Sha1::digest(key);
        key_block[..20].copy_from_slice(&digest);
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }

    let mut ipad = [0x36u8; BLOCK_SIZE];
    let mut opad = [0x5Cu8; BLOCK_SIZE];
    for i in 0..BLOCK_SIZE {
        ipad[i] ^= key_block[i];
        opad[i] ^= key_block[i];
    }

    let mut inner = Sha1::new();
    inner.update(ipad);
    inner.update(message);
    let inner_hash = inner.finalize();

    let mut outer = Sha1::new();
    outer.update(opad);
    outer.update(inner_hash);
    let outer_hash = outer.finalize();

    let mut out = [0u8; 20];
    out.copy_from_slice(&outer_hash);
    out
}

/// Derives Spotify's web-player TOTP secret bytes from the obfuscated cipher table
/// and computes a 6-digit RFC 6238 TOTP code for `unix_timestamp_secs`.
pub fn generate_spotify_totp(unix_timestamp_secs: i64, cipher: &[u8]) -> String {
    let mut joined_digits = String::with_capacity(cipher.len() * 3);
    for (idx, &byte) in cipher.iter().enumerate() {
        let transformed = byte ^ ((idx % 33 + 9) as u8);
        joined_digits.push_str(&transformed.to_string());
    }
    let secret_bytes = joined_digits.as_bytes();
    let counter = (unix_timestamp_secs.max(0) as u64) / 30;
    let hash = hmac_sha1(secret_bytes, &counter.to_be_bytes());
    let offset = (hash[19] & 0x0f) as usize;
    let binary = (((hash[offset] & 0x7f) as u32) << 24)
        | ((hash[offset + 1] as u32) << 16)
        | ((hash[offset + 2] as u32) << 8)
        | (hash[offset + 3] as u32);
    format!("{:06}", binary % 1_000_000)
}

/// Pure-Rust Spotify web session authenticator handling `sp_dc` -> `accessToken` + `client-token`
/// exchange and expiry-aware caching.
#[derive(Clone)]
pub struct SpotifyAuthClient {
    http: reqwest::Client,
    sp_dc: Arc<RwLock<Option<String>>>,
    access_token_cache: Arc<RwLock<Option<CachedAccessToken>>>,
    client_token_cache: Arc<RwLock<Option<CachedClientToken>>>,
    session_info_cache: Arc<RwLock<Option<WebSessionInfo>>>,
    refresh_lock: Arc<AsyncMutex<()>>,
}

impl SpotifyAuthClient {
    pub fn new() -> CoreResult<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .user_agent(WEB_USER_AGENT)
            .build()?;
        Ok(Self {
            http,
            sp_dc: Arc::new(RwLock::new(None)),
            access_token_cache: Arc::new(RwLock::new(None)),
            client_token_cache: Arc::new(RwLock::new(None)),
            session_info_cache: Arc::new(RwLock::new(None)),
            refresh_lock: Arc::new(AsyncMutex::new(())),
        })
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    pub fn set_sp_dc(&self, sp_dc: Option<String>) {
        let normalized = sp_dc.and_then(|raw| extract_sp_dc(&raw));
        *self.sp_dc.write().unwrap_or_else(|e| e.into_inner()) = normalized;
        self.invalidate();
    }

    pub fn sp_dc(&self) -> Option<String> {
        self.sp_dc
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn has_sp_dc(&self) -> bool {
        self.sp_dc().is_some()
    }

    pub fn invalidate(&self) {
        *self
            .access_token_cache
            .write()
            .unwrap_or_else(|e| e.into_inner()) = None;
        *self
            .client_token_cache
            .write()
            .unwrap_or_else(|e| e.into_inner()) = None;
    }

    /// Returns cached or freshly exchanged `SpotifyAuthTokens` (`accessToken` + best-effort `client-token`).
    pub async fn get_tokens(&self) -> CoreResult<SpotifyAuthTokens> {
        let sp_dc = self.sp_dc().ok_or_else(|| {
            CoreError::Spotify("Not signed in to Spotify (missing sp_dc cookie)".to_string())
        })?;

        let now_ms = Utc::now().timestamp_millis();
        if let Some(cached) = self.read_valid_access_token(now_ms) {
            let client_token = self
                .get_or_fetch_client_token(cached.client_id.as_deref())
                .await;
            return Ok(SpotifyAuthTokens {
                access_token: cached.access_token,
                client_token,
                client_id: cached.client_id,
            });
        }

        let _guard = self.refresh_lock.lock().await;
        let now_ms = Utc::now().timestamp_millis();
        if let Some(cached) = self.read_valid_access_token(now_ms) {
            let client_token = self
                .get_or_fetch_client_token(cached.client_id.as_deref())
                .await;
            return Ok(SpotifyAuthTokens {
                access_token: cached.access_token,
                client_token,
                client_id: cached.client_id,
            });
        }

        let exchanged = self.exchange_sp_dc(&sp_dc).await?;
        let cached = CachedAccessToken {
            access_token: exchanged.access_token.clone(),
            expires_at_ms: exchanged.access_token_expiration_timestamp_ms,
            client_id: exchanged.client_id.clone(),
        };
        *self
            .access_token_cache
            .write()
            .unwrap_or_else(|e| e.into_inner()) = Some(cached);

        let client_token = self
            .get_or_fetch_client_token(exchanged.client_id.as_deref())
            .await;

        Ok(SpotifyAuthTokens {
            access_token: exchanged.access_token,
            client_token,
            client_id: exchanged.client_id,
        })
    }

    fn read_valid_access_token(&self, now_ms: i64) -> Option<CachedAccessToken> {
        self.access_token_cache
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .filter(|c| now_ms < c.expires_at_ms - TOKEN_REFRESH_MARGIN_MS)
    }

    fn read_valid_client_token(&self, now_ms: i64) -> Option<String> {
        self.client_token_cache
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .filter(|c| now_ms < c.expires_at_ms - TOKEN_REFRESH_MARGIN_MS)
            .map(|c| c.token)
    }

    async fn fetch_server_time_secs(&self) -> Option<i64> {
        let resp = self
            .http
            .get(SPOTIFY_SERVER_TIME_URL)
            .header(USER_AGENT, WEB_USER_AGENT)
            .header(ACCEPT, "application/json")
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let val: Value = resp.json().await.ok()?;
        val.get("serverTime").and_then(Value::as_i64)
    }

    async fn exchange_sp_dc(&self, sp_dc: &str) -> CoreResult<SpotifyTokenResponse> {
        let cookie_header = format!("sp_dc={sp_dc}");
        let mut last_err: Option<CoreError> = None;

        // Strategy 1: Modern `/api/token` endpoint with TOTP parameters.
        let local_secs = Utc::now().timestamp();
        let server_secs = self.fetch_server_time_secs().await.unwrap_or(local_secs);
        let totp_local = generate_spotify_totp(local_secs, SPOTIFY_TOTP_CIPHER);
        let totp_server = generate_spotify_totp(server_secs, SPOTIFY_TOTP_CIPHER);
        let totp_ver = SPOTIFY_TOTP_VER.to_string();

        let api_token_resp = self
            .http
            .get(SPOTIFY_API_TOKEN_URL)
            .query(&[
                ("reason", "init"),
                ("productType", "web-player"),
                ("totp", totp_local.as_str()),
                ("totpServer", totp_server.as_str()),
                ("totpVer", totp_ver.as_str()),
            ])
            .header(COOKIE, &cookie_header)
            .header(USER_AGENT, WEB_USER_AGENT)
            .header(ACCEPT, "application/json")
            .header("App-Platform", "WebPlayer")
            .header(ORIGIN, SPOTIFY_OPEN_ORIGIN)
            .header(REFERER, format!("{SPOTIFY_OPEN_ORIGIN}/"))
            .send()
            .await;

        match api_token_resp {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(body) = resp.text().await {
                    match parse_token_response(&body) {
                        Ok(tok) => return Ok(tok),
                        Err(e) => last_err = Some(e),
                    }
                }
            }
            Ok(resp) => {
                last_err = Some(CoreError::Spotify(format!(
                    "Spotify /api/token returned HTTP {}",
                    resp.status()
                )));
            }
            Err(e) => {
                last_err = Some(CoreError::Network(e));
            }
        }

        // Strategy 2: Legacy `/get_access_token` endpoint.
        let legacy_resp = self
            .http
            .get(SPOTIFY_LEGACY_TOKEN_URL)
            .query(&[("reason", "transport"), ("productType", "web_player")])
            .header(COOKIE, &cookie_header)
            .header(USER_AGENT, WEB_USER_AGENT)
            .header(ACCEPT, "application/json")
            .header("App-Platform", "WebPlayer")
            .header(ORIGIN, SPOTIFY_OPEN_ORIGIN)
            .header(REFERER, format!("{SPOTIFY_OPEN_ORIGIN}/"))
            .send()
            .await;

        match legacy_resp {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(body) = resp.text().await {
                    match parse_token_response(&body) {
                        Ok(tok) => return Ok(tok),
                        Err(e) => last_err = Some(e),
                    }
                }
            }
            Ok(resp) => {
                last_err = Some(CoreError::Spotify(format!(
                    "Spotify /get_access_token returned HTTP {}",
                    resp.status()
                )));
            }
            Err(e) => {
                last_err = Some(CoreError::Network(e));
            }
        }

        // Strategy 3: Embedded `<script id="session">` on `https://open.spotify.com/`.
        if let Ok(resp) = self
            .http
            .get(SPOTIFY_OPEN_ORIGIN)
            .header(COOKIE, &cookie_header)
            .header(USER_AGENT, WEB_USER_AGENT)
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(html) = resp.text().await {
                    if let Some(tok) = parse_embedded_session_token(&html) {
                        return Ok(tok);
                    }
                }
            }
        }

        Err(last_err.unwrap_or_else(|| {
            CoreError::Spotify("Unable to exchange Spotify sp_dc cookie for accessToken".to_string())
        }))
    }

    async fn fetch_web_session_info(&self) -> WebSessionInfo {
        if let Some(cached) = self
            .session_info_cache
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        {
            return cached;
        }

        let mut client_version = FALLBACK_CLIENT_VERSION.to_string();
        let mut device_id = uuid::Uuid::new_v4().to_string();

        if let Ok(resp) = self
            .http
            .get(SPOTIFY_OPEN_ORIGIN)
            .header(USER_AGENT, WEB_USER_AGENT)
            .send()
            .await
        {
            for val in resp.headers().get_all(reqwest::header::SET_COOKIE) {
                if let Ok(s) = val.to_str() {
                    if let Some(rest) = s.strip_prefix("sp_t=") {
                        let candidate = rest.split(';').next().unwrap_or_default().trim();
                        if !candidate.is_empty() {
                            device_id = candidate.to_string();
                            break;
                        }
                    }
                }
            }
            if let Ok(html) = resp.text().await {
                if let Some(ver) = parse_app_server_config_client_version(&html) {
                    client_version = ver;
                }
            }
        }

        let info = WebSessionInfo {
            client_version,
            device_id,
        };
        *self
            .session_info_cache
            .write()
            .unwrap_or_else(|e| e.into_inner()) = Some(info.clone());
        info
    }

    async fn get_or_fetch_client_token(&self, client_id: Option<&str>) -> Option<String> {
        let now_ms = Utc::now().timestamp_millis();
        if let Some(token) = self.read_valid_client_token(now_ms) {
            return Some(token);
        }

        let client_id = client_id.map(str::trim).filter(|s| !s.is_empty())?;
        let session = self.fetch_web_session_info().await;

        let payload = json!({
            "client_data": {
                "client_version": session.client_version,
                "client_id": client_id,
                "js_sdk_data": {
                    "device_brand": "unknown",
                    "device_model": "unknown",
                    "os": "windows",
                    "os_version": "NT 10.0",
                    "device_id": session.device_id,
                    "device_type": "computer",
                }
            }
        });

        let body_bytes = serde_json::to_vec(&payload).ok()?;

        // Send bare `application/json` (without `; charset=utf-8`), as Spotify's clienttoken
        // endpoint rejects charset-qualified content types with HTTP 400.
        let resp = self
            .http
            .post(SPOTIFY_CLIENT_TOKEN_URL)
            .header(CONTENT_TYPE, "application/json")
            .header(ACCEPT, "application/json")
            .header(USER_AGENT, WEB_USER_AGENT)
            .body(body_bytes)
            .send()
            .await
            .ok()?;

        if !resp.status().is_success() {
            tracing::debug!(
                status = %resp.status(),
                "Spotify client-token request failed; proceeding with bearer token only"
            );
            return None;
        }

        let body = resp.text().await.ok()?;
        let (token, ttl_secs) = parse_client_token_response(&body).ok()?;
        *self
            .client_token_cache
            .write()
            .unwrap_or_else(|e| e.into_inner()) = Some(CachedClientToken {
            token: token.clone(),
            expires_at_ms: now_ms + ttl_secs * 1000,
        });
        Some(token)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_sp_dc_from_raw_and_cookie_header() {
        assert_eq!(
            extract_sp_dc("AQB_example_token_123").as_deref(),
            Some("AQB_example_token_123")
        );
        assert_eq!(
            extract_sp_dc("sp_t=abc; sp_dc=AQB_from_header; sp_key=xyz").as_deref(),
            Some("AQB_from_header")
        );
        assert_eq!(extract_sp_dc("sp_t=abc; sp_key=xyz"), None);
        assert_eq!(extract_sp_dc("   "), None);
    }

    #[test]
    fn test_parse_token_response_valid_and_anonymous() {
        let future_ms = Utc::now().timestamp_millis() + 3_600_000;
        let raw = format!(
            r#"{{
                "clientId": "d8a5ed958d274c1e8ee71fcdc6a4f3b8",
                "accessToken": "BQD_valid_access_token",
                "accessTokenExpirationTimestampMs": {future_ms},
                "isAnonymous": false
            }}"#
        );
        let parsed = parse_token_response(&raw).expect("valid token response");
        assert_eq!(parsed.access_token, "BQD_valid_access_token");
        assert_eq!(parsed.access_token_expiration_timestamp_ms, future_ms);
        assert_eq!(
            parsed.client_id.as_deref(),
            Some("d8a5ed958d274c1e8ee71fcdc6a4f3b8")
        );
        assert!(!parsed.is_anonymous);

        let anon = r#"{
            "clientId": "abc",
            "accessToken": "BQD_anon",
            "accessTokenExpirationTimestampMs": 9999999999999,
            "isAnonymous": true
        }"#;
        assert!(parse_token_response(anon).is_err());

        let empty = r#"{"accessToken": "", "isAnonymous": false}"#;
        assert!(parse_token_response(empty).is_err());
    }

    #[test]
    fn test_parse_client_token_response() {
        let raw = r#"{
            "response_type": "RESPONSE_GRANTED_TOKEN_RESPONSE",
            "granted_token": {
                "token": "AAB_client_token_xyz",
                "expires_after_seconds": 1209600
            }
        }"#;
        let (token, ttl) = parse_client_token_response(raw).expect("valid client token");
        assert_eq!(token, "AAB_client_token_xyz");
        assert_eq!(ttl, 1_209_600);

        let rejected = r#"{"response_type": "RESPONSE_CHALLENGES_RESPONSE"}"#;
        assert!(parse_client_token_response(rejected).is_err());
    }

    #[test]
    fn test_parse_app_server_config_client_version() {
        // Base64 of `{"clientVersion":"1.2.60.123.gabcdef"}`
        let b64 = "eyJjbGllbnRWZXJzaW9uIjoiMS4yLjYwLjEyMy5nYWJjZGVmIn0=";
        let html = format!(
            r#"<html><head><script id="appServerConfig" type="text/plain">{b64}</script></head></html>"#
        );
        assert_eq!(
            parse_app_server_config_client_version(&html).as_deref(),
            Some("1.2.60.123.gabcdef")
        );
    }

    #[test]
    fn test_generate_spotify_totp_produces_6_digits() {
        // 1_700_000_010 % 30 == 0, so [1_700_000_010..=1_700_000_039] share one 30-second TOTP step.
        let code = generate_spotify_totp(1_700_000_010, SPOTIFY_TOTP_CIPHER);
        assert_eq!(code.len(), 6);
        assert!(code.chars().all(|c| c.is_ascii_digit()));
        assert_eq!(
            code,
            generate_spotify_totp(1_700_000_025, SPOTIFY_TOTP_CIPHER)
        );
    }

    #[test]
    fn test_spotify_token_structs_redact_secrets_in_debug() {
        let resp = SpotifyTokenResponse {
            access_token: "secret-access-token-abc".to_string(),
            access_token_expiration_timestamp_ms: 1_700_000_000_000,
            client_id: Some("cid-123".to_string()),
            is_anonymous: false,
        };
        let resp_dbg = format!("{resp:?}");
        assert!(resp_dbg.contains("[REDACTED]"));
        assert!(!resp_dbg.contains("secret-access-token-abc"));

        let tokens = SpotifyAuthTokens {
            access_token: "secret-bearer-token-xyz".to_string(),
            client_token: Some("secret-client-token-999".to_string()),
            client_id: Some("cid-123".to_string()),
        };
        let tokens_dbg = format!("{tokens:?}");
        assert!(tokens_dbg.contains("[REDACTED]"));
        assert!(!tokens_dbg.contains("secret-bearer-token-xyz"));
        assert!(!tokens_dbg.contains("secret-client-token-999"));

        let cached_access = CachedAccessToken {
            access_token: "cached-access-secret".to_string(),
            expires_at_ms: 1_700_000_000_000,
            client_id: None,
        };
        let ca_dbg = format!("{cached_access:?}");
        assert!(ca_dbg.contains("[REDACTED]"));
        assert!(!ca_dbg.contains("cached-access-secret"));

        let cached_client = CachedClientToken {
            token: "cached-client-secret".to_string(),
            expires_at_ms: 1_700_000_000_000,
        };
        let cc_dbg = format!("{cached_client:?}");
        assert!(cc_dbg.contains("[REDACTED]"));
        assert!(!cc_dbg.contains("cached-client-secret"));
    }
}
