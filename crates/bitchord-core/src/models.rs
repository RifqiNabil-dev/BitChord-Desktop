use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One credited artist on a track or release.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistRef {
    pub name: String,
    pub browse_id: Option<String>,
}

/// Queue tier invariant matching BitChord's three-tier timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum QueueTier {
    UserQueue,
    Context,
    Autoplay,
}

/// Playable track metadata shared across InnerTube, add-ons, and storage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub artists: Vec<ArtistRef>,
    pub album_id: Option<String>,
    pub album_name: Option<String>,
    pub duration_ms: Option<u64>,
    pub thumbnail_url: Option<String>,
    pub is_video: bool,
    pub is_explicit: Option<bool>,
    pub queue_tier: QueueTier,
    pub queue_entry_id: Option<String>,
    pub playback_source: Option<String>,
}

/// Thread-safe playback lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlaybackStatus {
    Playing,
    Paused,
    Buffering,
    Stopped,
}

/// Audio stream telemetry measured from the decoder or reported by a source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioFormatInfo {
    pub codec: String,
    pub sample_rate_hz: Option<u32>,
    pub bit_depth: Option<u8>,
    pub bitrate_kbps: Option<u32>,
    pub channels: Option<u8>,
    pub source_name: String,
    pub is_lossless: bool,
    pub is_hi_res: bool,
}

impl AudioFormatInfo {
    /// Returns a human-readable quality badge label (e.g. `FLAC 24-bit/96kHz`).
    pub fn badge_label(&self) -> String {
        if self.is_lossless {
            match (self.bit_depth, self.sample_rate_hz) {
                (Some(bits), Some(hz)) => {
                    let khz = format!("{:.1}", hz as f32 / 1000.0);
                    let khz_clean = khz.trim_end_matches(".0");
                    format!("{} {}-bit/{}kHz", self.codec.to_uppercase(), bits, khz_clean)
                }
                _ => self.codec.to_uppercase(),
            }
        } else if let Some(kbps) = self.bitrate_kbps {
            format!("{} {}kbps", self.codec.to_uppercase(), kbps)
        } else {
            self.codec.to_uppercase()
        }
    }
}

/// Snapshot of current player state emitted to CLI/UI listeners.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackState {
    pub status: PlaybackStatus,
    pub current_track: Option<Track>,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub volume: f32,
    pub muted: bool,
    pub crossfade_seconds: f32,
    pub audio_format: Option<AudioFormatInfo>,
}

impl Default for PlaybackState {
    fn default() -> Self {
        Self {
            status: PlaybackStatus::Stopped,
            current_track: None,
            position_ms: 0,
            duration_ms: 0,
            volume: 1.0,
            muted: false,
            crossfade_seconds: 0.0,
            audio_format: None,
        }
    }
}

/// One selectable option in an add-on's manifest `settings[]` entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonSettingOption {
    pub value: Option<Value>,
    pub label: Option<Value>,
}

/// Declared setting entry in an add-on's `manifest.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonSetting {
    #[serde(default)]
    pub key: String,
    pub default: Option<Value>,
    #[serde(default)]
    pub options: Vec<AddonSettingOption>,
}

/// Normalized capability flags parsed flexibly from JSON booleans or `0`/`1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonCapabilityFlags {
    pub allow_downloads: bool,
    pub check_valid_lossless: bool,
    pub bitchord_auth: bool,
}

impl Default for AddonCapabilityFlags {
    fn default() -> Self {
        Self {
            allow_downloads: true,
            check_valid_lossless: false,
            bitchord_auth: false,
        }
    }
}

/// Remote HTTP/JSON add-on manifest (`GET <base_url>/manifest.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonManifest {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub resources: Vec<String>,
    #[serde(default)]
    pub settings: Vec<AddonSetting>,
    pub allow_downloads: Option<Value>,
    pub check_valid_lossless: Option<Value>,
    pub bitchord_auth: Option<Value>,
}

/// Stored add-on configuration persisted in SQLite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonConfig {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub version: String,
    pub description: String,
    pub enabled: bool,
    pub priority: i32,
    pub capabilities: AddonCapabilityFlags,
    pub quality_options_json: String,
    pub picked_quality: Option<String>,
}

/// Track row returned by `GET <base_url>/search`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonTrack {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub album: String,
    pub duration: Option<f64>,
    #[serde(rename = "artworkURL")]
    pub artwork_url: Option<String>,
    #[serde(rename = "albumArtworkURL")]
    pub album_artwork_url: Option<String>,
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub audio_quality: String,
    pub audio_mode: Option<String>,
    #[serde(default)]
    pub audio_modes: Vec<String>,
    pub atmos: Option<bool>,
    #[serde(rename = "streamURL")]
    pub stream_url: Option<String>,
}

/// Stream descriptor returned by `GET <base_url>/stream/{id}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonStream {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub quality: String,
    #[serde(default)]
    pub stream_quality: String,
    #[serde(default)]
    pub audio_quality: String,
    pub codec: Option<String>,
    pub file_codec: Option<String>,
    pub container: Option<String>,
    pub container_format: Option<String>,
    pub manifest: Option<String>,
    pub media_type: Option<String>,
    pub mime_type: Option<String>,
    pub encrypted: Option<Value>,
    pub sample_rate: Option<f64>,
    pub bit_depth: Option<f64>,
    pub bitrate: Option<f64>,
    pub audio_mode: Option<String>,
    #[serde(default)]
    pub audio_modes: Vec<String>,
    pub error: Option<String>,
}

/// Word/syllable timing span inside a synced lyric line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricSyllable {
    pub text: String,
    pub start_ms: u64,
    pub end_ms: u64,
}

/// Single line of lyrics with optional word-synced spans.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricLine {
    pub text: String,
    pub start_ms: Option<u64>,
    pub end_ms: Option<u64>,
    pub syllables: Vec<LyricSyllable>,
    pub is_backing: bool,
    pub agent: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LyricSyncType {
    WordSynced,
    LineSynced,
    Plain,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricDocument {
    pub provider: String,
    pub sync_type: LyricSyncType,
    pub lines: Vec<LyricLine>,
    pub raw_ttml: Option<String>,
}

/// RGB color triplet extracted from cover art.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RgbColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl RgbColor {
    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

/// Dominant color palette extracted from album artwork (3-4 colors).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaletteColors {
    pub colors: Vec<RgbColor>,
    pub hex_colors: Vec<String>,
}
