use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use reqwest::header::{LOCATION, RANGE, USER_AGENT};
use reqwest::redirect::Policy;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use symphonia::core::codecs::{
    CODEC_TYPE_ALAC, CODEC_TYPE_FLAC, CODEC_TYPE_PCM_ALAW, CODEC_TYPE_PCM_F32BE,
    CODEC_TYPE_PCM_F32LE, CODEC_TYPE_PCM_F64BE, CODEC_TYPE_PCM_F64LE, CODEC_TYPE_PCM_MULAW,
    CODEC_TYPE_PCM_S16BE, CODEC_TYPE_PCM_S16LE, CODEC_TYPE_PCM_S24BE, CODEC_TYPE_PCM_S24LE,
    CODEC_TYPE_PCM_S32BE, CODEC_TYPE_PCM_S32LE, CODEC_TYPE_PCM_U8,
};
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use url::Url;

use crate::addons::matcher::{build_queries, MatchConfig, TrackMatcher};
use crate::addons::{
    redact_sensitive_urls, validate_public_http_url, validate_public_http_url_and_dns, AddonClient,
    AddonQualityTier, PublicOnlyDnsResolver, ADDON_TIMEOUT_SECS,
};
use crate::error::{CoreError, CoreResult};
use crate::innertube::{InnerTubeClient, ResolvedInnerTubeStream};
use crate::models::{
    AddonConfig, AddonResolutionMode, AddonStream, AddonTrack, AudioFormatInfo, Track,
};
use crate::storage::Database;

/// Maximum manual redirect hops when probing lossless audio headers.
const MAX_PROBE_REDIRECTS: usize = 3;
/// Maximum bytes read during lossless header probing (64 KiB, matching `Range: bytes=0-65535`).
const MAX_PROBE_BYTES: usize = 65_536;

/// Sanitizes stream HTTP headers supplied by external add-ons using a strict case-insensitive
/// allowlist (`user-agent`, `referer`, `origin`, `accept`, `accept-language`, `range`).
/// Drops all other headers (including `authorization`, `cookie`, `host`, `x-forwarded-*`)
/// and any header containing CR/LF control characters.
pub fn sanitize_stream_headers(headers: &HashMap<String, String>) -> HashMap<String, String> {
    const ALLOWED_HEADERS: &[&str] = &[
        "user-agent",
        "referer",
        "origin",
        "accept",
        "accept-language",
        "range",
    ];

    let mut sanitized = HashMap::new();
    for (raw_name, raw_value) in headers {
        let name = raw_name.trim();
        let value = raw_value.trim();
        if name.is_empty()
            || value.is_empty()
            || name.contains(['\r', '\n'])
            || value.contains(['\r', '\n'])
        {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        if ALLOWED_HEADERS.contains(&lower.as_str()) {
            sanitized.insert(name.to_string(), value.to_string());
        }
    }
    sanitized
}

/// Stream transport kind derived from `AddonStream`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StreamTransport {
    Progressive,
    Hls,
    Dash,
}

impl AddonStream {
    /// Returns true if the stream is DRM-encrypted and MUST be rejected.
    pub fn is_encrypted(&self) -> bool {
        let Some(val) = &self.encrypted else {
            return false;
        };
        match val {
            Value::Bool(b) => *b,
            Value::Number(n) => n.as_i64().unwrap_or(0) != 0,
            Value::String(s) => {
                let lower = s.trim().to_ascii_lowercase();
                !matches!(lower.as_str(), "" | "false" | "none" | "0" | "no")
            }
            _ => false,
        }
    }

    /// Returns true if `url` is a valid public HTTP(S) URL and no fatal error is present.
    pub fn is_valid_playable(&self) -> bool {
        if self.is_encrypted() {
            return false;
        }
        let trimmed = self.url.trim();
        if trimmed.is_empty() {
            return false;
        }
        Url::parse(trimmed)
            .map(|u| validate_public_http_url(&u).is_ok())
            .unwrap_or(false)
    }

    /// Detects stream transport (`Progressive`, `Hls`, or `Dash`).
    pub fn transport(&self) -> StreamTransport {
        for field in [
            self.manifest.as_deref(),
            self.media_type.as_deref(),
            self.mime_type.as_deref(),
            Some(self.format.as_str()),
        ]
        .into_iter()
        .flatten()
        {
            let lower = field.trim().to_ascii_lowercase();
            if lower.contains("hls")
                || lower.contains("m3u8")
                || lower.contains("mpegurl")
            {
                return StreamTransport::Hls;
            }
            if lower.contains("dash") || lower.contains("mpd") {
                return StreamTransport::Dash;
            }
        }
        StreamTransport::Progressive
    }

    /// Normalizes sample rate into Hz (multiplying kHz values `< 1000` by `1000`).
    pub fn normalized_sample_rate_hz(&self) -> Option<u32> {
        if let Some(sr) = self.sample_rate.filter(|v| *v > 0.0) {
            return Some(if sr < 1000.0 {
                (sr * 1000.0).round() as u32
            } else {
                sr.round() as u32
            });
        }
        extract_khz_from_text(&self.quality_text_combined())
    }

    /// Normalizes bit depth (`8..=32`).
    pub fn normalized_bit_depth(&self) -> Option<u8> {
        if let Some(bd) = self.bit_depth.filter(|v| (8.0..=32.0).contains(v)) {
            return Some(bd.round() as u8);
        }
        extract_bit_depth_from_text(&self.quality_text_combined())
    }

    /// Normalizes bitrate into kbps (dividing bps values `> 3000` by `1000`).
    pub fn normalized_bitrate_kbps(&self) -> Option<u32> {
        if let Some(br) = self.bitrate.filter(|v| *v > 0.0) {
            return Some(if br > 3000.0 {
                (br / 1000.0).round() as u32
            } else {
                br.round() as u32
            });
        }
        extract_kbps_from_text(&self.quality_text_combined())
    }

    fn quality_text_combined(&self) -> String {
        format!(
            "{} {} {} {}",
            self.quality, self.stream_quality, self.audio_quality, self.format
        )
    }

    /// Builds an `AudioFormatInfo` summary from claimed add-on stream metadata.
    pub fn to_audio_format_info(&self, source_name: &str) -> AudioFormatInfo {
        let codec = self
            .codec
            .as_deref()
            .or(self.file_codec.as_deref())
            .or(self.container.as_deref())
            .or(if !self.format.is_empty() {
                Some(self.format.as_str())
            } else {
                None
            })
            .unwrap_or("unknown")
            .to_ascii_lowercase();

        let sample_rate_hz = self.normalized_sample_rate_hz();
        let bit_depth = self.normalized_bit_depth();
        let bitrate_kbps = self.normalized_bitrate_kbps();
        let is_lossless = matches!(codec.as_str(), "flac" | "alac" | "pcm" | "wav");
        let is_hi_res = is_lossless
            && (bit_depth.is_some_and(|b| b > 16) || sample_rate_hz.is_some_and(|sr| sr > 48_000));

        AudioFormatInfo {
            codec,
            sample_rate_hz,
            bit_depth,
            bitrate_kbps,
            channels: Some(2),
            source_name: source_name.to_string(),
            is_lossless,
            is_hi_res,
        }
    }
}

fn extract_khz_from_text(text: &str) -> Option<u32> {
    let lower = text.to_ascii_lowercase();
    let idx = lower.find("khz")?;
    let prefix = lower[..idx].trim_end();
    let num_str: String = prefix
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    let khz: f64 = num_str.parse().ok()?;
    if khz > 0.0 && khz < 1000.0 {
        Some((khz * 1000.0).round() as u32)
    } else {
        None
    }
}

fn extract_bit_depth_from_text(text: &str) -> Option<u8> {
    let lower = text.to_ascii_lowercase();
    let idx = lower.find("bit")?;
    let prefix = lower[..idx].trim_end_matches([' ', '-']);
    let num_str: String = prefix
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    let bits: u8 = num_str.parse().ok()?;
    if (8..=32).contains(&bits) {
        Some(bits)
    } else {
        None
    }
}

fn extract_kbps_from_text(text: &str) -> Option<u32> {
    let lower = text.to_ascii_lowercase();
    let idx = lower.find("kbps")?;
    let prefix = lower[..idx].trim_end();
    let num_str: String = prefix
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    let kbps: u32 = num_str.parse().ok()?;
    if (32..=9999).contains(&kbps) {
        Some(kbps)
    } else {
        None
    }
}

/// Probes raw audio container header bytes with `symphonia` to verify genuine lossless audio.
pub fn verify_lossless_header(
    bytes: &[u8],
    ext_hint: Option<&str>,
    source_name: &str,
) -> CoreResult<AudioFormatInfo> {
    let cursor = Cursor::new(bytes.to_vec());
    let mss = MediaSourceStream::new(Box::new(cursor), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = ext_hint.filter(|e| !e.trim().is_empty()) {
        hint.with_extension(ext);
    }

    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| CoreError::AudioDecode(format!("Symphonia header probe failed: {e}")))?;

    let track = probed
        .format
        .default_track()
        .ok_or_else(|| CoreError::AudioDecode("No audio track found in probed stream".to_string()))?;

    let params = &track.codec_params;
    let (codec_name, is_lossless) = match params.codec {
        CODEC_TYPE_FLAC => ("flac", true),
        CODEC_TYPE_ALAC => ("alac", true),
        CODEC_TYPE_PCM_S16LE
        | CODEC_TYPE_PCM_S16BE
        | CODEC_TYPE_PCM_S24LE
        | CODEC_TYPE_PCM_S24BE
        | CODEC_TYPE_PCM_S32LE
        | CODEC_TYPE_PCM_S32BE
        | CODEC_TYPE_PCM_F32LE
        | CODEC_TYPE_PCM_F32BE
        | CODEC_TYPE_PCM_F64LE
        | CODEC_TYPE_PCM_F64BE
        | CODEC_TYPE_PCM_U8
        | CODEC_TYPE_PCM_ALAW
        | CODEC_TYPE_PCM_MULAW => ("pcm", true),
        _ => ("lossy", false),
    };

    if !is_lossless {
        return Err(CoreError::Addon(format!(
            "checkValidLossless rejected non-lossless codec {:?}",
            params.codec
        )));
    }

    let sample_rate_hz = params.sample_rate;
    let bit_depth = params.bits_per_sample.map(|b| b as u8);
    let channels = params.channels.map(|c| c.count() as u8);
    let is_hi_res = bit_depth.is_some_and(|b| b > 16) || sample_rate_hz.is_some_and(|sr| sr > 48_000);

    Ok(AudioFormatInfo {
        codec: codec_name.to_string(),
        sample_rate_hz,
        bit_depth,
        bitrate_kbps: None,
        channels,
        source_name: source_name.to_string(),
        is_lossless: true,
        is_hi_res,
    })
}

/// Temporary cooldown duration (2 minutes) applied to an add-on after a network/timeout failure
/// so subsequent tracks fail over to YouTube Music immediately without waiting for another timeout.
pub const ADDON_NETWORK_COOLDOWN_SECS: u64 = 120;

/// Returns true if `err` is a transport-level `reqwest` network/timeout error (not HTTP 404 or empty result).
pub fn is_network_or_timeout_error(err: &CoreError) -> bool {
    matches!(
        err,
        CoreError::Network(req_err)
            if req_err.is_timeout() || req_err.is_connect() || req_err.is_request()
    )
}

/// Outcome of querying enabled external add-ons for a track, enabling callers such as `PlayerEngine`
/// to distinguish between a resolved stream, skipped lookup, clean miss, and network/timeout failure.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone)]
pub enum AddonLookupOutcome {
    /// Resolved a playable add-on stream.
    Resolved(ResolvedSource),
    /// Lookup was skipped (mode is not `BeforePlay`, or no eligible enabled add-ons exist).
    Skipped,
    /// At least one enabled add-on was queried and returned no matching playable candidate.
    AddonNoMatch,
    /// At least one enabled add-on failed due to network/timeout (or was in temporary cooldown)
    /// and no other add-on resolved a stream.
    AddonNetworkFailed { message: String },
}

/// Final resolved audio source ready for playback.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ResolvedSource {
    Addon {
        addon_id: String,
        addon_name: String,
        matched_track: AddonTrack,
        stream_url: String,
        transport: StreamTransport,
        audio_format: AudioFormatInfo,
        headers: HashMap<String, String>,
    },
    InnerTube(ResolvedInnerTubeStream),
}

/// Resolves playable audio by querying installed add-ons in priority order,
/// falling back automatically to YouTube Music (`InnerTubeClient`) on miss or failure.
#[derive(Clone)]
pub struct SourceResolver {
    db: Arc<Database>,
    innertube: InnerTubeClient,
    probe_http: reqwest::Client,
    clients: Arc<Mutex<HashMap<String, AddonClient>>>,
    cooldowns: Arc<Mutex<HashMap<String, Instant>>>,
    match_config: MatchConfig,
}

impl SourceResolver {
    pub fn new(db: Arc<Database>, innertube: InnerTubeClient) -> CoreResult<Self> {
        let probe_http = reqwest::Client::builder()
            .timeout(Duration::from_secs(ADDON_TIMEOUT_SECS))
            .redirect(Policy::none())
            .dns_resolver(Arc::new(PublicOnlyDnsResolver))
            .build()?;
        Ok(Self {
            db,
            innertube,
            probe_http,
            clients: Arc::new(Mutex::new(HashMap::new())),
            cooldowns: Arc::new(Mutex::new(HashMap::new())),
            match_config: MatchConfig::default(),
        })
    }

    /// Returns true if the given add-on is currently in temporary network failure cooldown.
    pub fn is_in_network_cooldown(&self, addon_id: &str) -> bool {
        let mut guard = self
            .cooldowns
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        if let Some(&until) = guard.get(addon_id) {
            if until > now {
                return true;
            }
            guard.remove(addon_id);
        }
        false
    }

    /// Marks an add-on as temporarily unreachable for `ADDON_NETWORK_COOLDOWN_SECS` (120s).
    pub fn mark_network_cooldown(&self, addon_id: &str) {
        let mut guard = self
            .cooldowns
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard.insert(
            addon_id.to_string(),
            Instant::now() + Duration::from_secs(ADDON_NETWORK_COOLDOWN_SECS),
        );
    }

    /// Clears any active network cooldown for an add-on (e.g. after a successful lookup).
    pub fn clear_network_cooldown(&self, addon_id: &str) {
        let mut guard = self
            .cooldowns
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard.remove(addon_id);
    }

    fn get_or_create_client(&self, base_url: &str) -> CoreResult<AddonClient> {
        let mut guard = self.clients.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = guard.get(base_url) {
            return Ok(existing.clone());
        }
        let client = AddonClient::new(base_url)?;
        guard.insert(base_url.to_string(), client.clone());
        Ok(client)
    }

    /// Resolves a track across enabled add-ons in priority order without falling back to YouTube Music,
    /// returning a structured `AddonLookupOutcome` (`Resolved`, `Skipped`, `AddonNoMatch`, or `AddonNetworkFailed`).
    pub async fn resolve_addons_with_status(
        &self,
        track: &Track,
        output_supports_lossless: bool,
        force_addon_lookup: bool,
    ) -> CoreResult<AddonLookupOutcome> {
        if !force_addon_lookup {
            let mode = self.db.get_addon_resolution_mode().unwrap_or_default();
            if mode != AddonResolutionMode::BeforePlay {
                return Ok(AddonLookupOutcome::Skipped);
            }
        }

        let enabled_addons = self.db.list_enabled_addons().unwrap_or_default();
        if enabled_addons.is_empty() {
            return Ok(AddonLookupOutcome::Skipped);
        }

        let mut last_error: Option<CoreError> = None;
        let mut last_network_message: Option<String> = None;
        let mut any_network_failure = false;
        let mut any_clean_miss = false;
        let mut any_eligible = false;

        for addon in enabled_addons {
            if addon.capabilities.check_valid_lossless && !output_supports_lossless {
                tracing::debug!(
                    addon_id = %addon.id,
                    "Skipping checkValidLossless add-on because output device is not lossless"
                );
                continue;
            }
            any_eligible = true;

            if !force_addon_lookup && self.is_in_network_cooldown(&addon.id) {
                any_network_failure = true;
                last_network_message = Some(format!(
                    "Add-on '{}' skipped during {}s network cooldown",
                    addon.name, ADDON_NETWORK_COOLDOWN_SECS
                ));
                tracing::debug!(
                    addon_id = %addon.id,
                    cooldown_secs = ADDON_NETWORK_COOLDOWN_SECS,
                    "Skipping add-on currently in temporary network cooldown"
                );
                continue;
            }

            if force_addon_lookup {
                self.clear_network_cooldown(&addon.id);
            }

            match self.try_addon(&addon, track).await {
                Ok(Some(resolved)) => {
                    self.clear_network_cooldown(&addon.id);
                    return Ok(AddonLookupOutcome::Resolved(resolved));
                }
                Ok(None) => {
                    any_clean_miss = true;
                    tracing::debug!(addon_id = %addon.id, title = %track.title, "Add-on returned no matching candidate");
                }
                Err(err) => {
                    let redacted_err = redact_sensitive_urls(&err.to_string());
                    if is_network_or_timeout_error(&err) {
                        self.mark_network_cooldown(&addon.id);
                        any_network_failure = true;
                        last_network_message = Some(redacted_err.clone());
                    }
                    tracing::warn!(addon_id = %addon.id, err = %redacted_err, "Add-on failed; continuing to next source");
                    last_error = Some(err);
                }
            }
        }

        if force_addon_lookup && !any_clean_miss {
            if let Some(err) = last_error {
                return Err(err);
            }
        }

        if !any_eligible {
            return Ok(AddonLookupOutcome::Skipped);
        }

        if any_network_failure && !any_clean_miss {
            return Ok(AddonLookupOutcome::AddonNetworkFailed {
                message: last_network_message
                    .unwrap_or_else(|| "Add-on network request failed".to_string()),
            });
        }

        if any_network_failure {
            return Ok(AddonLookupOutcome::AddonNetworkFailed {
                message: last_network_message
                    .unwrap_or_else(|| "Add-on network request failed".to_string()),
            });
        }

        Ok(AddonLookupOutcome::AddonNoMatch)
    }

    /// Resolves a track across enabled add-ons in priority order without falling back to YouTube Music.
    ///
    /// When `force_addon_lookup` is `false`, this respects the persisted `AddonResolutionMode`
    /// (returning `Ok(None)` unless mode is `BeforePlay`). When `force_addon_lookup` is `true`
    /// (such as manual on-demand lossless upgrade), enabled add-ons are always queried.
    pub async fn resolve_addons_only(
        &self,
        track: &Track,
        output_supports_lossless: bool,
        force_addon_lookup: bool,
    ) -> CoreResult<Option<ResolvedSource>> {
        match self
            .resolve_addons_with_status(track, output_supports_lossless, force_addon_lookup)
            .await?
        {
            AddonLookupOutcome::Resolved(resolved) => Ok(Some(resolved)),
            AddonLookupOutcome::Skipped
            | AddonLookupOutcome::AddonNoMatch
            | AddonLookupOutcome::AddonNetworkFailed { .. } => Ok(None),
        }
    }

    /// Resolves a track directly via YouTube Music InnerTube without querying external add-ons.
    pub async fn resolve_innertube_only(&self, track: &Track) -> CoreResult<ResolvedSource> {
        let yt_stream = self
            .innertube
            .resolve_stream_detailed(&track.video_id)
            .await?;
        Ok(ResolvedSource::InnerTube(yt_stream))
    }

    /// Resolves a track through enabled add-ons in priority order, with automatic InnerTube fallback.
    pub async fn resolve_track(
        &self,
        track: &Track,
        output_supports_lossless: bool,
    ) -> CoreResult<ResolvedSource> {
        if let Some(resolved) = self
            .resolve_addons_only(track, output_supports_lossless, false)
            .await?
        {
            return Ok(resolved);
        }

        // Seamless automatic fallback to YouTube Music InnerTube
        self.resolve_innertube_only(track).await
    }

    async fn try_addon(
        &self,
        addon: &AddonConfig,
        target: &Track,
    ) -> CoreResult<Option<ResolvedSource>> {
        let client = self.get_or_create_client(&addon.base_url)?;
        let queries = build_queries(&target.title, &target.artist);
        if queries.is_empty() {
            return Ok(None);
        }

        let mut extra_params = Vec::new();
        if let Some(q) = addon.picked_quality.as_deref() {
            extra_params.push(("quality".to_string(), q.to_string()));
        } else {
            match client.identify().await {
                Ok(manifest) => {
                    extra_params = manifest.settings_for_tier(
                        AddonQualityTier::Lossless,
                        addon.picked_quality.as_deref(),
                        false,
                    );
                }
                Err(err) if is_network_or_timeout_error(&err) => {
                    self.mark_network_cooldown(&addon.id);
                    return Err(err);
                }
                Err(_) => {}
            }
        }

        let mut best_match: Option<(AddonTrack, i32)> = None;
        let mut last_search_err: Option<CoreError> = None;
        let mut any_search_ok = false;
        for q in &queries {
            let candidates = match client
                .search_with_params(
                    q,
                    Some(&target.title),
                    Some(&target.artist),
                    target.album_name.as_deref(),
                    target.duration_ms,
                    &extra_params,
                )
                .await
            {
                Ok(c) => {
                    any_search_ok = true;
                    c
                }
                Err(err) => {
                    let is_net = is_network_or_timeout_error(&err);
                    let redacted_err = redact_sensitive_urls(&err.to_string());
                    tracing::warn!(
                        addon_id = %addon.id,
                        query = %q,
                        is_network_error = is_net,
                        err = %redacted_err,
                        "Add-on search query failed"
                    );
                    last_search_err = Some(err);
                    if is_net {
                        self.mark_network_cooldown(&addon.id);
                        break;
                    }
                    continue;
                }
            };
            if let Some((idx, score)) =
                TrackMatcher::pick_best(target, &candidates, &self.match_config)
            {
                if best_match.as_ref().is_none_or(|(_, s)| score > *s) {
                    best_match = Some((candidates[idx].clone(), score));
                }
                // Strong match — no need to run fallback query
                if score >= 140 {
                    break;
                }
            }
        }

        if !any_search_ok {
            if let Some(err) = last_search_err {
                return Err(err);
            }
        }

        let Some((matched, _score)) = best_match else {
            return Ok(None);
        };

        // Resolve stream URL (short-circuit if search row already provides valid streamURL)
        let stream_desc = if let Some(direct_url) = matched
            .stream_url
            .as_deref()
            .filter(|u| !u.trim().is_empty())
        {
            AddonStream {
                url: direct_url.to_string(),
                format: matched.format.clone(),
                quality: matched.audio_quality.clone(),
                stream_quality: String::new(),
                audio_quality: matched.audio_quality.clone(),
                codec: None,
                file_codec: None,
                container: None,
                container_format: None,
                manifest: None,
                media_type: None,
                mime_type: None,
                encrypted: None,
                sample_rate: None,
                bit_depth: None,
                bitrate: None,
                audio_mode: matched.audio_mode.clone(),
                audio_modes: matched.audio_modes.clone(),
                error: None,
            }
        } else {
            match client.stream_with_params(&matched.id, &extra_params).await? {
                Some(s) => s,
                None => return Ok(None),
            }
        };

        if !stream_desc.is_valid_playable() {
            return Ok(None);
        }

        let validated_stream_url = Url::parse(stream_desc.url.trim())
            .map_err(|e| CoreError::Addon(format!("Invalid add-on stream URL: {e}")))?;
        validate_public_http_url_and_dns(&validated_stream_url).await?;

        let transport = stream_desc.transport();
        let mut audio_format = stream_desc.to_audio_format_info(&addon.name);

        if addon.capabilities.check_valid_lossless {
            if transport != StreamTransport::Progressive {
                return Ok(None);
            }
            let header_bytes = self.fetch_header_bytes(validated_stream_url.as_str()).await?;
            let ext_hint = if !stream_desc.format.is_empty() {
                Some(stream_desc.format.as_str())
            } else {
                None
            };
            audio_format = verify_lossless_header(&header_bytes, ext_hint, &addon.name)?;
        }

        let sanitized_headers = sanitize_stream_headers(&HashMap::new());

        Ok(Some(ResolvedSource::Addon {
            addon_id: addon.id.clone(),
            addon_name: addon.name.clone(),
            matched_track: matched,
            stream_url: validated_stream_url.to_string(),
            transport,
            audio_format,
            headers: sanitized_headers,
        }))
    }

    async fn fetch_header_bytes(&self, url: &str) -> CoreResult<Vec<u8>> {
        let mut current_url = Url::parse(url.trim())
            .map_err(|e| CoreError::Addon(format!("Invalid lossless probe URL: {e}")))?;
        validate_public_http_url_and_dns(&current_url).await?;

        let mut resp = 'redirects: {
            for _hop in 0..=MAX_PROBE_REDIRECTS {
                let resp = self
                    .probe_http
                    .get(current_url.clone())
                    .header(USER_AGENT, concat!("BitChord/v", env!("CARGO_PKG_VERSION")))
                    .header(RANGE, "bytes=0-65535")
                    .send()
                    .await?;
                if resp.status().is_redirection() {
                    if let Some(loc) = resp.headers().get(LOCATION).and_then(|v| v.to_str().ok()) {
                        let next_url = current_url.join(loc).map_err(|e| {
                            CoreError::Addon(format!("Invalid lossless probe redirect URL: {e}"))
                        })?;
                        validate_public_http_url_and_dns(&next_url).await?;
                        current_url = next_url;
                        continue;
                    }
                }
                break 'redirects resp;
            }
            return Err(CoreError::Addon(
                "Too many redirects during lossless header probe".to_string(),
            ));
        };

        if !resp.status().is_success() {
            return Err(CoreError::Addon(format!(
                "Lossless header probe failed with HTTP {}",
                resp.status()
            )));
        }

        let mut buf = Vec::with_capacity(MAX_PROBE_BYTES.min(65_536));
        while let Some(chunk) = resp.chunk().await? {
            let remaining = MAX_PROBE_BYTES.saturating_sub(buf.len());
            if remaining == 0 {
                break;
            }
            let take = chunk.len().min(remaining);
            buf.extend_from_slice(&chunk[..take]);
            if buf.len() >= MAX_PROBE_BYTES {
                break;
            }
        }
        Ok(buf)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn test_addon_stream_normalization_and_drm_rejection() {
        let drm_stream = AddonStream {
            url: "https://cdn.example.com/track.flac".to_string(),
            format: "flac".to_string(),
            quality: "24-bit / 96 kHz".to_string(),
            stream_quality: String::new(),
            audio_quality: "HI_RES_LOSSLESS".to_string(),
            codec: Some("flac".to_string()),
            file_codec: None,
            container: Some("flac".to_string()),
            container_format: None,
            manifest: Some("none".to_string()),
            media_type: None,
            mime_type: Some("audio/flac".to_string()),
            encrypted: Some(json!(true)),
            sample_rate: Some(96.0),
            bit_depth: None,
            bitrate: Some(1411000.0),
            audio_mode: None,
            audio_modes: vec![],
            error: None,
        };

        assert!(drm_stream.is_encrypted());
        assert!(!drm_stream.is_valid_playable());
        assert_eq!(drm_stream.normalized_sample_rate_hz(), Some(96_000));
        assert_eq!(drm_stream.normalized_bit_depth(), Some(24));
        assert_eq!(drm_stream.normalized_bitrate_kbps(), Some(1411));
        assert_eq!(drm_stream.transport(), StreamTransport::Progressive);
    }

    #[test]
    fn test_addon_stream_transport_detection() {
        let mut s = AddonStream {
            url: "https://cdn.example.com/playlist.m3u8".to_string(),
            format: "hls".to_string(),
            quality: String::new(),
            stream_quality: String::new(),
            audio_quality: String::new(),
            codec: None,
            file_codec: None,
            container: None,
            container_format: None,
            manifest: Some("application/vnd.apple.mpegurl".to_string()),
            media_type: None,
            mime_type: None,
            encrypted: Some(json!("none")),
            sample_rate: None,
            bit_depth: None,
            bitrate: None,
            audio_mode: None,
            audio_modes: vec![],
            error: None,
        };
        assert!(!s.is_encrypted());
        assert!(s.is_valid_playable());
        assert_eq!(s.transport(), StreamTransport::Hls);

        s.manifest = Some("application/dash+xml".to_string());
        assert_eq!(s.transport(), StreamTransport::Dash);
    }

    #[tokio::test]
    async fn test_addon_network_cooldown_short_circuits_lookup() {
        use crate::models::{AddonCapabilityFlags, QueueTier};

        let db = Arc::new(Database::open_in_memory().unwrap());
        let addon = AddonConfig {
            id: "com.test.flaky".to_string(),
            name: "Flaky Lossless".to_string(),
            base_url: "http://127.0.0.1:9".to_string(),
            version: "1.0.0".to_string(),
            description: String::new(),
            enabled: true,
            priority: 0,
            capabilities: AddonCapabilityFlags::default(),
            quality_options_json: "[]".to_string(),
            picked_quality: Some("LOSSLESS".to_string()),
        };
        db.upsert_addon(&addon).unwrap();
        db.set_addon_resolution_mode(AddonResolutionMode::BeforePlay)
            .unwrap();

        let innertube = InnerTubeClient::new().unwrap();
        let resolver = SourceResolver::new(Arc::clone(&db), innertube).unwrap();

        assert!(!resolver.is_in_network_cooldown(&addon.id));
        resolver.mark_network_cooldown(&addon.id);
        assert!(resolver.is_in_network_cooldown(&addon.id));

        let track = Track {
            video_id: "vid123".to_string(),
            title: "Test Track".to_string(),
            artist: "Test Artist".to_string(),
            artists: Vec::new(),
            album_id: None,
            album_name: None,
            duration_ms: Some(180_000),
            thumbnail_url: None,
            is_video: false,
            is_explicit: None,
            queue_tier: QueueTier::Context,
            queue_entry_id: None,
            playback_source: None,
        };

        let started = Instant::now();
        let outcome = resolver
            .resolve_addons_with_status(&track, true, false)
            .await
            .unwrap();
        assert!(started.elapsed() < Duration::from_secs(1));
        assert!(matches!(
            outcome,
            AddonLookupOutcome::AddonNetworkFailed { .. }
        ));

        resolver.clear_network_cooldown(&addon.id);
        assert!(!resolver.is_in_network_cooldown(&addon.id));
    }

    #[test]
    fn test_sanitize_stream_headers_allowlist() {
        let mut raw = HashMap::new();
        raw.insert("User-Agent".to_string(), "BitChord/0.1".to_string());
        raw.insert("referer".to_string(), "https://music.example.com/".to_string());
        raw.insert("ORIGIN".to_string(), "https://music.example.com".to_string());
        raw.insert("Accept".to_string(), "audio/flac".to_string());
        raw.insert("Accept-Language".to_string(), "en-US".to_string());
        raw.insert("Range".to_string(), "bytes=0-1023".to_string());

        // Forbidden / credential / injection headers
        raw.insert("Authorization".to_string(), "Bearer secret-token".to_string());
        raw.insert("cookie".to_string(), "session=abc123".to_string());
        raw.insert("Host".to_string(), "internal.local".to_string());
        raw.insert("X-Forwarded-For".to_string(), "127.0.0.1".to_string());
        raw.insert("X-Custom-Header".to_string(), "value".to_string());

        let sanitized = sanitize_stream_headers(&raw);
        assert_eq!(sanitized.len(), 6);
        assert_eq!(sanitized.get("User-Agent").map(String::as_str), Some("BitChord/0.1"));
        assert_eq!(sanitized.get("referer").map(String::as_str), Some("https://music.example.com/"));
        assert_eq!(sanitized.get("ORIGIN").map(String::as_str), Some("https://music.example.com"));
        assert_eq!(sanitized.get("Accept").map(String::as_str), Some("audio/flac"));
        assert_eq!(sanitized.get("Accept-Language").map(String::as_str), Some("en-US"));
        assert_eq!(sanitized.get("Range").map(String::as_str), Some("bytes=0-1023"));

        assert!(!sanitized.contains_key("Authorization"));
        assert!(!sanitized.contains_key("cookie"));
        assert!(!sanitized.contains_key("Host"));
        assert!(!sanitized.contains_key("X-Forwarded-For"));
        assert!(!sanitized.contains_key("X-Custom-Header"));
    }

    #[test]
    fn test_addon_stream_rejects_ssrf_urls() {
        for bad_url in [
            "http://127.0.0.1/track.flac",
            "http://169.254.169.254/latest/meta-data/",
            "http://192.168.1.1/track.flac",
            "http://localhost:8080/track.flac",
        ] {
            let stream = AddonStream {
                url: bad_url.to_string(),
                format: "flac".to_string(),
                quality: String::new(),
                stream_quality: String::new(),
                audio_quality: String::new(),
                codec: None,
                file_codec: None,
                container: None,
                container_format: None,
                manifest: None,
                media_type: None,
                mime_type: None,
                encrypted: None,
                sample_rate: None,
                bit_depth: None,
                bitrate: None,
                audio_mode: None,
                audio_modes: vec![],
                error: None,
            };
            assert!(
                !stream.is_valid_playable(),
                "expected SSRF stream URL to be rejected: {bad_url}"
            );
        }
    }
}
