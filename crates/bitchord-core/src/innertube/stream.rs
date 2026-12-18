use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use chrono::Utc;
use reqwest::header::{
    HeaderMap, HeaderValue, AUTHORIZATION, COOKIE, ORIGIN, RANGE, REFERER, USER_AGENT,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{CoreError, CoreResult};
use crate::innertube::cipher::{
    extract_visitor_data, is_allowed_media_url, parse_signature_cipher, query_param,
    set_query_param, CipherSolver, PLAYER_JS_ALLOWED_HOSTS,
};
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
    /// Anonymous fallback order: `VISIONOS` primary (direct Opus 48 kHz without PO Token),
    /// then `WEB_REMIX` (deciphered `signatureCipher`). `IOS` returns no deliverable formats.
    pub const FALLBACK_CHAIN: [Self; 2] = [Self::VisionOs, Self::WebRemix];

    /// Signed-in chain: `WEB_REMIX` first so Premium formats (`itag 141` / `774`) are preferred;
    /// `VISIONOS` is the reliable self-healing fallback.
    pub const AUTH_FALLBACK_CHAIN: [Self; 2] = [Self::WebRemix, Self::VisionOs];

    /// Selects the client fallback chain for the given session state.
    pub fn chain_for(is_signed_in: bool) -> [Self; 2] {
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
        self.build_player_body_with_sts(video_id, visitor_data, auth, None)
    }

    /// Same as [`Self::build_player_body`], adding `signatureTimestamp` (`sts`) for `WEB_REMIX`.
    pub fn build_player_body_with_sts(
        self,
        video_id: &str,
        visitor_data: Option<&str>,
        auth: Option<&InnerTubeAuth>,
        sts: Option<u32>,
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
            let mut cpc = json!({
                "html5Preference": "HTML5_PREF_WANTS",
                "referer": format!("{MUSIC_ORIGIN}/watch?v={video_id}")
            });
            if let (Some(sts), Some(obj)) = (sts, cpc.as_object_mut()) {
                obj.insert("signatureTimestamp".to_string(), json!(sts));
            }
            if let Some(obj) = body.as_object_mut() {
                obj.insert(
                    "playbackContext".to_string(),
                    json!({ "contentPlaybackContext": cpc }),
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
#[derive(Clone, Serialize, Deserialize)]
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

impl fmt::Debug for ResolvedInnerTubeStream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let url_host = url::Url::parse(&self.url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string));
        let mut header_keys: Vec<&str> = self.headers.keys().map(String::as_str).collect();
        header_keys.sort_unstable();
        f.debug_struct("ResolvedInnerTubeStream")
            .field("video_id", &self.video_id)
            .field("url", &"[REDACTED]")
            .field("url_host", &url_host)
            .field("itag", &self.itag)
            .field("mime_type", &self.mime_type)
            .field("codec", &self.codec)
            .field("bitrate_kbps", &self.bitrate_kbps)
            .field("sample_rate_hz", &self.sample_rate_hz)
            .field("content_length", &self.content_length)
            .field("loudness_db", &self.loudness_db)
            .field("client", &self.client)
            .field("header_keys", &header_keys)
            .finish()
    }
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

/// Input passed to an external browser-backed `WEB_REMIX` solver (e.g. hidden WebView2).
#[derive(Clone)]
pub struct WebRemixSolveRequest {
    pub video_id: String,
    pub visitor_data: Option<String>,
    pub player_js_url: String,
    pub player_js_body: String,
    pub raw_n_params: Vec<String>,
    pub raw_s_params: Vec<String>,
}

impl std::fmt::Debug for WebRemixSolveRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WebRemixSolveRequest")
            .field("video_id", &self.video_id)
            .field("has_visitor_data", &self.visitor_data.as_ref().is_some_and(|v| !v.is_empty()))
            .field("player_js_url", &self.player_js_url)
            .field("player_js_len", &self.player_js_body.len())
            .field("raw_n_count", &self.raw_n_params.len())
            .field("raw_s_count", &self.raw_s_params.len())
            .finish()
    }
}

/// Output returned by an external `WEB_REMIX` solver.
#[derive(Clone, Default)]
pub struct WebRemixSolveResult {
    pub solved_n: HashMap<String, String>,
    pub solved_s: HashMap<String, String>,
    pub po_token: Option<String>,
}

impl std::fmt::Debug for WebRemixSolveResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WebRemixSolveResult")
            .field("solved_n_count", &self.solved_n.len())
            .field("solved_s_count", &self.solved_s.len())
            .field("has_po_token", &self.po_token.as_ref().is_some_and(|t| !t.is_empty()))
            .finish()
    }
}

/// Pure-Rust async trait for solving VM-obfuscated `WEB_REMIX` ciphers (`n` / `sig`) and minting
/// BotGuard PO tokens without coupling `bitchord-core` to any GUI or WebView crate.
pub trait WebRemixSolver: Send + Sync {
    fn solve<'a>(
        &'a self,
        req: WebRemixSolveRequest,
    ) -> Pin<Box<dyn Future<Output = CoreResult<WebRemixSolveResult>> + Send + 'a>>;

    /// Called on logout, account switch, or shutdown to release hidden WebView2 memory immediately.
    fn shutdown(&self);
}

/// Per-session YouTube Music Premium entitlement status inferred from `WEB_REMIX` `/player`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PremiumTierStatus {
    #[default]
    Unknown,
    Premium,
    Standard,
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
    /// `visitorData` bootstrapped from the YouTube Music home page when the caller has none.
    bootstrap_visitor: Option<String>,
    /// Detected Premium tier for the active signed-in session (reset on `on_session_changed`).
    premium_tier: PremiumTierStatus,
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

    fn is_client_skipped_by_tier(&self, client: PlayerClientKind, is_signed_in: bool) -> bool {
        client == PlayerClientKind::WebRemix
            && is_signed_in
            && self.premium_tier == PremiumTierStatus::Standard
    }

    fn is_client_eligible(&mut self, client: PlayerClientKind, is_signed_in: bool) -> bool {
        !self.is_client_skipped_by_tier(client, is_signed_in) && !self.is_client_excluded(client)
    }

    fn ensure_fallback_eligible(&mut self, chain: &[PlayerClientKind], is_signed_in: bool) -> bool {
        if chain
            .iter()
            .all(|&c| !self.is_client_eligible(c, is_signed_in))
        {
            return self
                .excluded_clients
                .remove(&PlayerClientKind::VisionOs)
                .is_some();
        }
        false
    }

    fn exclude_client_if_not_last_fallback(
        &mut self,
        client: PlayerClientKind,
        chain: &[PlayerClientKind],
        is_signed_in: bool,
    ) -> bool {
        if client == PlayerClientKind::VisionOs {
            let has_other_eligible = chain
                .iter()
                .copied()
                .any(|c| c != client && self.is_client_eligible(c, is_signed_in));
            if !has_other_eligible {
                return false;
            }
        }
        self.exclude_client(client);
        true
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

const MAX_STREAM_REDIRECTS: usize = 5;

pub(crate) fn is_allowed_stream_redirect_target(url: &url::Url) -> bool {
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    if PLAYER_JS_ALLOWED_HOSTS.contains(&host) && url.port().is_none() {
        return true;
    }
    host == "googlevideo.com"
        || host
            .strip_suffix(".googlevideo.com")
            .is_some_and(|sub| !sub.is_empty())
}

fn stream_redirect_policy() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() > MAX_STREAM_REDIRECTS {
            return attempt.error("too many redirects");
        }
        if is_allowed_stream_redirect_target(attempt.url()) {
            attempt.follow()
        } else {
            attempt.error("disallowed stream redirect target")
        }
    })
}

/// Resolves YouTube Music audio streams via client fallback chain + 1.5 MiB byte probe + TTL caches.
pub struct StreamResolver {
    http: reqwest::Client,
    probe_http: reqwest::Client,
    state: Mutex<ResolverState>,
    cipher: CipherSolver,
    solver: RwLock<Option<Arc<dyn WebRemixSolver>>>,
}

impl StreamResolver {
    pub fn new() -> CoreResult<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(12))
            .redirect(stream_redirect_policy())
            .build()?;
        let probe_http = reqwest::Client::builder()
            .timeout(Duration::from_secs(PROBE_TIMEOUT_SECS))
            .redirect(stream_redirect_policy())
            .build()?;
        let cipher = CipherSolver::new(http.clone());
        Ok(Self {
            http,
            probe_http,
            state: Mutex::new(ResolverState::default()),
            cipher,
            solver: RwLock::new(None),
        })
    }

    /// Injects (or clears) the optional browser-backed `WEB_REMIX` solver.
    pub fn set_web_remix_solver(&self, solver: Option<Arc<dyn WebRemixSolver>>) {
        let previous = {
            let mut guard = self.solver.write().expect("web_remix solver lock poisoned");
            std::mem::replace(&mut *guard, solver)
        };
        if let Some(old) = previous {
            old.shutdown();
        }
    }

    /// Shuts down the active `WEB_REMIX` solver (if any) without removing it.
    pub fn shutdown_solver(&self) {
        if let Some(solver) = self.get_solver() {
            solver.shutdown();
        }
    }

    /// Returns the detected Premium tier status for the current session.
    pub fn premium_tier_status(&self) -> PremiumTierStatus {
        self.state
            .lock()
            .expect("stream resolver mutex poisoned")
            .premium_tier
    }

    fn get_solver(&self) -> Option<Arc<dyn WebRemixSolver>> {
        self.solver
            .read()
            .expect("web_remix solver lock poisoned")
            .clone()
    }

    fn record_web_remix_tier(&self, video_id: &str, has_premium: bool, has_any_audio: bool) {
        let mut st = self.state.lock().expect("stream resolver mutex poisoned");
        let prev = st.premium_tier;
        if has_premium {
            if prev != PremiumTierStatus::Premium {
                st.premium_tier = PremiumTierStatus::Premium;
                tracing::info!(
                    video_id,
                    previous = ?prev,
                    "Detected YouTube Music Premium account (itag 141/774 present)"
                );
            }
        } else if has_any_audio && prev == PremiumTierStatus::Unknown {
            st.premium_tier = PremiumTierStatus::Standard;
            tracing::info!(
                video_id,
                "Detected non-Premium YouTube Music account (no itag 141/774); skipping WEB_REMIX for this session"
            );
        }
    }

    /// Player-script cipher solver (signature + `n` transform).
    pub fn cipher(&self) -> &CipherSolver {
        &self.cipher
    }

    /// Returns bootstrapped `visitorData` (cached), fetching it directly from the YouTube Music
    /// home page when missing or when `force` is set without loading or parsing `base.js`.
    async fn ensure_visitor_data(&self, force: bool) -> Option<String> {
        if !force {
            let st = self.state.lock().expect("stream resolver mutex poisoned");
            if let Some(vd) = st.bootstrap_visitor.clone() {
                return Some(vd);
            }
        }
        let url = format!("{MUSIC_ORIGIN}/");
        let resp = match self
            .http
            .get(&url)
            .header(USER_AGENT, WEB_USER_AGENT)
            .header("Accept-Language", "en-US,en;q=0.9")
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                tracing::debug!(error = %e.without_url(), "Failed to fetch YouTube Music page for visitorData");
                return None;
            }
        };
        let status = resp.status();
        if !status.is_success() {
            tracing::debug!(status = status.as_u16(), "YouTube Music page returned non-success for visitorData");
            return None;
        }
        let html = match resp.text().await {
            Ok(body) => body,
            Err(e) => {
                tracing::debug!(error = %e.without_url(), "Failed to read YouTube Music page body for visitorData");
                return None;
            }
        };
        let vd = extract_visitor_data(&html);
        if let Some(v) = &vd {
            let mut st = self.state.lock().expect("stream resolver mutex poisoned");
            st.bootstrap_visitor = Some(v.clone());
        }
        vd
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

    /// Clears cached URLs, client exclusions, Premium tier status, visitor bootstrap, and unplayable verdicts when login state changes.
    pub fn on_session_changed(&self) {
        {
            let mut st = self.state.lock().expect("stream resolver mutex poisoned");
            st.url_cache.clear();
            st.lru_order.clear();
            st.excluded_clients.clear();
            st.unplayable.clear();
            st.bootstrap_visitor = None;
            st.premium_tier = PremiumTierStatus::Unknown;
        }
        self.shutdown_solver();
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

        // Bootstrap visitorData automatically when the caller has none.
        let mut vd: Option<String> = visitor_data
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string);
        if vd.is_none() {
            vd = self.ensure_visitor_data(false).await;
        }

        self.resolve_chain_with(video_id, cache_key, is_signed_in, vd, |client, attempt_vd| {
            Box::pin(async move {
                self.try_client(
                    client,
                    video_id,
                    attempt_vd.as_deref(),
                    auth,
                    prefer_mp4_aac,
                )
                .await
            })
        })
        .await
    }

    async fn resolve_chain_with<'a, F>(
        &'a self,
        video_id: &'a str,
        cache_key: String,
        is_signed_in: bool,
        mut vd: Option<String>,
        mut attempt: F,
    ) -> CoreResult<ResolvedInnerTubeStream>
    where
        F: FnMut(
            PlayerClientKind,
            Option<String>,
        ) -> Pin<
            Box<dyn Future<Output = Result<ResolvedInnerTubeStream, ClientAttemptError>> + Send + 'a>,
        >,
    {
        let mut last_error: Option<String> = None;
        let mut vd_refreshed = false;
        let chain = PlayerClientKind::chain_for(is_signed_in);

        let cleared_fallback = {
            let mut st = self.state.lock().expect("stream resolver mutex poisoned");
            st.ensure_fallback_eligible(&chain, is_signed_in)
        };
        if cleared_fallback {
            tracing::warn!(
                video_id,
                is_signed_in,
                "All InnerTube stream clients were excluded; clearing VISIONOS fallback to prevent lockout"
            );
        }

        for client in chain {
            let (skipped_by_tier, excluded) = {
                let mut st = self.state.lock().expect("stream resolver mutex poisoned");
                (
                    st.is_client_skipped_by_tier(client, is_signed_in),
                    st.is_client_excluded(client),
                )
            };
            if skipped_by_tier {
                tracing::debug!(
                    video_id,
                    "Skipping WEB_REMIX for non-Premium YouTube Music session"
                );
                continue;
            }
            if excluded {
                tracing::debug!(?client, video_id, "Skipping excluded InnerTube client");
                continue;
            }

            let mut result = attempt(client, vd.clone()).await;
            // Cold start: VisionOs may answer LOGIN_REQUIRED without a fresh visitorData.
            if client == PlayerClientKind::VisionOs
                && !vd_refreshed
                && matches!(&result, Err(ClientAttemptError::SoftFailure(r)) if r.starts_with("LOGIN_REQUIRED"))
            {
                vd_refreshed = true;
                if let Some(fresh) = self.ensure_visitor_data(true).await {
                    vd = Some(fresh);
                    result = attempt(client, vd.clone()).await;
                }
            }

            match result {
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
                Err(ClientAttemptError::ExcludeClient(reason))
                | Err(ClientAttemptError::StaleCipher(reason)) => {
                    let excluded_now = {
                        let mut st = self.state.lock().expect("stream resolver mutex poisoned");
                        st.exclude_client_if_not_last_fallback(client, &chain, is_signed_in)
                    };
                    if excluded_now {
                        tracing::warn!(?client, video_id, %reason, "Excluding InnerTube client for 10 min");
                    } else {
                        tracing::debug!(
                            ?client,
                            video_id,
                            %reason,
                            "Final fallback client failed; treating as soft failure to avoid lockout"
                        );
                    }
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

    /// Runs one client attempt. `WEB_REMIX` self-heals: on a decipher / byte-probe failure the
    /// cached `base.js` is invalidated once and the attempt repeated; a second failure excludes
    /// the client (10 min cooldown) so playback falls back to `VISIONOS`.
    async fn try_client(
        &self,
        client: PlayerClientKind,
        video_id: &str,
        visitor_data: Option<&str>,
        auth: Option<&InnerTubeAuth>,
        prefer_mp4_aac: bool,
    ) -> Result<ResolvedInnerTubeStream, ClientAttemptError> {
        if client != PlayerClientKind::WebRemix {
            return self
                .try_client_once(client, video_id, visitor_data, auth, prefer_mp4_aac, None)
                .await;
        }
        let mut refreshed = false;
        loop {
            let sts = self.cipher.signature_timestamp().await;
            match self
                .try_client_once(client, video_id, visitor_data, auth, prefer_mp4_aac, sts)
                .await
            {
                Err(ClientAttemptError::StaleCipher(reason)) => {
                    if refreshed {
                        return Err(ClientAttemptError::ExcludeClient(reason));
                    }
                    refreshed = true;
                    tracing::warn!(video_id, %reason, "WEB_REMIX decipher/probe failed; refreshing base.js");
                    self.cipher.invalidate();
                }
                other => return other,
            }
        }
    }

    async fn try_client_once(
        &self,
        client: PlayerClientKind,
        video_id: &str,
        visitor_data: Option<&str>,
        auth: Option<&InnerTubeAuth>,
        prefer_mp4_aac: bool,
        sts: Option<u32>,
    ) -> Result<ResolvedInnerTubeStream, ClientAttemptError> {
        let body = client.build_player_body_with_sts(video_id, visitor_data, auth, sts);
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
            .map_err(|e| ClientAttemptError::SoftFailure(e.without_url().to_string()))?;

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
            .map_err(|e| ClientAttemptError::SoftFailure(e.without_url().to_string()))?;

        if let Some(err) = check_playability_status(&payload, client) {
            return Err(err);
        }

        if client == PlayerClientKind::WebRemix {
            let is_signed_in = auth.is_some_and(|a| !a.cookie.trim().is_empty());
            if is_signed_in {
                let has_premium = has_premium_audio_format(&payload);
                let has_any_audio = has_any_audio_format(&payload);
                self.record_web_remix_tier(video_id, has_premium, has_any_audio);
                if !has_premium {
                    return Err(ClientAttemptError::SoftFailure(
                        "no premium audio format".to_string(),
                    ));
                }
                if let Some(solver) = self.get_solver() {
                    let candidates =
                        select_premium_audio_candidates(&payload, video_id, client);
                    if candidates.is_empty() {
                        return Err(ClientAttemptError::SoftFailure(
                            "no premium audio candidate".to_string(),
                        ));
                    }
                    return self
                        .resolve_web_remix_with_solver(
                            video_id,
                            visitor_data,
                            candidates,
                            solver,
                        )
                        .await;
                }
            }

            let (stream, cipher) = select_best_audio_candidate(&payload, video_id, client, true)
                .ok_or_else(|| ClientAttemptError::SoftFailure("no audio format".to_string()))?;
            let first_itag = stream.itag;
            let first = self.web_remix_attempt(stream, cipher).await;
            let first_err = match first {
                Ok(s) => return Ok(s),
                Err(e) => e,
            };
            // Step down: itag 141 (AAC 304 kbps) failed -> try itag 774 (Opus 290 kbps) before
            // the caller excludes WEB_REMIX.
            if first_itag == 141 {
                let mut reduced = payload.clone();
                if let Some(fmts) = reduced
                    .pointer_mut("/streamingData/adaptiveFormats")
                    .and_then(Value::as_array_mut)
                {
                    fmts.retain(|f| f.get("itag").and_then(Value::as_u64) != Some(141));
                }
                if let Some((s774, c774)) =
                    select_best_audio_candidate(&reduced, video_id, client, true)
                        .filter(|(s, _)| s.itag == 774)
                {
                    tracing::warn!(video_id, "WEB_REMIX itag 141 failed; trying itag 774");
                    if let Ok(s) = self.web_remix_attempt(s774, c774).await {
                        return Ok(s);
                    }
                }
            }
            return Err(first_err);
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

    /// Solves `WEB_REMIX` Premium candidates (`itag 141`, then `itag 774`) using pure-Rust
    /// `cipher.rs` where possible, delegating unresolved `n`/`s` and PO token minting to the
    /// injected `WebRemixSolver`, then validating each candidate with the 1.5 MiB byte probe.
    async fn resolve_web_remix_with_solver(
        &self,
        video_id: &str,
        visitor_data: Option<&str>,
        candidates: Vec<(ResolvedInnerTubeStream, Option<String>)>,
        solver: Arc<dyn WebRemixSolver>,
    ) -> Result<ResolvedInnerTubeStream, ClientAttemptError> {
        let script = self
            .cipher
            .player(false)
            .await
            .map_err(|e| ClientAttemptError::StaleCipher(format!("player script: {e}")))?;

        struct PreparedCandidate {
            stream: ResolvedInnerTubeStream,
            base_url: String,
            sp: String,
            raw_s: Option<String>,
            pre_solved_sig: Option<String>,
            raw_n: Option<String>,
        }

        let mut prepared = Vec::with_capacity(candidates.len());
        let mut raw_n_params = Vec::new();
        let mut seen_n = HashSet::new();
        let mut raw_s_params = Vec::new();
        let mut seen_s = HashSet::new();

        for (stream, cipher_opt) in candidates {
            let (base_url, sp, raw_s) = match cipher_opt {
                Some(raw) => match parse_signature_cipher(&raw) {
                    Ok(p) => (p.url, p.sp, p.s),
                    Err(e) => {
                        tracing::warn!(video_id, itag = stream.itag, error = %e, "Invalid signatureCipher");
                        continue;
                    }
                },
                None => {
                    if !is_allowed_media_url(&stream.url) {
                        tracing::warn!(video_id, itag = stream.itag, "Rejected untrusted direct media URL");
                        continue;
                    }
                    (stream.url.clone(), "sig".to_string(), None)
                }
            };

            let pre_solved_sig = match raw_s.as_deref() {
                Some(s) => match self.cipher.solve_sig(&script, s).await {
                    Ok(sig) => Some(sig),
                    Err(_) => {
                        if seen_s.insert(s.to_string()) {
                            raw_s_params.push(s.to_string());
                        }
                        None
                    }
                },
                None => None,
            };

            let raw_n = query_param(&base_url, "n");
            if let Some(ref n) = raw_n {
                if self.cipher.get_cached_n(n).is_none() {
                    let (_, status) = self.cipher.transform_n_with_status(&script, &base_url).await;
                    if status != "ok" && seen_n.insert(n.clone()) {
                        raw_n_params.push(n.clone());
                    }
                }
            }

            prepared.push(PreparedCandidate {
                stream,
                base_url,
                sp,
                raw_s,
                pre_solved_sig,
                raw_n,
            });
        }

        if prepared.is_empty() {
            return Err(ClientAttemptError::StaleCipher(
                "no valid WEB_REMIX signatureCipher candidates".to_string(),
            ));
        }

        let req = WebRemixSolveRequest {
            video_id: video_id.to_string(),
            visitor_data: visitor_data.map(str::to_string),
            player_js_url: script.player_url.clone(),
            player_js_body: script.js_body.clone(),
            raw_n_params,
            raw_s_params,
        };

        let res = match solver.solve(req).await {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!(
                    video_id,
                    error = %e,
                    "WebRemixSolver failed; putting WEB_REMIX in cooldown"
                );
                return Err(ClientAttemptError::ExcludeClient(format!(
                    "solver failed: {e}"
                )));
            }
        };

        for (raw, solved) in &res.solved_n {
            self.cipher.cache_solved_n(raw.clone(), solved.clone());
        }

        let po_token = res
            .po_token
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty());

        let mut last_reason = "WEB_REMIX Premium probe failed".to_string();
        for mut item in prepared {
            let solved_sig = item.pre_solved_sig.as_deref().or_else(|| {
                item.raw_s
                    .as_deref()
                    .and_then(|s| res.solved_s.get(s).map(String::as_str))
            });
            if item.raw_s.is_some() && solved_sig.is_none() {
                last_reason = format!("missing solved signature for itag {}", item.stream.itag);
                continue;
            }

            let solved_n = item.raw_n.as_deref().and_then(|n| {
                res.solved_n
                    .get(n)
                    .cloned()
                    .or_else(|| self.cipher.get_cached_n(n))
            });

            let Some(solved_url) = apply_solved_params(
                &item.base_url,
                &item.sp,
                solved_sig,
                solved_n.as_deref(),
                po_token,
            ) else {
                last_reason = format!("disallowed media url for itag {}", item.stream.itag);
                continue;
            };
            item.stream.url = solved_url;

            match self.byte_probe(&item.stream).await {
                Ok(()) => {
                    tracing::info!(
                        video_id,
                        itag = item.stream.itag,
                        codec = %item.stream.codec,
                        bitrate_kbps = item.stream.bitrate_kbps,
                        "Resolved WEB_REMIX Premium audio stream"
                    );
                    return Ok(item.stream);
                }
                Err(ClientAttemptError::PermanentUnplayable(r)) => {
                    return Err(ClientAttemptError::PermanentUnplayable(r));
                }
                Err(
                    ClientAttemptError::ExcludeClient(r)
                    | ClientAttemptError::SoftFailure(r)
                    | ClientAttemptError::StaleCipher(r),
                ) => {
                    tracing::warn!(
                        video_id,
                        itag = item.stream.itag,
                        reason = %r,
                        "WEB_REMIX Premium byte probe failed"
                    );
                    last_reason = r;
                }
            }
        }

        Err(ClientAttemptError::StaleCipher(last_reason))
    }

    /// Executes the 1 MiB boundary byte probe (`Range` request, 6s timeout).
    /// Deciphers (when needed), solves `n`, and byte-probes one `WEB_REMIX` candidate.
    async fn web_remix_attempt(
        &self,
        mut stream: ResolvedInnerTubeStream,
        cipher: Option<String>,
    ) -> Result<ResolvedInnerTubeStream, ClientAttemptError> {
        let url = match cipher {
            Some(c) => self
                .cipher
                .decipher(&c)
                .await
                .map_err(|e| ClientAttemptError::StaleCipher(format!("decipher: {e}")))?,
            None => match self.cipher.player(false).await {
                Ok(script) => self.cipher.transform_n(&script, &stream.url).await,
                Err(_) => stream.url.clone(),
            },
        };
        stream.url = url;
        self.byte_probe(&stream).await.map_err(|e| match e {
            ClientAttemptError::PermanentUnplayable(r) => ClientAttemptError::PermanentUnplayable(r),
            ClientAttemptError::ExcludeClient(r)
            | ClientAttemptError::SoftFailure(r)
            | ClientAttemptError::StaleCipher(r) => ClientAttemptError::StaleCipher(r),
        })?;
        Ok(stream)
    }
    async fn byte_probe(
        &self,
        stream: &ResolvedInnerTubeStream,
    ) -> Result<(), ClientAttemptError> {
        if !is_allowed_media_url(&stream.url) {
            return Err(ClientAttemptError::SoftFailure(
                "byte probe rejected untrusted media url".to_string(),
            ));
        }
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
            .map_err(|e| {
                ClientAttemptError::SoftFailure(format!("byte probe failed: {}", e.without_url()))
            })?;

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
            .map_err(|e| {
                ClientAttemptError::SoftFailure(format!(
                    "byte probe read error: {}",
                    e.without_url()
                ))
            })?;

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

    /// Read-only diagnostic 1.5 MiB range byte probe (`AUTH_BOUNDARY_BYTES`) on a candidate URL.
    /// Never leaks the signed URL in returned error messages.
    pub(super) async fn probe_audio_url_1_5_mib(
        &self,
        url: &str,
        content_length: Option<u64>,
        media_headers: &HashMap<String, String>,
    ) -> Result<(), String> {
        if !is_allowed_media_url(url) {
            return Err("rejected untrusted media url".to_string());
        }
        let range_header = compute_probe_range(content_length);
        let mut headers = HeaderMap::new();
        for (k, v) in media_headers {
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
            .get(url)
            .headers(headers)
            .send()
            .await
            .map_err(|e| format!("request failed: {}", e.without_url()))?;

        let status = resp.status().as_u16();
        if !resp.status().is_success() {
            return Err(format!("HTTP {status}"));
        }

        if let Some(ct) = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
        {
            let lower = ct.to_ascii_lowercase();
            if !lower.starts_with("audio/") && !lower.starts_with("application/octet-stream") {
                return Err(format!("unexpected Content-Type: {ct}"));
            }
        }

        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("read error: {}", e.without_url()))?;

        let expected_min = content_length
            .map(|clen| clen.min(PROBE_BYTES) as usize)
            .unwrap_or(1024);
        if bytes.len() < expected_min {
            return Err(format!(
                "too short: got {} bytes, expected >= {}",
                bytes.len(),
                expected_min
            ));
        }

        Ok(())
    }
}

enum ClientAttemptError {
    PermanentUnplayable(String),
    ExcludeClient(String),
    SoftFailure(String),
    /// `WEB_REMIX` decipher failure or byte-probe rejection (likely stale `base.js`).
    StaleCipher(String),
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
        let Some(url) = fmt
            .get("url")
            .and_then(Value::as_str)
            .filter(|u| is_allowed_media_url(u))
        else {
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
    select_best_audio_candidate(payload, video_id, client, false).map(|(s, _)| s)
}

/// Like [`select_best_audio_format`], but when `allow_cipher` is set also accepts
/// `signatureCipher` formats. For those the returned stream has an empty `url` and the raw
/// cipher string is returned alongside it (to be deciphered by `cipher.rs`).
pub fn select_best_audio_candidate(
    payload: &Value,
    video_id: &str,
    client: PlayerClientKind,
    allow_cipher: bool,
) -> Option<(ResolvedInnerTubeStream, Option<String>)> {
    let formats = payload
        .pointer("/streamingData/adaptiveFormats")
        .and_then(Value::as_array)?;

    let mut candidates: Vec<(i32, u32, ResolvedInnerTubeStream, Option<String>)> = Vec::new();

    for fmt in formats {
        let raw_url = fmt
            .get("url")
            .and_then(Value::as_str)
            .filter(|u| !u.is_empty());
        let direct = raw_url.filter(|u| is_allowed_media_url(u));
        let cipher_raw = if raw_url.is_none() && allow_cipher {
            fmt.get("signatureCipher")
                .or_else(|| fmt.get("cipher"))
                .and_then(Value::as_str)
                .filter(|c| !c.is_empty() && parse_signature_cipher(c).is_ok())
                .map(str::to_string)
        } else {
            None
        };
        if direct.is_none() && cipher_raw.is_none() {
            continue;
        }
        let url = direct.unwrap_or("");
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
            cipher_raw,
        ));
    }

    candidates
        .into_iter()
        .max_by_key(|(rank, kbps, _, _)| (*rank, *kbps))
        .map(|(_, _, stream, cipher)| (stream, cipher))
}

fn format_has_playable_source(fmt: &Value) -> bool {
    let has_direct = fmt
        .get("url")
        .and_then(Value::as_str)
        .is_some_and(is_allowed_media_url);
    let has_cipher = fmt
        .get("signatureCipher")
        .or_else(|| fmt.get("cipher"))
        .and_then(Value::as_str)
        .is_some_and(|c| !c.is_empty() && parse_signature_cipher(c).is_ok());
    has_direct || has_cipher
}

/// Returns `true` iff `streamingData.adaptiveFormats` contains a playable `itag 141` or `itag 774` entry.
pub fn has_premium_audio_format(payload: &Value) -> bool {
    let Some(formats) = payload
        .pointer("/streamingData/adaptiveFormats")
        .and_then(Value::as_array)
    else {
        return false;
    };
    formats.iter().any(|fmt| {
        let itag = fmt.get("itag").and_then(Value::as_u64);
        matches!(itag, Some(141 | 774)) && format_has_playable_source(fmt)
    })
}

/// Returns `true` iff `streamingData.adaptiveFormats` contains at least one playable `audio/*` entry.
pub fn has_any_audio_format(payload: &Value) -> bool {
    let Some(formats) = payload
        .pointer("/streamingData/adaptiveFormats")
        .and_then(Value::as_array)
    else {
        return false;
    };
    formats.iter().any(|fmt| {
        let is_audio = fmt
            .get("mimeType")
            .and_then(Value::as_str)
            .is_some_and(|m| m.to_ascii_lowercase().starts_with("audio/"));
        is_audio && format_has_playable_source(fmt)
    })
}

/// Collects Premium audio candidates (`itag 141` first, then `itag 774`) from `adaptiveFormats`.
fn select_premium_audio_candidates(
    payload: &Value,
    video_id: &str,
    client: PlayerClientKind,
) -> Vec<(ResolvedInnerTubeStream, Option<String>)> {
    let mut out = Vec::new();
    for target_itag in [141u64, 774u64] {
        let mut filtered = payload.clone();
        if let Some(fmts) = filtered
            .pointer_mut("/streamingData/adaptiveFormats")
            .and_then(Value::as_array_mut)
        {
            fmts.retain(|f| f.get("itag").and_then(Value::as_u64) == Some(target_itag));
        }
        if let Some(cand) = select_best_audio_candidate(&filtered, video_id, client, true) {
            out.push(cand);
        }
    }
    out
}

/// Applies solved `sig`, `n`, and BotGuard `pot` query parameters onto a validated `googlevideo.com` URL.
pub(crate) fn apply_solved_params(
    base_url: &str,
    sp: &str,
    solved_sig: Option<&str>,
    solved_n: Option<&str>,
    po_token: Option<&str>,
) -> Option<String> {
    if !is_allowed_media_url(base_url) {
        return None;
    }
    let mut url = base_url.to_string();
    if let Some(sig) = solved_sig.filter(|s| !s.is_empty()) {
        url = set_query_param(&url, sp, sig);
    }
    if let Some(n) = solved_n.filter(|s| !s.is_empty()) {
        url = set_query_param(&url, "n", n);
    }
    if !is_allowed_media_url(&url) {
        return None;
    }
    if let Some(pot) = po_token.filter(|s| !s.is_empty()) {
        url = set_query_param(&url, "pot", pot);
    }
    is_allowed_media_url(&url).then_some(url)
}

/// Ensures `MUSIC_BASE` stays referenced and validates player request invariants.
#[allow(dead_code)]
fn _assert_music_base() -> &'static str {
    MUSIC_BASE
}

#[derive(Debug, Clone, Copy)]
struct DiagnosticPlayerProfile {
    client_name: &'static str,
    client_id: &'static str,
    client_version: &'static str,
    user_agent: &'static str,
    endpoint: &'static str,
    origin: Option<&'static str>,
    auth_origin: &'static str,
    send_auth: bool,
    device_make: Option<&'static str>,
    device_model: Option<&'static str>,
    os_name: Option<&'static str>,
    os_version: Option<&'static str>,
    android_sdk_version: Option<u32>,
    include_web_playback_context: bool,
    include_embed_third_party: bool,
}

impl DiagnosticPlayerProfile {
    const ALL: [Self; 11] = [
        Self {
            client_name: "IOS",
            client_id: "5",
            client_version: "21.26.4",
            user_agent: "com.google.ios.youtube/21.26.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
            endpoint: "https://www.youtube.com/youtubei/v1/player?prettyPrint=false",
            origin: None,
            auth_origin: YOUTUBE_ORIGIN,
            send_auth: true,
            device_make: Some("Apple"),
            device_model: Some("iPhone16,2"),
            os_name: Some("iPhone"),
            os_version: Some("18.3.2.22D82"),
            android_sdk_version: None,
            include_web_playback_context: false,
            include_embed_third_party: false,
        },
        Self {
            client_name: "IOS_MUSIC",
            client_id: "26",
            client_version: "8.15.1",
            user_agent: "com.google.ios.youtubemusic/8.15.1 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
            endpoint: "https://music.youtube.com/youtubei/v1/player?prettyPrint=false",
            origin: None,
            auth_origin: MUSIC_ORIGIN,
            send_auth: true,
            device_make: Some("Apple"),
            device_model: Some("iPhone16,2"),
            os_name: Some("iPhone"),
            os_version: Some("18.3.2.22D82"),
            android_sdk_version: None,
            include_web_playback_context: false,
            include_embed_third_party: false,
        },
        Self {
            client_name: "ANDROID_MUSIC",
            client_id: "21",
            client_version: "8.39.42",
            user_agent: "com.google.android.apps.youtube.music/8.39.42 (Linux; U; Android 15; en_US; Pixel 9 Pro; Build/AP4A.250205.002) gzip",
            endpoint: "https://music.youtube.com/youtubei/v1/player?prettyPrint=false",
            origin: None,
            auth_origin: MUSIC_ORIGIN,
            send_auth: true,
            device_make: Some("Google"),
            device_model: Some("Pixel 9 Pro"),
            os_name: Some("Android"),
            os_version: Some("15"),
            android_sdk_version: Some(35),
            include_web_playback_context: false,
            include_embed_third_party: false,
        },
        Self {
            client_name: "ANDROID",
            client_id: "3",
            client_version: "21.26.364",
            user_agent: "com.google.android.youtube/21.26.364 (Linux; U; Android 15; en_US; Pixel 9 Pro; Build/AP4A.250205.002; Cronet/132.0.6834.79) gzip",
            endpoint: "https://www.youtube.com/youtubei/v1/player?prettyPrint=false",
            origin: None,
            auth_origin: YOUTUBE_ORIGIN,
            send_auth: true,
            device_make: Some("Google"),
            device_model: Some("Pixel 9 Pro"),
            os_name: Some("Android"),
            os_version: Some("15"),
            android_sdk_version: Some(35),
            include_web_playback_context: false,
            include_embed_third_party: false,
        },
        Self {
            client_name: "TVHTML5",
            client_id: "7",
            client_version: "7.20260707.07.00",
            user_agent: "Mozilla/5.0(SMART-TV; Linux; Tizen 4.0.0.2) AppleWebkit/605.1.15 (KHTML, like Gecko) SamsungBrowser/9.2 TV Safari/605.1.15",
            endpoint: "https://www.youtube.com/youtubei/v1/player?prettyPrint=false",
            origin: Some(YOUTUBE_ORIGIN),
            auth_origin: YOUTUBE_ORIGIN,
            send_auth: true,
            device_make: None,
            device_model: None,
            os_name: None,
            os_version: None,
            android_sdk_version: None,
            include_web_playback_context: false,
            include_embed_third_party: false,
        },
        Self {
            client_name: "TVHTML5_SIMPLY_EMBEDDED_PLAYER",
            client_id: "85",
            client_version: "2.0",
            user_agent: "Mozilla/5.0(SMART-TV; Linux; Tizen 4.0.0.2) AppleWebkit/605.1.15 (KHTML, like Gecko) SamsungBrowser/9.2 TV Safari/605.1.15",
            endpoint: "https://www.youtube.com/youtubei/v1/player?prettyPrint=false",
            origin: Some(YOUTUBE_ORIGIN),
            auth_origin: YOUTUBE_ORIGIN,
            send_auth: true,
            device_make: None,
            device_model: None,
            os_name: None,
            os_version: None,
            android_sdk_version: None,
            include_web_playback_context: false,
            include_embed_third_party: true,
        },
        Self {
            client_name: "WEB_REMIX",
            client_id: "67",
            client_version: "1.20260707.12.00",
            user_agent: WEB_USER_AGENT,
            endpoint: "https://music.youtube.com/youtubei/v1/player?prettyPrint=false",
            origin: Some(MUSIC_ORIGIN),
            auth_origin: MUSIC_ORIGIN,
            send_auth: true,
            device_make: None,
            device_model: None,
            os_name: None,
            os_version: None,
            android_sdk_version: None,
            include_web_playback_context: true,
            include_embed_third_party: false,
        },
        Self {
            client_name: "ANDROID_VR",
            client_id: "28",
            client_version: "1.65.10",
            user_agent: "com.google.android.apps.youtube.vr.oculus/1.65.10 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
            endpoint: "https://www.youtube.com/youtubei/v1/player?prettyPrint=false",
            origin: None,
            auth_origin: YOUTUBE_ORIGIN,
            send_auth: true,
            device_make: Some("Oculus"),
            device_model: Some("Quest 3"),
            os_name: Some("Android"),
            os_version: Some("12L"),
            android_sdk_version: Some(32),
            include_web_playback_context: false,
            include_embed_third_party: false,
        },
        Self {
            client_name: "ANDROID_VR",
            client_id: "28",
            client_version: "1.65.10",
            user_agent: "com.google.android.apps.youtube.vr.oculus/1.65.10 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
            endpoint: "https://www.youtube.com/youtubei/v1/player?prettyPrint=false",
            origin: None,
            auth_origin: YOUTUBE_ORIGIN,
            send_auth: false,
            device_make: Some("Oculus"),
            device_model: Some("Quest 3"),
            os_name: Some("Android"),
            os_version: Some("12L"),
            android_sdk_version: Some(32),
            include_web_playback_context: false,
            include_embed_third_party: false,
        },
        Self {
            client_name: "VISIONOS",
            client_id: "101",
            client_version: "1.02",
            user_agent: "com.google.ios.youtube/1.02 (RealityDevice14,1; U; CPU visionOS 2_0 like Mac OS X;)",
            endpoint: "https://www.youtube.com/youtubei/v1/player?prettyPrint=false",
            origin: None,
            auth_origin: YOUTUBE_ORIGIN,
            send_auth: true,
            device_make: Some("Apple"),
            device_model: Some("RealityDevice14,1"),
            os_name: Some("visionOS"),
            os_version: Some("2.0"),
            android_sdk_version: None,
            include_web_playback_context: false,
            include_embed_third_party: false,
        },
        Self {
            client_name: "VISIONOS",
            client_id: "101",
            client_version: "1.02",
            user_agent: "com.google.ios.youtube/1.02 (RealityDevice14,1; U; CPU visionOS 2_0 like Mac OS X;)",
            endpoint: "https://www.youtube.com/youtubei/v1/player?prettyPrint=false",
            origin: None,
            auth_origin: YOUTUBE_ORIGIN,
            send_auth: false,
            device_make: Some("Apple"),
            device_model: Some("RealityDevice14,1"),
            os_name: Some("visionOS"),
            os_version: Some("2.0"),
            android_sdk_version: None,
            include_web_playback_context: false,
            include_embed_third_party: false,
        },
    ];

    /// Builds a `/player` request body WITHOUT `adPlaybackContext`.
    fn build_player_body(
        self,
        video_id: &str,
        visitor_data: Option<&str>,
        auth: Option<&InnerTubeAuth>,
    ) -> Value {
        let mut client = serde_json::Map::new();
        client.insert("clientName".to_string(), json!(self.client_name));
        client.insert("clientVersion".to_string(), json!(self.client_version));
        if let Some(v) = self.device_make {
            client.insert("deviceMake".to_string(), json!(v));
        }
        if let Some(v) = self.device_model {
            client.insert("deviceModel".to_string(), json!(v));
        }
        if let Some(v) = self.os_name {
            client.insert("osName".to_string(), json!(v));
        }
        if let Some(v) = self.os_version {
            client.insert("osVersion".to_string(), json!(v));
        }
        if let Some(v) = self.android_sdk_version {
            client.insert("androidSdkVersion".to_string(), json!(v));
        }
        client.insert("hl".to_string(), json!("en"));
        client.insert("gl".to_string(), json!("US"));
        if let Some(vd) = visitor_data.filter(|s| !s.trim().is_empty()) {
            client.insert("visitorData".to_string(), json!(vd));
        }

        let mut user = serde_json::Map::new();
        user.insert("lockedSafetyMode".to_string(), json!(false));
        if self.send_auth {
            if let Some(dsid) = auth
                .and_then(|a| a.data_sync_id.as_deref())
                .filter(|s| !s.trim().is_empty())
            {
                user.insert("onBehalfOfUser".to_string(), json!(dsid));
            }
        }

        let mut context = serde_json::Map::new();
        context.insert("client".to_string(), Value::Object(client));
        context.insert("user".to_string(), Value::Object(user));
        context.insert("request".to_string(), json!({ "useSsl": true }));
        if self.include_embed_third_party {
            context.insert(
                "thirdParty".to_string(),
                json!({ "embedUrl": YOUTUBE_ORIGIN }),
            );
        }

        let mut body = serde_json::Map::new();
        body.insert("videoId".to_string(), json!(video_id));
        body.insert("contentCheckOk".to_string(), json!(true));
        body.insert("racyCheckOk".to_string(), json!(true));
        body.insert("context".to_string(), Value::Object(context));

        if self.include_web_playback_context {
            body.insert(
                "playbackContext".to_string(),
                json!({
                    "contentPlaybackContext": {
                        "html5Preference": "HTML5_PREF_WANTS",
                        "referer": format!("{MUSIC_ORIGIN}/watch?v={video_id}")
                    }
                }),
            );
        }

        Value::Object(body)
    }

    fn media_headers(self) -> HashMap<String, String> {
        let mut map = HashMap::new();
        map.insert("User-Agent".to_string(), self.user_agent.to_string());
        if let Some(origin) = self.origin {
            map.insert("Origin".to_string(), origin.to_string());
            map.insert("Referer".to_string(), format!("{origin}/"));
        }
        map
    }
}

fn parse_m3u8_attr<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let prefix = format!("{key}=");
    let start = line.find(&prefix)? + prefix.len();
    let rest = &line[start..];
    if let Some(after_quote) = rest.strip_prefix('"') {
        let end = after_quote.find('"')?;
        Some(&after_quote[..end])
    } else {
        let end = rest.find(',').unwrap_or(rest.len());
        Some(rest[..end].trim())
    }
}

fn extract_itag_from_uri(uri: &str) -> Option<u32> {
    if let Some(idx) = uri.find("/itag/") {
        let rest = &uri[idx + "/itag/".len()..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(n) = digits.parse::<u32>() {
            return Some(n);
        }
    }
    for marker in ["?itag=", "&itag="] {
        if let Some(idx) = uri.find(marker) {
            let rest = &uri[idx + marker.len()..];
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(n) = digits.parse::<u32>() {
                return Some(n);
            }
        }
    }
    None
}

/// Extracts redacted audio hints from an HLS `.m3u8` master playlist (never emits URLs).
fn parse_hls_audio_hints(m3u8_text: &str) -> Vec<Value> {
    let mut hints = Vec::new();
    let lines: Vec<&str> = m3u8_text.lines().map(str::trim).collect();
    for (idx, line) in lines.iter().enumerate() {
        if line.starts_with("#EXT-X-MEDIA:") && line.contains("TYPE=AUDIO") {
            let mut entry = serde_json::Map::new();
            entry.insert("tag".to_string(), json!("EXT-X-MEDIA"));
            if let Some(group_id) = parse_m3u8_attr(line, "GROUP-ID") {
                entry.insert("groupId".to_string(), json!(group_id));
            }
            if let Some(name) = parse_m3u8_attr(line, "NAME") {
                entry.insert("name".to_string(), json!(name));
            }
            if let Some(channels) = parse_m3u8_attr(line, "CHANNELS") {
                entry.insert("channels".to_string(), json!(channels));
            }
            if let Some(uri) = parse_m3u8_attr(line, "URI") {
                if let Some(itag) = extract_itag_from_uri(uri) {
                    entry.insert("itag".to_string(), json!(itag));
                }
            }
            hints.push(Value::Object(entry));
        } else if line.starts_with("#EXT-X-STREAM-INF:") {
            let codecs = parse_m3u8_attr(line, "CODECS");
            let bandwidth = parse_m3u8_attr(line, "BANDWIDTH").and_then(|s| s.parse::<u64>().ok());
            let audio_group = parse_m3u8_attr(line, "AUDIO");
            let next_uri = lines
                .get(idx + 1)
                .copied()
                .filter(|next| !next.is_empty() && !next.starts_with('#'));
            let itag = next_uri.and_then(extract_itag_from_uri);
            if codecs.is_some() || bandwidth.is_some() || audio_group.is_some() || itag.is_some() {
                let mut entry = serde_json::Map::new();
                entry.insert("tag".to_string(), json!("EXT-X-STREAM-INF"));
                if let Some(c) = codecs {
                    entry.insert("codecs".to_string(), json!(c));
                }
                if let Some(bw) = bandwidth {
                    entry.insert("bandwidthKbps".to_string(), json!(bw / 1000));
                }
                if let Some(ag) = audio_group {
                    entry.insert("audioGroup".to_string(), json!(ag));
                }
                if let Some(it) = itag {
                    entry.insert("itag".to_string(), json!(it));
                }
                hints.push(Value::Object(entry));
            }
        }
    }
    hints
}

fn diagnostic_itag_priority(itag: u32) -> i32 {
    match itag {
        141 => 100,
        774 => 95,
        251 => 90,
        140 => 70,
        250 => 60,
        249 => 50,
        _ => 40,
    }
}

impl super::InnerTubeClient {
    /// Read-only diagnostic helper that probes YouTube's `/player` API across multiple
    /// InnerTube client profiles and returns a strictly redacted JSON summary (never exposing
    /// cookies, `SAPISID`, `Authorization` headers, or signed `googlevideo.com` URLs).
    pub async fn probe_player_clients(&self, video_id: &str) -> CoreResult<Value> {
        let video_id = video_id.trim();
        if video_id.is_empty() {
            return Err(CoreError::InvalidInput(
                "video_id cannot be empty".to_string(),
            ));
        }

        // Ensure visitorData is populated if currently missing.
        if self.visitor_data().is_none() {
            if self.has_auth() {
                let _ = self.account_menu().await;
            }
            if self.visitor_data().is_none() {
                let _ = self.browse_home().await;
            }
        }

        let visitor_data = self.visitor_data();
        let auth = self.auth.read().expect("auth lock poisoned").clone();
        let has_auth = auth
            .as_ref()
            .is_some_and(|a| !a.cookie.trim().is_empty());

        let mut results = Vec::with_capacity(DiagnosticPlayerProfile::ALL.len());

        for profile in DiagnosticPlayerProfile::ALL {
            let is_web_remix = profile.client_name == "WEB_REMIX";
            let mut body =
                profile.build_player_body(video_id, visitor_data.as_deref(), auth.as_ref());
            if is_web_remix {
                if let Some(sts) = self.stream_resolver.cipher().signature_timestamp().await {
                    if let Some(cpc) = body.pointer_mut("/playbackContext/contentPlaybackContext") {
                        cpc["signatureTimestamp"] = json!(sts);
                    }
                }
            }
            let mut req = self
                .http
                .post(profile.endpoint)
                .header(USER_AGENT, profile.user_agent)
                .header("X-YouTube-Client-Name", profile.client_id)
                .header("X-YouTube-Client-Version", profile.client_version);

            if let Some(origin) = profile.origin {
                req = req
                    .header(ORIGIN, origin)
                    .header("X-Origin", origin)
                    .header(REFERER, format!("{origin}/"));
            }
            if let Some(vd) = visitor_data.as_deref().filter(|s| !s.trim().is_empty()) {
                req = req.header("X-Goog-Visitor-Id", vd);
            }

            let mut auth_sent = false;
            if profile.send_auth {
                if let Some(a) = auth.as_ref().filter(|a| !a.cookie.trim().is_empty()) {
                    auth_sent = true;
                    req = req.header(COOKIE, &a.cookie);
                    if let Some(sig) = compute_sapisid_hash(
                        &a.cookie,
                        profile.auth_origin,
                        Utc::now().timestamp(),
                    ) {
                        req = req.header(AUTHORIZATION, sig);
                    }
                    req = req.header(
                        "X-Goog-AuthUser",
                        a.auth_user.as_deref().unwrap_or("0"),
                    );
                    if let Some(page_id) = a.page_id.as_deref().filter(|s| !s.trim().is_empty()) {
                        req = req.header("X-Goog-PageId", page_id);
                    }
                }
            }

            let resp = match req.json(&body).send().await {
                Ok(r) => r,
                Err(err) => {
                    results.push(json!({
                        "client": profile.client_name,
                        "clientVersion": profile.client_version,
                        "authSent": auth_sent,
                        "httpStatus": Value::Null,
                        "requestError": err.without_url().to_string(),
                        "playabilityStatus": Value::Null,
                        "hasHlsManifest": false,
                        "hasDashManifest": false,
                        "audioFormats": [],
                        "byteProbe1_5MiB": Value::Null,
                    }));
                    continue;
                }
            };

            let http_status = resp.status().as_u16();
            let payload: Value = match resp.json().await {
                Ok(v) => v,
                Err(err) => {
                    results.push(json!({
                        "client": profile.client_name,
                        "clientVersion": profile.client_version,
                        "authSent": auth_sent,
                        "httpStatus": http_status,
                        "parseError": err.without_url().to_string(),
                        "playabilityStatus": Value::Null,
                        "hasHlsManifest": false,
                        "hasDashManifest": false,
                        "audioFormats": [],
                        "byteProbe1_5MiB": Value::Null,
                    }));
                    continue;
                }
            };

            let playability_status = payload.get("playabilityStatus").map(|ps| {
                json!({
                    "status": ps.get("status").and_then(Value::as_str),
                    "reason": ps.get("reason").and_then(Value::as_str),
                })
            });

            let hls_url = payload
                .pointer("/streamingData/hlsManifestUrl")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty() && is_allowed_media_url(s));
            let has_hls_manifest = payload
                .pointer("/streamingData/hlsManifestUrl")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.trim().is_empty());
            let has_dash_manifest = payload
                .pointer("/streamingData/dashManifestUrl")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.trim().is_empty());

            let hls_audio_hints = if let Some(url) = hls_url {
                let mut hls_req = self.http.get(url).header(USER_AGENT, profile.user_agent);
                if let Some(origin) = profile.origin {
                    hls_req = hls_req
                        .header(ORIGIN, origin)
                        .header(REFERER, format!("{origin}/"));
                }
                match hls_req.send().await {
                    Ok(r) if r.status().is_success() => match r.text().await {
                        Ok(text) => Some(parse_hls_audio_hints(&text)),
                        Err(_) => None,
                    },
                    _ => None,
                }
            } else {
                None
            };

            let mut audio_entries: Vec<(u32, Value)> = Vec::new();
            let mut top_probe_candidate: Option<(i32, u32, u32, String, Option<u64>)> = None;
            let mut cipher_candidates: Vec<(i32, u32, u32, String, Option<u64>)> = Vec::new();

            if let Some(formats) = payload
                .pointer("/streamingData/adaptiveFormats")
                .and_then(Value::as_array)
            {
                for fmt in formats {
                    let mime_type = fmt
                        .get("mimeType")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    if !mime_type.to_ascii_lowercase().starts_with("audio/") {
                        continue;
                    }
                    let itag = fmt.get("itag").and_then(Value::as_u64).unwrap_or(0) as u32;
                    let bitrate_bps =
                        fmt.get("bitrate").and_then(Value::as_u64).unwrap_or(0) as u32;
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

                    let direct_url = fmt
                        .get("url")
                        .and_then(Value::as_str)
                        .filter(|u| is_allowed_media_url(u));
                    let has_cipher = fmt
                        .get("signatureCipher")
                        .or_else(|| fmt.get("cipher"))
                        .and_then(Value::as_str)
                        .is_some_and(|s| !s.is_empty());

                    if is_web_remix && direct_url.is_none() {
                        if let Some(raw) = fmt
                            .get("signatureCipher")
                            .or_else(|| fmt.get("cipher"))
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                        {
                            let prio = diagnostic_itag_priority(itag);
                            cipher_candidates.push((
                                prio,
                                bitrate_bps,
                                itag,
                                raw.to_string(),
                                content_length,
                            ));
                        }
                    }
                    let delivery = if direct_url.is_some() {
                        "direct_url"
                    } else if has_cipher {
                        "signatureCipher"
                    } else {
                        "none"
                    };

                    if let Some(url) = direct_url {
                        let prio = diagnostic_itag_priority(itag);
                        let is_better = match &top_probe_candidate {
                            None => true,
                            Some((best_prio, best_bps, _, _, _)) => {
                                (prio, bitrate_bps) > (*best_prio, *best_bps)
                            }
                        };
                        if is_better {
                            top_probe_candidate = Some((
                                prio,
                                bitrate_bps,
                                itag,
                                url.to_string(),
                                content_length,
                            ));
                        }
                    }

                    audio_entries.push((
                        bitrate_bps,
                        json!({
                            "itag": itag,
                            "bitrateKbps": bitrate_kbps,
                            "sampleRateHz": sample_rate_hz,
                            "mimeType": mime_type,
                            "delivery": delivery,
                        }),
                    ));
                }
            }

            audio_entries.sort_by(|a, b| b.0.cmp(&a.0));
            let audio_formats: Vec<Value> = audio_entries.into_iter().map(|(_, v)| v).collect();

            let byte_probe = if let Some((_, _, itag, url, content_length)) = top_probe_candidate {
                let media_headers = profile.media_headers();
                let outcome = match self
                    .stream_resolver
                    .probe_audio_url_1_5_mib(&url, content_length, &media_headers)
                    .await
                {
                    Ok(()) => "ok".to_string(),
                    Err(err) => format!("err: {err}"),
                };
                json!({
                    "itag": itag,
                    "result": outcome,
                })
            } else {
                Value::Null
            };

            // WEB_REMIX: decipher the top signatureCipher candidates (itag 141, then 774 when the
            // 141 byte probe fails) and run the 1.5 MiB probe, reporting each step separately.
            let mut decipher_report: Option<(Value, Value, Value, Value)> = None;
            cipher_candidates.sort_by(|a, b| (b.0, b.1).cmp(&(a.0, a.1)));
            for (idx, (_, _, itag, raw, content_length)) in
                cipher_candidates.iter().take(2).enumerate()
            {
                let rep = self.stream_resolver.cipher().decipher_detailed(raw).await;
                let decipher_status = match (&rep.url, rep.sig_status.as_str()) {
                    (Some(_), _) => json!("ok"),
                    (None, s) => json!(s),
                };
                let probe = match &rep.url {
                    Some(url) => {
                        let media_headers = profile.media_headers();
                        let outcome = match self
                            .stream_resolver
                            .probe_audio_url_1_5_mib(url, *content_length, &media_headers)
                            .await
                        {
                            Ok(()) => "ok".to_string(),
                            Err(err) => format!("err: {err}"),
                        };
                        json!({ "itag": itag, "result": outcome })
                    }
                    None => Value::Null,
                };
                let passed = probe["result"] == "ok";
                decipher_report = Some((
                    decipher_status,
                    probe,
                    json!(rep.sig_status),
                    json!(rep.n_status),
                ));
                if passed || idx == 1 {
                    break;
                }
            }
            let byte_probe_is_null = byte_probe.is_null();
            let mut entry = serde_json::Map::new();
            entry.insert("client".to_string(), json!(profile.client_name));
            entry.insert("clientVersion".to_string(), json!(profile.client_version));
            entry.insert("authSent".to_string(), json!(auth_sent));
            entry.insert("httpStatus".to_string(), json!(http_status));
            entry.insert(
                "playabilityStatus".to_string(),
                playability_status.unwrap_or(Value::Null),
            );
            entry.insert("hasHlsManifest".to_string(), json!(has_hls_manifest));
            entry.insert("hasDashManifest".to_string(), json!(has_dash_manifest));
            if let Some(hints) = hls_audio_hints {
                entry.insert("hlsAudioHints".to_string(), Value::Array(hints));
            }
            entry.insert("audioFormats".to_string(), Value::Array(audio_formats));
            entry.insert("byteProbe1_5MiB".to_string(), byte_probe);
            if let Some((status, probe, sig_status, n_status)) = decipher_report {
                entry.insert("decipherStatus".to_string(), status);
                entry.insert("sigStatus".to_string(), sig_status);
                entry.insert("nTransformStatus".to_string(), n_status);
                if byte_probe_is_null {
                    entry.insert("byteProbe1_5MiB".to_string(), probe);
                }
            }

            results.push(Value::Object(entry));
        }

        Ok(json!({
            "videoId": video_id,
            "hasAuth": has_auth,
            "hasVisitorData": visitor_data.as_deref().is_some_and(|s| !s.trim().is_empty()),
            "clients": results,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_chain_selection_auth_vs_anonymous() {
        assert_eq!(
            PlayerClientKind::chain_for(true),
            [PlayerClientKind::WebRemix, PlayerClientKind::VisionOs]
        );
        assert_eq!(
            PlayerClientKind::chain_for(false),
            [PlayerClientKind::VisionOs, PlayerClientKind::WebRemix]
        );
    }

    #[test]
    fn test_web_remix_body_includes_sts_only_when_available() {
        let with = PlayerClientKind::WebRemix.build_player_body_with_sts("v", None, None, Some(20512));
        assert_eq!(
            with["playbackContext"]["contentPlaybackContext"]["signatureTimestamp"],
            20512
        );
        let without = PlayerClientKind::WebRemix.build_player_body("v", None, None);
        assert!(without["playbackContext"]["contentPlaybackContext"]
            .get("signatureTimestamp")
            .is_none());
        assert!(!serde_json::to_string(&with).unwrap().contains("adPlaybackContext"));
    }

    #[test]
    fn test_cipher_candidates_keep_priority_and_never_leak_in_direct_selector() {
        let payload = json!({"streamingData": {"adaptiveFormats": [
            {"itag": 251, "url": "https://rr1.googlevideo.com/o251", "mimeType": "audio/webm; codecs=\"opus\"", "bitrate": 148000},
            {"itag": 774, "signatureCipher": "s=a&sp=sig&url=https%3A%2F%2Frr1.googlevideo.com%2Fv%3Fitag%3D774", "mimeType": "audio/webm; codecs=\"opus\"", "bitrate": 290000},
            {"itag": 141, "signatureCipher": "s=b&sp=sig&url=https%3A%2F%2Frr1.googlevideo.com%2Fv%3Fitag%3D141", "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "bitrate": 304000}
        ]}});
        let (s, c) =
            select_best_audio_candidate(&payload, "v", PlayerClientKind::WebRemix, true).unwrap();
        assert_eq!(s.itag, 141);
        assert!(s.url.is_empty());
        assert!(c.unwrap().starts_with("s=b"));
        // Direct-only selector ignores cipher formats -> 251.
        let d = select_best_audio_format(&payload, "v", PlayerClientKind::VisionOs).unwrap();
        assert_eq!(d.itag, 251);
    }

    #[test]
    fn test_stale_cipher_cooldown_excludes_web_remix_only() {
        let mut st = ResolverState::default();
        st.exclude_client(PlayerClientKind::WebRemix);
        assert!(st.is_client_excluded(PlayerClientKind::WebRemix));
        assert!(!st.is_client_excluded(PlayerClientKind::VisionOs));
        // Excluded WEB_REMIX is skipped; the chain still contains VisionOs as fallback.
        let remaining: Vec<_> = PlayerClientKind::chain_for(true)
            .into_iter()
            .filter(|c| !st.is_client_excluded(*c))
            .collect();
        assert_eq!(remaining, vec![PlayerClientKind::VisionOs]);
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
            [PlayerClientKind::VisionOs, PlayerClientKind::WebRemix]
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
                    url: "https://rr1---sn-test.googlevideo.com/a".to_string(),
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
                        "url": "https://rr1---sn-test.googlevideo.com/audio.webm",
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
            url: format!("https://rr1---sn-test.googlevideo.com/{vid}"),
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

    #[test]
    fn test_diagnostic_profiles_never_include_ad_playback_context() {
        let auth = InnerTubeAuth {
            cookie: "SAPISID=secret_val".to_string(),
            data_sync_id: Some("sync_id".to_string()),
            page_id: None,
            auth_user: Some("0".to_string()),
        };
        for profile in DiagnosticPlayerProfile::ALL {
            let body = profile.build_player_body("dQw4w9WgXcQ", Some("CgtVisitor"), Some(&auth));
            let serialized = serde_json::to_string(&body).unwrap();
            assert!(
                !serialized.contains("adPlaybackContext"),
                "{} must never include adPlaybackContext",
                profile.client_name
            );
            assert!(
                !serialized.contains("secret_val"),
                "{} body must never include raw cookie",
                profile.client_name
            );
        }
    }

    #[test]
    fn test_parse_hls_audio_hints_redacts_all_urls() {
        let m3u8 = "\
#EXTM3U
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"234\",NAME=\"English\",CHANNELS=\"2\",URI=\"https://manifest.googlevideo.com/api/manifest/hls_playlist/itag/234/sig/TOPSECRET/index.m3u8\"
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"141\",NAME=\"High\",CHANNELS=\"2\",URI=\"https://manifest.googlevideo.com/api/manifest/hls_playlist/itag/141/sig/TOPSECRET/index.m3u8\"
#EXT-X-STREAM-INF:BANDWIDTH=256000,CODECS=\"mp4a.40.2\",AUDIO=\"141\"
https://manifest.googlevideo.com/api/manifest/hls_playlist/itag/141/sig/TOPSECRET/index.m3u8
";
        let hints = parse_hls_audio_hints(m3u8);
        assert_eq!(hints.len(), 3);
        assert_eq!(hints[0]["itag"], 234);
        assert_eq!(hints[1]["itag"], 141);
        assert_eq!(hints[2]["bandwidthKbps"], 256);
        assert_eq!(hints[2]["codecs"], "mp4a.40.2");
        assert_eq!(hints[2]["itag"], 141);
        let serialized = serde_json::to_string(&hints).unwrap();
        assert!(!serialized.contains("https://"));
        assert!(!serialized.contains("googlevideo"));
        assert!(!serialized.contains("TOPSECRET"));
    }

    struct MockSolver {
        shutdowns: std::sync::atomic::AtomicUsize,
        fail_solve: bool,
        solved_n: HashMap<String, String>,
        solved_s: HashMap<String, String>,
        po_token: Option<String>,
    }

    impl WebRemixSolver for MockSolver {
        fn solve<'a>(
            &'a self,
            _req: WebRemixSolveRequest,
        ) -> Pin<Box<dyn Future<Output = CoreResult<WebRemixSolveResult>> + Send + 'a>> {
            let fail = self.fail_solve;
            let solved_n = self.solved_n.clone();
            let solved_s = self.solved_s.clone();
            let po_token = self.po_token.clone();
            Box::pin(async move {
                if fail {
                    return Err(CoreError::InnerTube("mock solver error".to_string()));
                }
                Ok(WebRemixSolveResult {
                    solved_n,
                    solved_s,
                    po_token,
                })
            })
        }

        fn shutdown(&self) {
            self.shutdowns
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }

    #[test]
    fn test_has_premium_and_any_audio_format() {
        let standard = json!({
            "streamingData": {
                "adaptiveFormats": [
                    { "itag": 251, "url": "https://rr1.googlevideo.com/o251", "mimeType": "audio/webm; codecs=\"opus\"" },
                    { "itag": 141, "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"" }
                ]
            }
        });
        assert!(!has_premium_audio_format(&standard));
        assert!(has_any_audio_format(&standard));

        let premium_774 = json!({
            "streamingData": {
                "adaptiveFormats": [
                    { "itag": 774, "signatureCipher": "s=abc&sp=sig&url=https%3A%2F%2Frr1.googlevideo.com%2Fv", "mimeType": "audio/webm; codecs=\"opus\"" }
                ]
            }
        });
        assert!(has_premium_audio_format(&premium_774));
        assert!(has_any_audio_format(&premium_774));

        let empty = json!({ "streamingData": { "adaptiveFormats": [] } });
        assert!(!has_premium_audio_format(&empty));
        assert!(!has_any_audio_format(&empty));
    }

    #[test]
    fn test_premium_tier_transitions_and_session_reset_shutdown() {
        let resolver = StreamResolver::new().unwrap();
        let solver = Arc::new(MockSolver {
            shutdowns: std::sync::atomic::AtomicUsize::new(0),
            fail_solve: false,
            solved_n: HashMap::new(),
            solved_s: HashMap::new(),
            po_token: None,
        });
        resolver.set_web_remix_solver(Some(solver.clone()));
        assert_eq!(resolver.premium_tier_status(), PremiumTierStatus::Unknown);

        // Empty adaptiveFormats must not prematurely lock Standard.
        resolver.record_web_remix_tier("vid0", false, false);
        assert_eq!(resolver.premium_tier_status(), PremiumTierStatus::Unknown);

        // Non-Premium audio locks Standard.
        resolver.record_web_remix_tier("vid1", false, true);
        assert_eq!(resolver.premium_tier_status(), PremiumTierStatus::Standard);

        // on_session_changed resets to Unknown and shuts down solver.
        resolver.on_session_changed();
        assert_eq!(resolver.premium_tier_status(), PremiumTierStatus::Unknown);
        assert_eq!(
            solver.shutdowns.load(std::sync::atomic::Ordering::SeqCst),
            1
        );

        // Premium stays Premium even if a single track lacks 141/774.
        resolver.record_web_remix_tier("vid2", true, true);
        assert_eq!(resolver.premium_tier_status(), PremiumTierStatus::Premium);
        resolver.record_web_remix_tier("vid3", false, true);
        assert_eq!(resolver.premium_tier_status(), PremiumTierStatus::Premium);

        // Replacing solver calls shutdown on the previous solver.
        let solver2 = Arc::new(MockSolver {
            shutdowns: std::sync::atomic::AtomicUsize::new(0),
            fail_solve: false,
            solved_n: HashMap::new(),
            solved_s: HashMap::new(),
            po_token: None,
        });
        resolver.set_web_remix_solver(Some(solver2.clone()));
        assert_eq!(
            solver.shutdowns.load(std::sync::atomic::Ordering::SeqCst),
            2
        );
    }

    #[test]
    fn test_web_remix_solve_structs_debug_redacts_secrets() {
        let req = WebRemixSolveRequest {
            video_id: "vid123".to_string(),
            visitor_data: Some("SECRET_VISITOR".to_string()),
            player_js_url: "https://www.youtube.com/s/player/12345678/base.js".to_string(),
            player_js_body: "SECRET_JS_BODY".to_string(),
            raw_n_params: vec!["RAW_N_VAL".to_string()],
            raw_s_params: vec!["RAW_S_VAL".to_string()],
        };
        let req_dbg = format!("{req:?}");
        assert!(!req_dbg.contains("SECRET_VISITOR"));
        assert!(!req_dbg.contains("SECRET_JS_BODY"));
        assert!(!req_dbg.contains("RAW_N_VAL"));
        assert!(!req_dbg.contains("RAW_S_VAL"));
        assert!(req_dbg.contains("raw_n_count: 1"));
        assert!(req_dbg.contains("raw_s_count: 1"));

        let mut solved_n = HashMap::new();
        solved_n.insert("k".to_string(), "SOLVED_N_VAL".to_string());
        let mut solved_s = HashMap::new();
        solved_s.insert("k".to_string(), "SOLVED_S_VAL".to_string());
        let res = WebRemixSolveResult {
            solved_n,
            solved_s,
            po_token: Some("SECRET_PO_TOKEN".to_string()),
        };
        let res_dbg = format!("{res:?}");
        assert!(!res_dbg.contains("SOLVED_N_VAL"));
        assert!(!res_dbg.contains("SOLVED_S_VAL"));
        assert!(!res_dbg.contains("SECRET_PO_TOKEN"));
        assert!(res_dbg.contains("has_po_token: true"));
    }

    #[test]
    fn test_apply_solved_params_sets_sig_n_and_pot() {
        let out = apply_solved_params(
            "https://rr1.googlevideo.com/videoplayback?itag=141&n=rawN",
            "sig",
            Some("solvedSig=="),
            Some("solvedN"),
            Some("poToken123"),
        )
        .unwrap();
        assert!(out.contains("sig=solvedSig%3D%3D"));
        assert!(out.contains("n=solvedN"));
        assert!(out.contains("pot=poToken123"));

        assert!(apply_solved_params(
            "http://rr1.googlevideo.com/videoplayback?itag=141",
            "sig",
            Some("s"),
            None,
            Some("pot"),
        )
        .is_none());
        assert!(apply_solved_params(
            "https://evil.example.com/videoplayback?itag=141",
            "sig",
            Some("s"),
            None,
            Some("pot"),
        )
        .is_none());
    }

    #[tokio::test]
    async fn test_resolve_web_remix_with_solver_error_excludes_client() {
        let resolver = StreamResolver::new().unwrap();
        resolver.cipher().install(crate::innertube::cipher::PlayerScript::from_js(
            "https://www.youtube.com/s/player/deadbeef/base.js".to_string(),
            "var cfg={signatureTimestamp:20512};",
            None,
        ));
        let failing_solver = Arc::new(MockSolver {
            shutdowns: std::sync::atomic::AtomicUsize::new(0),
            fail_solve: true,
            solved_n: HashMap::new(),
            solved_s: HashMap::new(),
            po_token: None,
        });
        let payload = json!({
            "streamingData": {
                "adaptiveFormats": [
                    {
                        "itag": 141,
                        "signatureCipher": "s=rawSig&sp=sig&url=https%3A%2F%2Frr1.googlevideo.com%2Fvideoplayback%3Fitag%3D141%26n%3DrawN",
                        "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                        "bitrate": 256000
                    }
                ]
            }
        });
        let candidates =
            select_premium_audio_candidates(&payload, "vid1", PlayerClientKind::WebRemix);
        let res = resolver
            .resolve_web_remix_with_solver("vid1", None, candidates, failing_solver)
            .await;
        assert!(matches!(res, Err(ClientAttemptError::ExcludeClient(_))));
    }

    fn dummy_stream(video_id: &str, client: PlayerClientKind) -> ResolvedInnerTubeStream {
        ResolvedInnerTubeStream {
            video_id: video_id.to_string(),
            url: format!("https://rr1.googlevideo.com/videoplayback?id={video_id}"),
            itag: 251,
            mime_type: "audio/webm; codecs=\"opus\"".to_string(),
            codec: "opus".to_string(),
            bitrate_kbps: 160,
            sample_rate_hz: Some(48_000),
            content_length: Some(3_000_000),
            loudness_db: None,
            client,
            headers: client.media_headers(),
        }
    }

    #[tokio::test]
    async fn test_fallback_client_never_locked_out_signed_in() {
        let resolver = StreamResolver::new().unwrap();
        let initial_vd = Some("CgtTestVisitor".to_string());

        let mut track1_attempts = Vec::new();
        let err1 = resolver
            .resolve_chain_with(
                "track1",
                "track1#auth".to_string(),
                true,
                initial_vd.clone(),
                |client, _| {
                    track1_attempts.push(client);
                    Box::pin(async move {
                        Err(ClientAttemptError::ExcludeClient("HTTP 403".to_string()))
                    })
                },
            )
            .await
            .unwrap_err();
        assert_eq!(
            track1_attempts,
            vec![PlayerClientKind::WebRemix, PlayerClientKind::VisionOs]
        );
        assert!(
            !err1.to_string().contains("no eligible clients"),
            "unexpected lockout error: {err1}"
        );
        {
            let mut st = resolver.state.lock().unwrap();
            assert!(st.is_client_excluded(PlayerClientKind::WebRemix));
            assert!(!st.is_client_excluded(PlayerClientKind::VisionOs));
        }

        let mut track2_attempts = Vec::new();
        let err2 = resolver
            .resolve_chain_with(
                "track2",
                "track2#auth".to_string(),
                true,
                initial_vd.clone(),
                |client, _| {
                    track2_attempts.push(client);
                    Box::pin(async move {
                        Err(ClientAttemptError::ExcludeClient("HTTP 403".to_string()))
                    })
                },
            )
            .await
            .unwrap_err();
        assert_eq!(track2_attempts, vec![PlayerClientKind::VisionOs]);
        assert!(
            !err2.to_string().contains("no eligible clients"),
            "unexpected lockout error: {err2}"
        );
        {
            let mut st = resolver.state.lock().unwrap();
            assert!(!st.is_client_excluded(PlayerClientKind::VisionOs));
        }

        let mut track3_attempts = Vec::new();
        let stream3 = resolver
            .resolve_chain_with(
                "track3",
                "track3#auth".to_string(),
                true,
                initial_vd,
                |client, _| {
                    track3_attempts.push(client);
                    Box::pin(async move { Ok(dummy_stream("track3", client)) })
                },
            )
            .await
            .unwrap();
        assert_eq!(track3_attempts, vec![PlayerClientKind::VisionOs]);
        assert_eq!(stream3.client, PlayerClientKind::VisionOs);
    }

    #[tokio::test]
    async fn test_fallback_client_never_locked_out_anonymous_and_recovers() {
        let resolver = StreamResolver::new().unwrap();
        let initial_vd = Some("CgtTestVisitor".to_string());

        let mut track1_attempts = Vec::new();
        let err1 = resolver
            .resolve_chain_with(
                "track1",
                "track1".to_string(),
                false,
                initial_vd.clone(),
                |client, _| {
                    track1_attempts.push(client);
                    Box::pin(async move {
                        Err(ClientAttemptError::ExcludeClient("HTTP 403".to_string()))
                    })
                },
            )
            .await
            .unwrap_err();
        assert_eq!(
            track1_attempts,
            vec![PlayerClientKind::VisionOs, PlayerClientKind::WebRemix]
        );
        assert!(!err1.to_string().contains("no eligible clients"));

        let mut track2_attempts = Vec::new();
        let err2 = resolver
            .resolve_chain_with(
                "track2",
                "track2".to_string(),
                false,
                initial_vd.clone(),
                |client, _| {
                    track2_attempts.push(client);
                    Box::pin(async move {
                        Err(ClientAttemptError::ExcludeClient("HTTP 403".to_string()))
                    })
                },
            )
            .await
            .unwrap_err();
        assert_eq!(track2_attempts, vec![PlayerClientKind::VisionOs]);
        assert!(!err2.to_string().contains("no eligible clients"));
        {
            let mut st = resolver.state.lock().unwrap();
            assert!(!st.is_client_excluded(PlayerClientKind::VisionOs));
            assert!(st.is_client_excluded(PlayerClientKind::WebRemix));
        }

        let mut track3_attempts = Vec::new();
        let stream3 = resolver
            .resolve_chain_with(
                "track3",
                "track3".to_string(),
                false,
                initial_vd,
                |client, _| {
                    track3_attempts.push(client);
                    Box::pin(async move { Ok(dummy_stream("track3", client)) })
                },
            )
            .await
            .unwrap();
        assert_eq!(track3_attempts, vec![PlayerClientKind::VisionOs]);
        assert_eq!(stream3.client, PlayerClientKind::VisionOs);
    }

    #[tokio::test]
    async fn test_fallback_client_never_locked_out_standard_tier_signed_in() {
        let resolver = StreamResolver::new().unwrap();
        resolver.record_web_remix_tier("seed", false, true);
        assert_eq!(resolver.premium_tier_status(), PremiumTierStatus::Standard);
        let initial_vd = Some("CgtTestVisitor".to_string());

        let mut track1_attempts = Vec::new();
        let err1 = resolver
            .resolve_chain_with(
                "track1",
                "track1#auth".to_string(),
                true,
                initial_vd.clone(),
                |client, _| {
                    track1_attempts.push(client);
                    Box::pin(async move {
                        Err(ClientAttemptError::ExcludeClient("HTTP 403".to_string()))
                    })
                },
            )
            .await
            .unwrap_err();
        assert_eq!(track1_attempts, vec![PlayerClientKind::VisionOs]);
        assert!(!err1.to_string().contains("no eligible clients"));
        {
            let mut st = resolver.state.lock().unwrap();
            assert!(!st.is_client_excluded(PlayerClientKind::VisionOs));
        }

        let mut track2_attempts = Vec::new();
        let err2 = resolver
            .resolve_chain_with(
                "track2",
                "track2#auth".to_string(),
                true,
                initial_vd,
                |client, _| {
                    track2_attempts.push(client);
                    Box::pin(async move {
                        Err(ClientAttemptError::ExcludeClient("HTTP 403".to_string()))
                    })
                },
            )
            .await
            .unwrap_err();
        assert_eq!(track2_attempts, vec![PlayerClientKind::VisionOs]);
        assert!(!err2.to_string().contains("no eligible clients"));
    }

    #[tokio::test]
    async fn test_ensure_visitor_data_returns_cached_without_loading_player() {
        let resolver = StreamResolver::new().unwrap();
        {
            let mut st = resolver.state.lock().unwrap();
            st.bootstrap_visitor = Some("CgtCachedVisitor".to_string());
        }
        assert_eq!(
            resolver.ensure_visitor_data(false).await.as_deref(),
            Some("CgtCachedVisitor")
        );
    }

    #[test]
    fn test_on_session_changed_resets_bootstrap_visitor() {
        let resolver = StreamResolver::new().unwrap();
        {
            let mut st = resolver.state.lock().unwrap();
            st.bootstrap_visitor = Some("CgtOldSessionVisitor".to_string());
            st.premium_tier = PremiumTierStatus::Standard;
            st.exclude_client(PlayerClientKind::WebRemix);
        }
        resolver.on_session_changed();
        let mut st = resolver.state.lock().unwrap();
        assert!(st.bootstrap_visitor.is_none());
        assert_eq!(st.premium_tier, PremiumTierStatus::Unknown);
        assert!(!st.is_client_excluded(PlayerClientKind::WebRemix));
    }

    #[test]
    fn test_rejects_untrusted_media_urls_and_redirects() {
        let untrusted = json!({
            "streamingData": {
                "adaptiveFormats": [
                    {
                        "itag": 141,
                        "url": "http://rr1.googlevideo.com/videoplayback?itag=141",
                        "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                        "bitrate": 256000
                    },
                    {
                        "itag": 774,
                        "url": "https://googlevideo.com.evil.com/videoplayback?itag=774",
                        "mimeType": "audio/webm; codecs=\"opus\"",
                        "bitrate": 256000
                    },
                    {
                        "itag": 251,
                        "signatureCipher": "s=abc&url=https%3A%2F%2Fevil.example.com%2Fvideoplayback",
                        "mimeType": "audio/webm; codecs=\"opus\"",
                        "bitrate": 160000
                    }
                ]
            }
        });
        assert!(select_best_audio_format(&untrusted, "v", PlayerClientKind::VisionOs).is_none());
        assert!(select_best_symphonia_audio_format(&untrusted, "v", PlayerClientKind::VisionOs).is_none());
        assert!(select_best_audio_candidate(&untrusted, "v", PlayerClientKind::WebRemix, true).is_none());
        assert!(!has_premium_audio_format(&untrusted));
        assert!(!has_any_audio_format(&untrusted));

        assert!(is_allowed_stream_redirect_target(
            &url::Url::parse("https://rr2---sn-abc.googlevideo.com/videoplayback").unwrap()
        ));
        assert!(is_allowed_stream_redirect_target(
            &url::Url::parse("https://music.youtube.com/youtubei/v1/player").unwrap()
        ));
        assert!(!is_allowed_stream_redirect_target(
            &url::Url::parse("http://rr2---sn-abc.googlevideo.com/videoplayback").unwrap()
        ));
        assert!(!is_allowed_stream_redirect_target(
            &url::Url::parse("https://evil.example.com/").unwrap()
        ));
        assert!(!is_allowed_stream_redirect_target(
            &url::Url::parse("https://user@rr2.googlevideo.com/videoplayback").unwrap()
        ));
    }

    #[test]
    fn test_resolved_stream_debug_redacts_signed_url_and_headers() {
        let mut headers = HashMap::new();
        headers.insert("User-Agent".to_string(), "SecretUA".to_string());
        headers.insert("Origin".to_string(), "https://music.youtube.com".to_string());
        let stream = ResolvedInnerTubeStream {
            video_id: "vid123".to_string(),
            url: "https://rr1.googlevideo.com/videoplayback?sig=TOPSECRET&n=NSECRET&pot=POTSECRET".to_string(),
            itag: 141,
            mime_type: "audio/mp4; codecs=\"mp4a.40.2\"".to_string(),
            codec: "aac".to_string(),
            bitrate_kbps: 256,
            sample_rate_hz: Some(44100),
            content_length: Some(5_000_000),
            loudness_db: Some(-1.5),
            client: PlayerClientKind::WebRemix,
            headers,
        };
        let dbg = format!("{stream:?}");
        assert!(!dbg.contains("TOPSECRET"));
        assert!(!dbg.contains("NSECRET"));
        assert!(!dbg.contains("POTSECRET"));
        assert!(!dbg.contains("SecretUA"));
        assert!(dbg.contains("[REDACTED]"));
        assert!(dbg.contains("rr1.googlevideo.com"));
        assert!(dbg.contains("vid123"));
    }
}
