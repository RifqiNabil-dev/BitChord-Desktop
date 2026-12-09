use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use reqwest::header::{HeaderMap, HeaderValue, ORIGIN, RANGE, REFERER, USER_AGENT};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{CoreError, CoreResult};
use crate::innertube::{MUSIC_BASE, MUSIC_ORIGIN, WEB_USER_AGENT};

/// 1 MiB byte-probe boundary (`AUTH_BOUNDARY_BYTES`) to catch YouTube CDN post-1MiB 403 throttling.
pub const AUTH_BOUNDARY_BYTES: u64 = 1_048_576;
/// Minimum probe read size (16 KiB).
pub const PROBE_BYTES: u64 = 16_384;
/// Byte-probe HTTP timeout (6 seconds).
pub const PROBE_TIMEOUT_SECS: u64 = 6;
/// Valid stream URL cache TTL (20 minutes).
pub const URL_TTL: Duration = Duration::from_secs(20 * 60);
/// Maximum cached stream URLs (LRU capacity 32).
pub const URL_CACHE_CAPACITY: usize = 32;
/// Excluded client cooldown TTL (10 minutes).
pub const EXCLUDE_TTL: Duration = Duration::from_secs(10 * 60);
/// Unplayable videoId cache TTL (10 minutes).
pub const UNPLAYABLE_TTL: Duration = Duration::from_secs(10 * 60);

/// Client profiles used in the InnerTube `/player` fallback chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PlayerClientKind {
    VisionOs,
    Ios,
    AndroidVr,
    WebRemix,
}

impl PlayerClientKind {
    /// Default fallback order per `docs/INNERTUBE_ENDPOINTS.md`.
    pub const FALLBACK_CHAIN: [Self; 4] = [
        Self::VisionOs,
        Self::Ios,
        Self::AndroidVr,
        Self::WebRemix,
    ];

    pub fn client_name(self) -> &'static str {
        match self {
            Self::VisionOs => "VISIONOS",
            Self::Ios => "IOS",
            Self::AndroidVr => "ANDROID_VR",
            Self::WebRemix => "WEB_REMIX",
        }
    }

    pub fn client_id(self) -> &'static str {
        match self {
            Self::VisionOs => "101",
            Self::Ios => "5",
            Self::AndroidVr => "28",
            Self::WebRemix => "67",
        }
    }

    pub fn client_version(self) -> &'static str {
        match self {
            Self::VisionOs => "1.02",
            Self::Ios => "21.26.4",
            Self::AndroidVr => "1.65.10",
            Self::WebRemix => "1.20260707.12.00",
        }
    }

    pub fn user_agent(self) -> &'static str {
        match self {
            Self::VisionOs => {
                "com.google.ios.youtube/1.02 (RealityDevice14,1; U; CPU visionOS 2_0 like Mac OS X;)"
            }
            Self::Ios => {
                "com.google.ios.youtube/21.26.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)"
            }
            Self::AndroidVr => {
                "com.google.android.apps.youtube.vr.oculus/1.65.10 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip"
            }
            Self::WebRemix => WEB_USER_AGENT,
        }
    }

    /// Native clients MUST NOT send Origin/Referer to `googlevideo.com`.
    pub fn origin(self) -> Option<&'static str> {
        match self {
            Self::VisionOs | Self::Ios | Self::AndroidVr => None,
            Self::WebRemix => Some(MUSIC_ORIGIN),
        }
    }

    /// Endpoint URL for `/player`.
    pub fn player_endpoint(self) -> &'static str {
        match self {
            Self::WebRemix => "https://music.youtube.com/youtubei/v1/player?prettyPrint=false",
            Self::VisionOs | Self::Ios | Self::AndroidVr => {
                "https://www.youtube.com/youtubei/v1/player?prettyPrint=false"
            }
        }
    }

    /// Builds the `/player` JSON request body WITHOUT `adPlaybackContext` (forbidden per spec).
    pub fn build_player_body(self, video_id: &str, visitor_data: Option<&str>) -> Value {
        let mut client = match self {
            Self::VisionOs => json!({
                "clientName": self.client_name(),
                "clientVersion": self.client_version(),
                "deviceMake": "Apple",
                "deviceModel": "RealityDevice14,1",
                "osName": "visionOS",
                "osVersion": "2.0",
                "hl": "en",
                "gl": "US"
            }),
            Self::Ios => json!({
                "clientName": self.client_name(),
                "clientVersion": self.client_version(),
                "deviceMake": "Apple",
                "deviceModel": "iPhone16,2",
                "osName": "iPhone",
                "osVersion": "18.3.2.22D82",
                "hl": "en",
                "gl": "US"
            }),
            Self::AndroidVr => json!({
                "clientName": self.client_name(),
                "clientVersion": self.client_version(),
                "deviceMake": "Oculus",
                "deviceModel": "Quest 3",
                "osName": "Android",
                "osVersion": "12L",
                "androidSdkVersion": 32,
                "hl": "en",
                "gl": "US"
            }),
            Self::WebRemix => json!({
                "clientName": self.client_name(),
                "clientVersion": self.client_version(),
                "hl": "en",
                "gl": "US"
            }),
        };

        if let Some(vd) = visitor_data.filter(|s| !s.trim().is_empty()) {
            if let Some(obj) = client.as_object_mut() {
                obj.insert("visitorData".to_string(), json!(vd));
            }
        }

        let mut body = json!({
            "videoId": video_id,
            "contentCheckOk": true,
            "racyCheckOk": true,
            "context": {
                "client": client,
                "user": { "lockedSafetyMode": false },
                "request": { "useSsl": true }
            }
        });

        // For WEB_REMIX, include contentPlaybackContext (NEVER adPlaybackContext).
        if self == Self::WebRemix {
            if let Some(obj) = body.as_object_mut() {
                obj.insert(
                    "playbackContext".to_string(),
                    json!({
                        "contentPlaybackContext": {
                            "html5Preference": "HTML5_PREF_WANTS",
                            "referer": format!("{MUSIC_ORIGIN}/watch?v={video_id}")
                        }
                    }),
                );
            }
        }

        body
    }

    /// Media headers required when fetching audio bytes from `googlevideo.com`.
    pub fn media_headers(self) -> HashMap<String, String> {
        let mut map = HashMap::new();
        map.insert("User-Agent".to_string(), self.user_agent().to_string());
        if let Some(origin) = self.origin() {
            map.insert("Origin".to_string(), origin.to_string());
            map.insert("Referer".to_string(), format!("{origin}/"));
        }
        map
    }
}

/// A validated playable audio stream resolved from YouTube Music InnerTube.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedInnerTubeStream {
    pub video_id: String,
    pub url: String,
    pub itag: u32,
    pub mime_type: String,
    pub codec: String,
    pub bitrate_kbps: u32,
    pub sample_rate_hz: Option<u32>,
    pub content_length: Option<u64>,
    pub client: PlayerClientKind,
    pub headers: HashMap<String, String>,
}

#[derive(Debug, Clone)]
struct CachedStream {
    stream: ResolvedInnerTubeStream,
    expires_at: Instant,
}

#[derive(Debug, Default)]
struct ResolverState {
    /// LRU cache of validated stream URLs (max 32, TTL 20 min).
    lru_order: VecDeque<String>,
    url_cache: HashMap<String, CachedStream>,
    /// Temporarily excluded clients (TTL 10 min on 403/404/410).
    excluded_clients: HashMap<PlayerClientKind, Instant>,
    /// Permanently/temporarily unplayable videoIds (TTL 10 min).
    unplayable: HashMap<String, (String, Instant)>,
}

impl ResolverState {
    fn get_cached(&mut self, video_id: &str) -> Option<ResolvedInnerTubeStream> {
        let now = Instant::now();
        if let Some(entry) = self.url_cache.get(video_id) {
            if entry.expires_at > now {
                let stream = entry.stream.clone();
                // Promote to MRU
                self.lru_order.retain(|k| k != video_id);
                self.lru_order.push_back(video_id.to_string());
                return Some(stream);
            }
        }
        self.url_cache.remove(video_id);
        self.lru_order.retain(|k| k != video_id);
        None
    }

    fn insert_cached(&mut self, video_id: String, stream: ResolvedInnerTubeStream) {
        let expires_at = Instant::now() + URL_TTL;
        self.lru_order.retain(|k| k != &video_id);
        self.lru_order.push_back(video_id.clone());
        self.url_cache
            .insert(video_id, CachedStream { stream, expires_at });

        while self.lru_order.len() > URL_CACHE_CAPACITY {
            if let Some(oldest) = self.lru_order.pop_front() {
                self.url_cache.remove(&oldest);
            }
        }
    }

    fn is_client_excluded(&mut self, client: PlayerClientKind) -> bool {
        let now = Instant::now();
        if let Some(&until) = self.excluded_clients.get(&client) {
            if until > now {
                return true;
            }
            self.excluded_clients.remove(&client);
        }
        false
    }

    fn exclude_client(&mut self, client: PlayerClientKind) {
        self.excluded_clients
            .insert(client, Instant::now() + EXCLUDE_TTL);
    }

    fn check_unplayable(&mut self, video_id: &str) -> Option<String> {
        let now = Instant::now();
        if let Some((reason, until)) = self.unplayable.get(video_id) {
            if *until > now {
                return Some(reason.clone());
            }
            self.unplayable.remove(video_id);
        }
        None
    }

    fn mark_unplayable(&mut self, video_id: String, reason: String) {
        self.unplayable
            .insert(video_id, (reason, Instant::now() + UNPLAYABLE_TTL));
    }
}

/// Resolves YouTube Music audio streams via client fallback chain + 1 MiB byte probe + TTL caches.
pub struct StreamResolver {
    http: reqwest::Client,
    probe_http: reqwest::Client,
    state: Mutex<ResolverState>,
}

impl StreamResolver {
    pub fn new() -> CoreResult<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(12))
            .build()?;
        let probe_http = reqwest::Client::builder()
            .timeout(Duration::from_secs(PROBE_TIMEOUT_SECS))
            .build()?;
        Ok(Self {
            http,
            probe_http,
            state: Mutex::new(ResolverState::default()),
        })
    }

    /// Clears cached stream URLs (e.g. when quality settings change).
    pub fn clear_cache(&self) {
        let mut st = self.state.lock().expect("stream resolver mutex poisoned");
        st.url_cache.clear();
        st.lru_order.clear();
    }

    /// Resolves and byte-probes a playable audio stream for `video_id`.
    pub async fn resolve(
        &self,
        video_id: &str,
        visitor_data: Option<&str>,
    ) -> CoreResult<ResolvedInnerTubeStream> {
        self.resolve_with_preference(video_id, visitor_data, false)
            .await
    }

    /// Resolves a stream preferring MP4/AAC (`itag 141`/`140`) for native `symphonia` decoding.
    pub async fn resolve_for_symphonia(
        &self,
        video_id: &str,
        visitor_data: Option<&str>,
    ) -> CoreResult<ResolvedInnerTubeStream> {
        self.resolve_with_preference(video_id, visitor_data, true)
            .await
    }

    async fn resolve_with_preference(
        &self,
        video_id: &str,
        visitor_data: Option<&str>,
        prefer_mp4_aac: bool,
    ) -> CoreResult<ResolvedInnerTubeStream> {
        let video_id = video_id.trim();
        if video_id.is_empty() {
            return Err(CoreError::InvalidInput(
                "video_id cannot be empty".to_string(),
            ));
        }

        let cache_key = if prefer_mp4_aac {
            format!("{video_id}#mp4")
        } else {
            video_id.to_string()
        };

        {
            let mut st = self.state.lock().expect("stream resolver mutex poisoned");
            if let Some(cached) = st.get_cached(&cache_key) {
                return Ok(cached);
            }
            if let Some(reason) = st.check_unplayable(video_id) {
                return Err(CoreError::InnerTube(format!(
                    "Track {video_id} is cached as unplayable: {reason}"
                )));
            }
        }

        let mut last_error: Option<String> = None;

        for client in PlayerClientKind::FALLBACK_CHAIN {
            let excluded = {
                let mut st = self.state.lock().expect("stream resolver mutex poisoned");
                st.is_client_excluded(client)
            };
            if excluded {
                tracing::debug!(?client, video_id, "Skipping excluded InnerTube client");
                continue;
            }

            match self
                .try_client(client, video_id, visitor_data, prefer_mp4_aac)
                .await
            {
                Ok(stream) => {
                    let mut st = self.state.lock().expect("stream resolver mutex poisoned");
                    st.insert_cached(cache_key, stream.clone());
                    return Ok(stream);
                }
                Err(ClientAttemptError::PermanentUnplayable(reason)) => {
                    let mut st = self.state.lock().expect("stream resolver mutex poisoned");
                    st.mark_unplayable(video_id.to_string(), reason.clone());
                    return Err(CoreError::InnerTube(format!(
                        "Track {video_id} is unplayable: {reason}"
                    )));
                }
                Err(ClientAttemptError::ExcludeClient(reason)) => {
                    tracing::warn!(?client, video_id, %reason, "Excluding InnerTube client for 10 min");
                    let mut st = self.state.lock().expect("stream resolver mutex poisoned");
                    st.exclude_client(client);
                    last_error = Some(format!("{:?}: {reason}", client));
                }
                Err(ClientAttemptError::SoftFailure(reason)) => {
                    tracing::debug!(?client, video_id, %reason, "InnerTube client attempt failed");
                    last_error = Some(format!("{:?}: {reason}", client));
                }
            }
        }

        Err(CoreError::InnerTube(format!(
            "All InnerTube stream clients failed for {video_id}: {}",
            last_error.unwrap_or_else(|| "no eligible clients".to_string())
        )))
    }

    async fn try_client(
        &self,
        client: PlayerClientKind,
        video_id: &str,
        visitor_data: Option<&str>,
        prefer_mp4_aac: bool,
    ) -> Result<ResolvedInnerTubeStream, ClientAttemptError> {
        let body = client.build_player_body(video_id, visitor_data);
        let mut req = self
            .http
            .post(client.player_endpoint())
            .header(USER_AGENT, client.user_agent())
            .header("X-YouTube-Client-Name", client.client_id())
            .header("X-YouTube-Client-Version", client.client_version());

        if let Some(origin) = client.origin() {
            req = req
                .header(ORIGIN, origin)
                .header("X-Origin", origin)
                .header(REFERER, format!("{origin}/"));
        }
        if let Some(vd) = visitor_data.filter(|s| !s.trim().is_empty()) {
            req = req.header("X-Goog-Visitor-Id", vd);
        }

        let resp = req
            .json(&body)
            .send()
            .await
            .map_err(|e| ClientAttemptError::SoftFailure(e.to_string()))?;

        let status = resp.status().as_u16();
        if matches!(status, 403 | 404 | 410) {
            return Err(ClientAttemptError::ExcludeClient(format!("HTTP {status}")));
        }
        if !resp.status().is_success() {
            return Err(ClientAttemptError::SoftFailure(format!("HTTP {status}")));
        }

        let payload: Value = resp
            .json()
            .await
            .map_err(|e| ClientAttemptError::SoftFailure(e.to_string()))?;

        if let Some(err) = check_playability_status(&payload, client) {
            return Err(err);
        }

        let candidate = if prefer_mp4_aac {
            select_best_symphonia_audio_format(&payload, video_id, client)
                .or_else(|| select_best_audio_format(&payload, video_id, client))
        } else {
            select_best_audio_format(&payload, video_id, client)
        }
        .ok_or_else(|| ClientAttemptError::SoftFailure("no direct audio format".to_string()))?;

        self.byte_probe(&candidate).await?;
        Ok(candidate)
    }

    /// Executes the 1 MiB boundary byte probe (`Range` request, 6s timeout).
    async fn byte_probe(
        &self,
        stream: &ResolvedInnerTubeStream,
    ) -> Result<(), ClientAttemptError> {
        let range_header = compute_probe_range(stream.content_length);
        let mut headers = HeaderMap::new();
        for (k, v) in &stream.headers {
            if let (Ok(name), Ok(val)) = (
                reqwest::header::HeaderName::from_bytes(k.as_bytes()),
                HeaderValue::from_str(v),
            ) {
                headers.insert(name, val);
            }
        }
        if let Ok(rv) = HeaderValue::from_str(&range_header) {
            headers.insert(RANGE, rv);
        }

        let resp = self
            .probe_http
            .get(&stream.url)
            .headers(headers)
            .send()
            .await
            .map_err(|e| ClientAttemptError::SoftFailure(format!("byte probe failed: {e}")))?;

        let status = resp.status().as_u16();
        if matches!(status, 403 | 404 | 410) {
            return Err(ClientAttemptError::ExcludeClient(format!(
                "byte probe HTTP {status}"
            )));
        }
        if !resp.status().is_success() {
            return Err(ClientAttemptError::SoftFailure(format!(
                "byte probe HTTP {status}"
            )));
        }

        if let Some(ct) = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
        {
            let lower = ct.to_ascii_lowercase();
            if !lower.starts_with("audio/") && !lower.starts_with("application/octet-stream") {
                return Err(ClientAttemptError::SoftFailure(format!(
                    "byte probe unexpected Content-Type: {ct}"
                )));
            }
        }

        let bytes = resp
            .bytes()
            .await
            .map_err(|e| ClientAttemptError::SoftFailure(format!("byte probe read error: {e}")))?;

        let expected_min = stream
            .content_length
            .map(|clen| clen.min(PROBE_BYTES) as usize)
            .unwrap_or(1024);
        if bytes.len() < expected_min {
            return Err(ClientAttemptError::SoftFailure(format!(
                "byte probe too short: got {} bytes, expected >= {}",
                bytes.len(),
                expected_min
            )));
        }

        Ok(())
    }
}

enum ClientAttemptError {
    PermanentUnplayable(String),
    ExcludeClient(String),
    SoftFailure(String),
}

/// Computes the HTTP `Range` header value for the 1 MiB auth-boundary byte probe.
pub fn compute_probe_range(content_length: Option<u64>) -> String {
    let start = match content_length {
        Some(clen) if clen > AUTH_BOUNDARY_BYTES + PROBE_BYTES => AUTH_BOUNDARY_BYTES,
        _ => 0,
    };
    let end = start + PROBE_BYTES - 1;
    format!("bytes={start}-{end}")
}

fn check_playability_status(
    payload: &Value,
    client: PlayerClientKind,
) -> Option<ClientAttemptError> {
    let status = payload
        .pointer("/playabilityStatus/status")
        .and_then(Value::as_str)
        .unwrap_or("");
    if status.eq_ignore_ascii_case("OK") || status.is_empty() {
        return None;
    }

    let reason = payload
        .pointer("/playabilityStatus/reason")
        .and_then(Value::as_str)
        .unwrap_or(status)
        .to_string();
    let lower = reason.to_ascii_lowercase();

    // Permanent unplayable conditions (geo-block, private, unavailable, premium-only)
    if lower.contains("private video")
        || lower.contains("not available in your country")
        || lower.contains("video unavailable")
        || lower.contains("music premium")
    {
        return Some(ClientAttemptError::PermanentUnplayable(reason));
    }

    // Age-restricted or login-required on native clients can fall through to WEB_REMIX.
    if client == PlayerClientKind::WebRemix && status.eq_ignore_ascii_case("LOGIN_REQUIRED") {
        return Some(ClientAttemptError::PermanentUnplayable(reason));
    }

    Some(ClientAttemptError::SoftFailure(format!("{status}: {reason}")))
}

/// Selects the highest-priority Symphonia-decodable MP4/AAC audio format (`itag 141`/`140`).
pub fn select_best_symphonia_audio_format(
    payload: &Value,
    video_id: &str,
    client: PlayerClientKind,
) -> Option<ResolvedInnerTubeStream> {
    let formats = payload
        .pointer("/streamingData/adaptiveFormats")
        .and_then(Value::as_array)?;

    let mut candidates: Vec<(i32, u32, ResolvedInnerTubeStream)> = Vec::new();
    for fmt in formats {
        let Some(url) = fmt.get("url").and_then(Value::as_str).filter(|u| !u.is_empty()) else {
            continue;
        };
        let mime_type = fmt
            .get("mimeType")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let lower_mime = mime_type.to_ascii_lowercase();
        if !lower_mime.starts_with("audio/mp4") {
            continue;
        }
        let itag = fmt.get("itag").and_then(Value::as_u64).unwrap_or(0) as u32;
        let bitrate_bps = fmt.get("bitrate").and_then(Value::as_u64).unwrap_or(0) as u32;
        let bitrate_kbps = bitrate_bps / 1000;
        let sample_rate_hz = fmt.get("audioSampleRate").and_then(|v| {
            v.as_str()
                .and_then(|s| s.parse::<u32>().ok())
                .or_else(|| v.as_u64().map(|n| n as u32))
        });
        let content_length = fmt.get("contentLength").and_then(|v| {
            v.as_str()
                .and_then(|s| s.parse::<u64>().ok())
                .or_else(|| v.as_u64())
        });
        let priority = match itag {
            141 => 100,
            140 => 90,
            _ => 50,
        };
        candidates.push((
            priority,
            bitrate_kbps,
            ResolvedInnerTubeStream {
                video_id: video_id.to_string(),
                url: url.to_string(),
                itag,
                mime_type,
                codec: "aac".to_string(),
                bitrate_kbps,
                sample_rate_hz,
                content_length,
                client,
                headers: client.media_headers(),
            },
        ));
    }

    candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    candidates.into_iter().next().map(|(_, _, s)| s)
}

/// Selects the highest-priority direct audio format from `streamingData.adaptiveFormats`.
/// Priority: Opus 774 (Premium) -> Opus 251 -> AAC 140 -> highest bitrate direct `audio/*`.
pub fn select_best_audio_format(
    payload: &Value,
    video_id: &str,
    client: PlayerClientKind,
) -> Option<ResolvedInnerTubeStream> {
    let formats = payload
        .pointer("/streamingData/adaptiveFormats")
        .and_then(Value::as_array)?;

    let mut candidates: Vec<(i32, u32, ResolvedInnerTubeStream)> = Vec::new();

    for fmt in formats {
        let Some(url) = fmt.get("url").and_then(Value::as_str).filter(|u| !u.is_empty()) else {
            continue;
        };
        let mime_type = fmt
            .get("mimeType")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if !mime_type.to_ascii_lowercase().starts_with("audio/") {
            continue;
        }

        let itag = fmt.get("itag").and_then(Value::as_u64).unwrap_or(0) as u32;
        let bitrate_bps = fmt.get("bitrate").and_then(Value::as_u64).unwrap_or(0) as u32;
        let bitrate_kbps = bitrate_bps / 1000;
        let sample_rate_hz = fmt
            .get("audioSampleRate")
            .and_then(|v| v.as_str().and_then(|s| s.parse::<u32>().ok()).or_else(|| v.as_u64().map(|n| n as u32)));
        let content_length = fmt
            .get("contentLength")
            .and_then(|v| v.as_str().and_then(|s| s.parse::<u64>().ok()).or_else(|| v.as_u64()));

        let codec = if mime_type.contains("opus") || itag == 251 || itag == 774 {
            "opus".to_string()
        } else if mime_type.contains("mp4a") || itag == 140 {
            "aac".to_string()
        } else {
            "audio".to_string()
        };

        let rank = match itag {
            774 => 100, // YouTube Premium Opus >= 256 kbps
            251 => 90,  // Standard Opus ~160 kbps
            140 => 70,  // AAC/MP4 ~128 kbps
            250 => 60,  // Opus ~70 kbps
            249 => 50,  // Opus ~50 kbps
            _ => 40,
        };

        candidates.push((
            rank,
            bitrate_kbps,
            ResolvedInnerTubeStream {
                video_id: video_id.to_string(),
                url: url.to_string(),
                itag,
                mime_type,
                codec,
                bitrate_kbps,
                sample_rate_hz,
                content_length,
                client,
                headers: client.media_headers(),
            },
        ));
    }

    candidates
        .into_iter()
        .max_by_key(|(rank, kbps, _)| (*rank, *kbps))
        .map(|(_, _, stream)| stream)
}

/// Ensures `MUSIC_BASE` stays referenced and validates player request invariants.
#[allow(dead_code)]
fn _assert_music_base() -> &'static str {
    MUSIC_BASE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_player_body_never_contains_ad_playback_context() {
        for client in PlayerClientKind::FALLBACK_CHAIN {
            let body = client.build_player_body("dQw4w9WgXcQ", Some("CgtTestVisitor"));
            let raw = serde_json::to_string(&body).unwrap();
            assert!(
                !raw.contains("adPlaybackContext"),
                "{client:?} body must never include adPlaybackContext"
            );
            assert_eq!(body["videoId"], "dQw4w9WgXcQ");
            assert_eq!(body["contentCheckOk"], true);
            assert_eq!(body["racyCheckOk"], true);
        }
    }

    #[test]
    fn test_probe_range_uses_1mib_boundary_for_large_streams() {
        assert_eq!(compute_probe_range(Some(5_000_000)), "bytes=1048576-1064959");
        assert_eq!(compute_probe_range(Some(500_000)), "bytes=0-16383");
        assert_eq!(compute_probe_range(None), "bytes=0-16383");
    }

    #[test]
    fn test_select_best_audio_format_prefers_opus_251_over_aac_140() {
        let payload = json!({
            "streamingData": {
                "adaptiveFormats": [
                    {
                        "itag": 140,
                        "url": "https://rr1.googlevideo.com/aac",
                        "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                        "bitrate": 130000,
                        "audioSampleRate": "44100",
                        "contentLength": "3000000"
                    },
                    {
                        "itag": 251,
                        "url": "https://rr1.googlevideo.com/opus",
                        "mimeType": "audio/webm; codecs=\"opus\"",
                        "bitrate": 160000,
                        "audioSampleRate": "48000",
                        "contentLength": "3500000"
                    }
                ]
            }
        });

        let selected =
            select_best_audio_format(&payload, "vid123", PlayerClientKind::VisionOs).unwrap();
        assert_eq!(selected.itag, 251);
        assert_eq!(selected.codec, "opus");
        assert_eq!(selected.sample_rate_hz, Some(48000));
        assert_eq!(selected.content_length, Some(3_500_000));
        assert!(!selected.headers.contains_key("Origin"));
    }

    #[test]
    fn test_resolver_cache_lru_and_exclusions() {
        let mut st = ResolverState::default();
        assert!(!st.is_client_excluded(PlayerClientKind::Ios));
        st.exclude_client(PlayerClientKind::Ios);
        assert!(st.is_client_excluded(PlayerClientKind::Ios));

        st.mark_unplayable("bad1".to_string(), "Private video".to_string());
        assert_eq!(st.check_unplayable("bad1").as_deref(), Some("Private video"));

        for i in 0..(URL_CACHE_CAPACITY + 5) {
            let vid = format!("v{i}");
            st.insert_cached(
                vid.clone(),
                ResolvedInnerTubeStream {
                    video_id: vid,
                    url: "https://example.com/a".to_string(),
                    itag: 251,
                    mime_type: "audio/webm".to_string(),
                    codec: "opus".to_string(),
                    bitrate_kbps: 160,
                    sample_rate_hz: Some(48000),
                    content_length: None,
                    client: PlayerClientKind::VisionOs,
                    headers: HashMap::new(),
                },
            );
        }
        assert_eq!(st.url_cache.len(), URL_CACHE_CAPACITY);
        assert!(st.get_cached("v0").is_none());
        assert!(st.get_cached(&format!("v{}", URL_CACHE_CAPACITY + 4)).is_some());
    }
}
