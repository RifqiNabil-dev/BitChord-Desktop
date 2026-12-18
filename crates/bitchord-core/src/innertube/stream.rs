use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use chrono::Utc;
use reqwest::header::{
    HeaderMap, HeaderValue, AUTHORIZATION, COOKIE, ORIGIN, RANGE, REFERER, USER_AGENT,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{CoreError, CoreResult};
use crate::innertube::{
    compute_sapisid_hash, InnerTubeAuth, MUSIC_BASE, MUSIC_ORIGIN, WEB_USER_AGENT,
};

/// Standard YouTube origin used for `SAPISIDHASH` signing on `www.youtube.com` endpoints.
const YOUTUBE_ORIGIN: &str = "https://www.youtube.com";

/// 1.5 MiB byte-probe boundary (`AUTH_BOUNDARY_BYTES`) to catch YouTube CDN post-1.3 MiB 403 throttling
/// (e.g. `ANDROID_MUSIC` URLs without PO Token that pass 1.0 MiB but return 403 around 1.3–1.4 MiB).
pub const AUTH_BOUNDARY_BYTES: u64 = 1_572_864;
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
    WebRemix,
}

impl PlayerClientKind {
    /// Default fallback order: `VISIONOS` primary (direct Opus 48 kHz without PO Token),
    /// followed by `IOS` and `WEB_REMIX` (with cookie & `SAPISIDHASH` when signed in).
    pub const FALLBACK_CHAIN: [Self; 3] = [Self::VisionOs, Self::Ios, Self::WebRemix];

    /// Chain used when the user is signed in: authenticated clients first so Premium
    /// formats (`itag 141` / `774`) are preferred; anonymous `VisionOs` remains last resort.
    pub const AUTH_FALLBACK_CHAIN: [Self; 3] = [Self::Ios, Self::WebRemix, Self::VisionOs];

    /// Selects the client fallback chain for the given session state.
    pub fn chain_for(is_signed_in: bool) -> [Self; 3] {
        if is_signed_in {
            Self::AUTH_FALLBACK_CHAIN
        } else {
            Self::FALLBACK_CHAIN
        }
    }

    pub fn client_name(self) -> &'static str {
        match self {
            Self::VisionOs => "VISIONOS",
            Self::Ios => "IOS",
            Self::WebRemix => "WEB_REMIX",
        }
    }

    pub fn client_id(self) -> &'static str {
        match self {
            Self::VisionOs => "101",
            Self::Ios => "5",
            Self::WebRemix => "67",
        }
    }

    pub fn client_version(self) -> &'static str {
        match self {
            Self::VisionOs => "1.02",
            Self::Ios => "21.26.4",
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
            Self::WebRemix => WEB_USER_AGENT,
        }
    }

    /// Native clients MUST NOT send Origin/Referer to `googlevideo.com`.
    pub fn origin(self) -> Option<&'static str> {
        match self {
            Self::VisionOs | Self::Ios => None,
            Self::WebRemix => Some(MUSIC_ORIGIN),
        }
    }

    /// Origin string used when signing `SAPISIDHASH` for authenticated `/player` calls.
    pub fn auth_origin(self) -> &'static str {
        match self {
            Self::WebRemix => MUSIC_ORIGIN,
            Self::VisionOs | Self::Ios => YOUTUBE_ORIGIN,
        }
    }

    /// Whether this client forwards signed-in YouTube Music cookies & `SAPISIDHASH`.
    pub fn supports_auth(self) -> bool {
        matches!(self, Self::Ios | Self::WebRemix)
    }

    /// Endpoint URL for `/player`.
    pub fn player_endpoint(self) -> &'static str {
        match self {
            Self::WebRemix => "https://music.youtube.com/youtubei/v1/player?prettyPrint=false",
            Self::VisionOs | Self::Ios => {
                "https://www.youtube.com/youtubei/v1/player?prettyPrint=false"
            }
        }
    }

    /// Builds the `/player` JSON request body WITHOUT `adPlaybackContext` (forbidden per spec).
    pub fn build_player_body(
        self,
        video_id: &str,
        visitor_data: Option<&str>,
        auth: Option<&InnerTubeAuth>,
    ) -> Value {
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

        let mut user = json!({ "lockedSafetyMode": false });
        if self.supports_auth() {
            if let Some(dsid) = auth.and_then(|a| a.data_sync_id.as_deref()) {
                if !dsid.trim().is_empty() {
                    if let Some(obj) = user.as_object_mut() {
                        obj.insert("onBehalfOfUser".to_string(), json!(dsid));
                    }
                }
            }
        }

        let mut body = json!({
            "videoId": video_id,
            "contentCheckOk": true,
            "racyCheckOk": true,
            "context": {
                "client": client,
                "user": user,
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
    #[serde(default)]
    pub loudness_db: Option<f32>,
    pub client: PlayerClientKind,
    pub headers: HashMap<String, String>,
}

impl ResolvedInnerTubeStream {
    /// Formats the `StatsForNerds` telemetry source label showing both actual format and InnerTube client
    /// (e.g. `YouTube Music (Opus 48kHz · ANDROID_MUSIC)` or `YouTube Music (AAC 256kbps · IOS)`).
    pub fn telemetry_source_label(&self) -> String {
        let format_tag = if self.codec.eq_ignore_ascii_case("opus") {
            let hz = self.sample_rate_hz.unwrap_or(48_000);
            let khz = format!("{:.1}", hz as f32 / 1000.0);
            let khz_clean = khz.trim_end_matches(".0");
            format!("Opus {khz_clean}kHz")
        } else if self.codec.eq_ignore_ascii_case("aac") {
            if self.bitrate_kbps > 0 {
                format!("AAC {}kbps", self.bitrate_kbps)
            } else {
                "AAC".to_string()
            }
        } else if self.bitrate_kbps > 0 {
            format!("{} {}kbps", self.codec.to_uppercase(), self.bitrate_kbps)
        } else {
            self.codec.to_uppercase()
        };

        format!(
            "YouTube Music ({format_tag} · {})",
            self.client.client_name()
        )
    }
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

    /// Invalidates all cached stream URLs and temporary unplayable markers for a single `video_id`
    /// so the next resolution forces a fresh InnerTube `/player` + byte-probe lookup.
    pub fn invalidate_video(&self, video_id: &str) {
        let trimmed = video_id.trim();
        if trimmed.is_empty() {
            return;
        }
        let prefix = format!("{trimmed}#");
        let mut st = self.state.lock().expect("stream resolver mutex poisoned");
        st.url_cache
            .retain(|k, _| k != trimmed && !k.starts_with(&prefix));
        st.lru_order
            .retain(|k| k != trimmed && !k.starts_with(&prefix));
        st.unplayable.remove(trimmed);
    }

    /// Clears cached URLs, client exclusions, and unplayable verdicts when login state changes.
    pub fn on_session_changed(&self) {
        let mut st = self.state.lock().expect("stream resolver mutex poisoned");
        st.url_cache.clear();
        st.lru_order.clear();
        st.excluded_clients.clear();
        st.unplayable.clear();
    }

    /// Resolves and byte-probes a playable audio stream for `video_id` (anonymous).
    pub async fn resolve(
        &self,
        video_id: &str,
        visitor_data: Option<&str>,
    ) -> CoreResult<ResolvedInnerTubeStream> {
        self.resolve_with_auth(video_id, visitor_data, None).await
    }

    /// Resolves and byte-probes the highest-quality playable audio stream for `video_id`,
    /// forwarding YouTube Music cookies & `SAPISIDHASH` when signed in.
    pub async fn resolve_with_auth(
        &self,
        video_id: &str,
        visitor_data: Option<&str>,
        auth: Option<&InnerTubeAuth>,
    ) -> CoreResult<ResolvedInnerTubeStream> {
        self.resolve_with_preference(video_id, visitor_data, auth, false)
            .await
    }

    /// Resolves the highest-quality Symphonia-playable audio stream (`itag 141` AAC 256 kbps,
    /// `itag 774`/`251` Opus 48 kHz, or `itag 140` AAC 128 kbps fallback).
    pub async fn resolve_for_symphonia(
        &self,
        video_id: &str,
        visitor_data: Option<&str>,
        auth: Option<&InnerTubeAuth>,
    ) -> CoreResult<ResolvedInnerTubeStream> {
        self.resolve_with_preference(video_id, visitor_data, auth, false)
            .await
    }

    async fn resolve_with_preference(
        &self,
        video_id: &str,
        visitor_data: Option<&str>,
        auth: Option<&InnerTubeAuth>,
        prefer_mp4_aac: bool,
    ) -> CoreResult<ResolvedInnerTubeStream> {
        let video_id = video_id.trim();
        if video_id.is_empty() {
            return Err(CoreError::InvalidInput(
                "video_id cannot be empty".to_string(),
            ));
        }

        let is_signed_in = auth.is_some_and(|a| !a.cookie.trim().is_empty());
        let cache_key = match (prefer_mp4_aac, is_signed_in) {
            (true, true) => format!("{video_id}#mp4#auth"),
            (true, false) => format!("{video_id}#mp4"),
            (false, true) => format!("{video_id}#auth"),
            (false, false) => video_id.to_string(),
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

        for client in PlayerClientKind::chain_for(is_signed_in) {
            let excluded = {
                let mut st = self.state.lock().expect("stream resolver mutex poisoned");
                st.is_client_excluded(client)
            };
            if excluded {
                tracing::debug!(?client, video_id, "Skipping excluded InnerTube client");
                continue;
            }

            match self
                .try_client(client, video_id, visitor_data, auth, prefer_mp4_aac)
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
        auth: Option<&InnerTubeAuth>,
        prefer_mp4_aac: bool,
    ) -> Result<ResolvedInnerTubeStream, ClientAttemptError> {
        let body = client.build_player_body(video_id, visitor_data, auth);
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
        if client.supports_auth() {
            if let Some(auth) = auth.filter(|a| !a.cookie.trim().is_empty()) {
                req = req.header(COOKIE, &auth.cookie);
                if let Some(sig) = compute_sapisid_hash(
                    &auth.cookie,
                    client.auth_origin(),
                    Utc::now().timestamp(),
                ) {
                    req = req.header(AUTHORIZATION, sig);
                }
                req = req.header(
                    "X-Goog-AuthUser",
                    auth.auth_user.as_deref().unwrap_or("0"),
                );
                if let Some(page_id) = auth.page_id.as_deref().filter(|s| !s.trim().is_empty()) {
                    req = req.header("X-Goog-PageId", page_id);
                }
            }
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
    _client: PlayerClientKind,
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

    if status.eq_ignore_ascii_case("LOGIN_REQUIRED") {
        return Some(ClientAttemptError::SoftFailure(format!("{status}: {reason}")));
    }

    // Permanent unplayable conditions (geo-block, private, unavailable, premium-only)
    if lower.contains("private video")
        || lower.contains("not available in your country")
        || lower.contains("video unavailable")
        || lower.contains("music premium")
    {
        return Some(ClientAttemptError::PermanentUnplayable(reason));
    }

    Some(ClientAttemptError::SoftFailure(format!("{status}: {reason}")))
}

fn extract_loudness_db(payload: &Value, fmt: &Value) -> Option<f32> {
    fmt.get("loudnessDb")
        .and_then(Value::as_f64)
        .or_else(|| {
            payload
                .pointer("/playerConfig/audioConfig/loudnessDb")
                .and_then(Value::as_f64)
        })
        .map(|v| v as f32)
        .filter(|v| v.is_finite())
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
        let loudness_db = extract_loudness_db(payload, fmt);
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
                loudness_db,
                client,
                headers: client.media_headers(),
            },
        ));
    }

    candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    candidates.into_iter().next().map(|(_, _, s)| s)
}

/// Selects the highest-priority direct audio format from `streamingData.adaptiveFormats`.
/// Priority:
/// 1. `itag 141` (AAC 256 kbps — YouTube Music Premium)
/// 2. `itag 774` / `itag 251` (Opus 48 kHz highest quality)
/// 3. `itag 140` (AAC 128–130 kbps fallback)
/// 4. Lower Opus/audio tiers sorted by highest bitrate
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
        let lower_mime = mime_type.to_ascii_lowercase();
        if !lower_mime.starts_with("audio/") {
            continue;
        }

        let itag = fmt.get("itag").and_then(Value::as_u64).unwrap_or(0) as u32;
        let bitrate_bps = fmt.get("bitrate").and_then(Value::as_u64).unwrap_or(0) as u32;
        let bitrate_kbps = bitrate_bps / 1000;
        let mut sample_rate_hz = fmt
            .get("audioSampleRate")
            .and_then(|v| {
                v.as_str()
                    .and_then(|s| s.parse::<u32>().ok())
                    .or_else(|| v.as_u64().map(|n| n as u32))
            });
        let content_length = fmt
            .get("contentLength")
            .and_then(|v| {
                v.as_str()
                    .and_then(|s| s.parse::<u64>().ok())
                    .or_else(|| v.as_u64())
            });

        let codec = if lower_mime.contains("opus") || matches!(itag, 774 | 251 | 250 | 249) {
            if sample_rate_hz.is_none() {
                sample_rate_hz = Some(48_000);
            }
            "opus".to_string()
        } else if lower_mime.contains("mp4a")
            || lower_mime.starts_with("audio/mp4")
            || matches!(itag, 139..=141)
        {
            "aac".to_string()
        } else {
            "audio".to_string()
        };

        let rank = match itag {
            141 => 100, // YouTube Music Premium AAC 256 kbps
            774 => 95,  // YouTube Music Premium Opus 48 kHz (~256 kbps)
            251 => 90,  // Standard Opus 48 kHz (~160 kbps)
            140 => 70,  // AAC/MP4 ~128-130 kbps fallback
            250 => 60,  // Opus ~70 kbps
            249 => 50,  // Opus ~50 kbps
            _ => 40,
        };

        let loudness_db = extract_loudness_db(payload, fmt);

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
                loudness_db,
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
    fn test_chain_selection_auth_vs_anonymous() {
        assert_eq!(
            PlayerClientKind::chain_for(true),
            [
                PlayerClientKind::Ios,
                PlayerClientKind::WebRemix,
                PlayerClientKind::VisionOs
            ]
        );
        assert_eq!(
            PlayerClientKind::chain_for(false),
            [
                PlayerClientKind::VisionOs,
                PlayerClientKind::Ios,
                PlayerClientKind::WebRemix
            ]
        );
    }

    #[test]
    fn test_client_specific_rejections_are_soft() {
        let login = serde_json::json!({"playabilityStatus": {"status": "LOGIN_REQUIRED", "reason": "Sign in"}});
        for client in PlayerClientKind::AUTH_FALLBACK_CHAIN {
            assert!(matches!(
                check_playability_status(&login, client),
                Some(ClientAttemptError::SoftFailure(_))
            ));
        }
        // signatureCipher-only formats (no direct url) yield no candidate -> soft failure upstream.
        let cipher = serde_json::json!({"streamingData": {"adaptiveFormats": [
            {"itag": 141, "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "signatureCipher": "s=abc&url=x"}
        ]}});
        assert!(select_best_audio_format(&cipher, "v", PlayerClientKind::Ios).is_none());
    }

    #[test]
    fn test_player_body_never_contains_ad_playback_context() {
        let auth = InnerTubeAuth {
            cookie: "SAPISID=test_sapisid".to_string(),
            data_sync_id: Some("sync123".to_string()),
            page_id: None,
            auth_user: Some("0".to_string()),
        };
        assert_eq!(
            PlayerClientKind::FALLBACK_CHAIN,
            [
                PlayerClientKind::VisionOs,
                PlayerClientKind::Ios,
                PlayerClientKind::WebRemix,
            ]
        );
        for client in PlayerClientKind::FALLBACK_CHAIN {
            let body = client.build_player_body("dQw4w9WgXcQ", Some("CgtTestVisitor"), Some(&auth));
            let raw = serde_json::to_string(&body).unwrap();
            assert!(
                !raw.contains("adPlaybackContext"),
                "{client:?} body must never include adPlaybackContext"
            );
            assert_eq!(body["videoId"], "dQw4w9WgXcQ");
            assert_eq!(body["contentCheckOk"], true);
            assert_eq!(body["racyCheckOk"], true);
            if client.supports_auth() {
                assert_eq!(body["context"]["user"]["onBehalfOfUser"], "sync123");
            }
        }
    }

    #[test]
    fn test_probe_range_uses_1mib_boundary_for_large_streams() {
        assert_eq!(compute_probe_range(Some(5_000_000)), "bytes=1572864-1589247");
        assert_eq!(compute_probe_range(Some(500_000)), "bytes=0-16383");
        assert_eq!(compute_probe_range(None), "bytes=0-16383");
    }

    #[test]
    fn test_select_best_audio_format_priority_order_141_774_251_140() {
        // 1. Premium AAC 256 kbps (itag 141) beats Opus 774/251 and AAC 140
        let payload_with_141 = json!({
            "streamingData": {
                "adaptiveFormats": [
                    {
                        "itag": 140,
                        "url": "https://rr1.googlevideo.com/aac140",
                        "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                        "bitrate": 130000,
                        "audioSampleRate": "44100",
                        "contentLength": "3000000"
                    },
                    {
                        "itag": 251,
                        "url": "https://rr1.googlevideo.com/opus251",
                        "mimeType": "audio/webm; codecs=\"opus\"",
                        "bitrate": 160000,
                        "audioSampleRate": "48000",
                        "contentLength": "3500000"
                    },
                    {
                        "itag": 774,
                        "url": "https://rr1.googlevideo.com/opus774",
                        "mimeType": "audio/webm; codecs=\"opus\"",
                        "bitrate": 256000,
                        "audioSampleRate": "48000",
                        "contentLength": "5000000"
                    },
                    {
                        "itag": 141,
                        "url": "https://rr1.googlevideo.com/aac141",
                        "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                        "bitrate": 256000,
                        "audioSampleRate": "44100",
                        "contentLength": "5100000"
                    }
                ]
            }
        });
        let selected_141 = select_best_audio_format(
            &payload_with_141,
            "vid123",
            PlayerClientKind::Ios,
        )
        .unwrap();
        assert_eq!(selected_141.itag, 141);
        assert_eq!(selected_141.codec, "aac");
        assert_eq!(selected_141.bitrate_kbps, 256);
        assert_eq!(
            selected_141.telemetry_source_label(),
            "YouTube Music (AAC 256kbps · IOS)"
        );

        // 2. Without 141, Premium Opus 774 beats Opus 251 and AAC 140
        let payload_with_774 = json!({
            "streamingData": {
                "adaptiveFormats": [
                    {
                        "itag": 140,
                        "url": "https://rr1.googlevideo.com/aac140",
                        "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                        "bitrate": 130000,
                        "audioSampleRate": "44100"
                    },
                    {
                        "itag": 251,
                        "url": "https://rr1.googlevideo.com/opus251",
                        "mimeType": "audio/webm; codecs=\"opus\"",
                        "bitrate": 160000,
                        "audioSampleRate": "48000"
                    },
                    {
                        "itag": 774,
                        "url": "https://rr1.googlevideo.com/opus774",
                        "mimeType": "audio/webm; codecs=\"opus\"",
                        "bitrate": 256000,
                        "audioSampleRate": "48000"
                    }
                ]
            }
        });
        let selected_774 =
            select_best_audio_format(&payload_with_774, "vid123", PlayerClientKind::VisionOs)
                .unwrap();
        assert_eq!(selected_774.itag, 774);
        assert_eq!(selected_774.codec, "opus");
        assert_eq!(selected_774.sample_rate_hz, Some(48000));
        assert_eq!(
            selected_774.telemetry_source_label(),
            "YouTube Music (Opus 48kHz · VISIONOS)"
        );

        // 3. Standard anonymous case: Opus 251 beats AAC 140
        let payload_with_251 = json!({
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
            select_best_audio_format(&payload_with_251, "vid123", PlayerClientKind::Ios).unwrap();
        assert_eq!(selected.itag, 251);
        assert_eq!(selected.codec, "opus");
        assert_eq!(selected.sample_rate_hz, Some(48000));
        assert_eq!(selected.content_length, Some(3_500_000));
        assert!(!selected.headers.contains_key("Origin"));
        assert_eq!(
            selected.telemetry_source_label(),
            "YouTube Music (Opus 48kHz · IOS)"
        );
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
                    loudness_db: None,
                    client: PlayerClientKind::VisionOs,
                    headers: HashMap::new(),
                },
            );
        }
        assert_eq!(st.url_cache.len(), URL_CACHE_CAPACITY);
        assert!(st.get_cached("v0").is_none());
        assert!(st.get_cached(&format!("v{}", URL_CACHE_CAPACITY + 4)).is_some());
    }

    #[test]
    fn test_select_best_audio_format_extracts_loudness_db() {
        let payload = json!({
            "playerConfig": {
                "audioConfig": {
                    "loudnessDb": 3.45
                }
            },
            "streamingData": {
                "adaptiveFormats": [
                    {
                        "itag": 251,
                        "url": "https://example.com/audio.webm",
                        "mimeType": "audio/webm; codecs=\"opus\"",
                        "bitrate": 160000,
                        "audioSampleRate": "48000"
                    }
                ]
            }
        });
        let stream =
            select_best_audio_format(&payload, "vid1", PlayerClientKind::VisionOs).unwrap();
        assert!((stream.loudness_db.unwrap() - 3.45).abs() < 1e-4);
    }

    #[test]
    fn test_stream_resolver_invalidate_video_removes_all_variants() {
        let resolver = StreamResolver::new().unwrap();
        let make_stream = |vid: &str| ResolvedInnerTubeStream {
            video_id: vid.to_string(),
            url: format!("https://example.com/{vid}"),
            itag: 251,
            mime_type: "audio/webm".to_string(),
            codec: "opus".to_string(),
            bitrate_kbps: 160,
            sample_rate_hz: Some(48000),
            content_length: Some(3_000_000),
            loudness_db: None,
            client: PlayerClientKind::VisionOs,
            headers: HashMap::new(),
        };

        {
            let mut st = resolver.state.lock().unwrap();
            st.insert_cached("abc123".to_string(), make_stream("abc123"));
            st.insert_cached("abc123#auth".to_string(), make_stream("abc123"));
            st.insert_cached("abc123#mp4#auth".to_string(), make_stream("abc123"));
            st.insert_cached("other99".to_string(), make_stream("other99"));
            st.mark_unplayable("abc123".to_string(), "temporary".to_string());
        }

        resolver.invalidate_video("abc123");

        let mut st = resolver.state.lock().unwrap();
        assert!(st.get_cached("abc123").is_none());
        assert!(st.get_cached("abc123#auth").is_none());
        assert!(st.get_cached("abc123#mp4#auth").is_none());
        assert!(st.check_unplayable("abc123").is_none());
        assert!(st.get_cached("other99").is_some());
    }
}
