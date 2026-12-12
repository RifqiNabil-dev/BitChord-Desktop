use std::collections::HashMap;

use rand::seq::SliceRandom;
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

/// Queue repeat mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

fn default_autoplay_enabled() -> bool {
    true
}

/// Three-tier playback queue (`UserQueue`, `Context`, `Autoplay`) preserving BitChord invariants.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueTimeline {
    pub tracks: Vec<Track>,
    pub current_index: Option<usize>,
    pub repeat_mode: RepeatMode,
    pub shuffle_enabled: bool,
    #[serde(default = "default_autoplay_enabled")]
    pub autoplay_enabled: bool,
    #[serde(default)]
    pub playing_from: Option<String>,
    /// Original order of upcoming queue entry keys saved before shuffling,
    /// used to restore remaining unplayed tracks when shuffle is disabled.
    #[serde(skip)]
    original_upcoming_order: Option<Vec<String>>,
}

impl Default for QueueTimeline {
    fn default() -> Self {
        Self {
            tracks: Vec::new(),
            current_index: None,
            repeat_mode: RepeatMode::Off,
            shuffle_enabled: false,
            autoplay_enabled: true,
            playing_from: None,
            original_upcoming_order: None,
        }
    }
}

impl QueueTimeline {
    pub fn new() -> Self {
        Self::default()
    }

    /// Recomputes `playing_from` from the currently playing track's context label,
    /// falling back to album name or track title.
    pub fn sync_playing_from(&mut self) {
        self.playing_from = self.current_track().map(|t| {
            t.playback_source
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    t.album_name
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                })
                .unwrap_or(t.title.as_str())
                .to_string()
        });
    }

    /// Assigns an immutable `queue_entry_id` (UUID v4) once when entering the queue.
    pub fn as_queue_entry(mut track: Track, tier: QueueTier) -> Track {
        track.queue_tier = tier;
        if track.queue_entry_id.is_none() {
            track.queue_entry_id = Some(uuid::Uuid::new_v4().to_string());
        }
        track
    }

    fn upcoming_user_queue(&self) -> Vec<Track> {
        let Some(idx) = self.current_index else {
            return Vec::new();
        };
        if idx + 1 >= self.tracks.len() {
            return Vec::new();
        }
        self.tracks[idx + 1..]
            .iter()
            .filter(|t| t.queue_tier == QueueTier::UserQueue)
            .cloned()
            .collect()
    }

    /// Starts a new Context queue (`Album`/`Playlist`/`Artist`):
    /// `[Preceding Context] + [Selected] + [Preserved USER_QUEUE] + [Following Context]`.
    pub fn start_context(
        &mut self,
        context_tracks: Vec<Track>,
        selected_index: usize,
        source_title: Option<&str>,
    ) {
        if context_tracks.is_empty() {
            self.tracks.clear();
            self.current_index = None;
            self.shuffle_enabled = false;
            self.original_upcoming_order = None;
            self.sync_playing_from();
            return;
        }
        let preserved = self.upcoming_user_queue();
        let entries: Vec<Track> = context_tracks
            .into_iter()
            .map(|mut t| {
                if let Some(src) = source_title {
                    t.playback_source = Some(src.to_string());
                }
                Self::as_queue_entry(t, QueueTier::Context)
            })
            .collect();

        let safe_idx = selected_index.min(entries.len() - 1);
        let mut timeline = Vec::with_capacity(entries.len() + preserved.len());
        timeline.extend_from_slice(&entries[..=safe_idx]);
        timeline.extend(preserved);
        timeline.extend_from_slice(&entries[safe_idx + 1..]);

        self.tracks = timeline;
        self.current_index = Some(safe_idx);
        self.shuffle_enabled = false;
        self.original_upcoming_order = None;
        self.sync_playing_from();
    }

    /// Starts a one-off track: `[Tapped (Context)] + [Preserved USER_QUEUE]`.
    pub fn start_one_off(&mut self, mut track: Track, source_title: Option<&str>) {
        let preserved = self.upcoming_user_queue();
        if let Some(src) = source_title {
            track.playback_source = Some(src.to_string());
        }
        let entry = Self::as_queue_entry(track, QueueTier::Context);
        let mut timeline = Vec::with_capacity(1 + preserved.len());
        timeline.push(entry);
        timeline.extend(preserved);
        self.tracks = timeline;
        self.current_index = Some(0);
        self.shuffle_enabled = false;
        self.original_upcoming_order = None;
        self.sync_playing_from();
    }

    /// Inserts a track at the head of `UserQueue` (immediately after `current_index`).
    pub fn play_next(&mut self, track: Track) {
        let entry = Self::as_queue_entry(track, QueueTier::UserQueue);
        let insert_at = self
            .current_index
            .map(|i| (i + 1).min(self.tracks.len()))
            .unwrap_or(0);
        self.tracks.insert(insert_at, entry);
        if self.current_index.is_none() {
            self.current_index = Some(0);
        }
    }

    /// Inserts a track at the tail of `UserQueue` (ahead of `Context` and `Autoplay`).
    pub fn add_to_queue(&mut self, track: Track) {
        let entry = Self::as_queue_entry(track, QueueTier::UserQueue);
        let start = self
            .current_index
            .map(|i| (i + 1).min(self.tracks.len()))
            .unwrap_or(0);
        let insert_at = (start..self.tracks.len())
            .find(|&i| self.tracks[i].queue_tier != QueueTier::UserQueue)
            .unwrap_or(self.tracks.len());
        self.tracks.insert(insert_at, entry);
        if self.current_index.is_none() {
            self.current_index = Some(0);
        }
    }

    /// Appends `Autoplay` tracks at the end of the timeline.
    pub fn append_autoplay(&mut self, tracks: Vec<Track>) {
        for t in tracks {
            self.tracks.push(Self::as_queue_entry(t, QueueTier::Autoplay));
        }
    }

    /// Enables or disables AutoPlay. When disabled, removes upcoming `Autoplay` entries.
    pub fn set_autoplay_enabled(&mut self, enabled: bool) {
        self.autoplay_enabled = enabled;
        if !enabled {
            self.clear_upcoming_autoplay();
        }
    }

    /// Returns the number of upcoming `Autoplay` tracks after `current_index`.
    pub fn upcoming_autoplay_count(&self) -> usize {
        let start = self.current_index.map(|i| i + 1).unwrap_or(0);
        if start >= self.tracks.len() {
            return 0;
        }
        self.tracks[start..]
            .iter()
            .filter(|t| t.queue_tier == QueueTier::Autoplay)
            .count()
    }

    /// Removes all upcoming `Autoplay` items (entries after `current_index`).
    pub fn clear_upcoming_autoplay(&mut self) -> usize {
        let start = self.current_index.map(|i| i + 1).unwrap_or(0);
        if start >= self.tracks.len() {
            return 0;
        }
        let before = self.tracks.len();
        let mut idx = 0usize;
        self.tracks.retain(|t| {
            let keep = idx < start || t.queue_tier != QueueTier::Autoplay;
            idx += 1;
            keep
        });
        before - self.tracks.len()
    }

    /// Replaces upcoming `Autoplay` items with `tracks`.
    pub fn replace_upcoming_autoplay(&mut self, tracks: Vec<Track>) {
        self.clear_upcoming_autoplay();
        self.append_autoplay(tracks);
    }

    /// Returns the set of all non-empty `video_id`s currently present in the queue
    /// (current track, `UserQueue`, `Context`, and `Autoplay`).
    pub fn existing_video_ids(&self) -> std::collections::HashSet<String> {
        self.tracks
            .iter()
            .map(|t| t.video_id.trim().to_string())
            .filter(|id| !id.is_empty())
            .collect()
    }

    pub fn current_track(&self) -> Option<&Track> {
        self.current_index.and_then(|i| self.tracks.get(i))
    }

    /// Peeks the next track that should be pre-buffered in the Standby Deck.
    pub fn peek_next(&self) -> Option<&Track> {
        let idx = self.current_index?;
        match self.repeat_mode {
            RepeatMode::One => self.tracks.get(idx),
            RepeatMode::Off => {
                let next = self.tracks.get(idx + 1)?;
                if next.queue_tier == QueueTier::Autoplay && !self.autoplay_enabled {
                    None
                } else {
                    Some(next)
                }
            }
            RepeatMode::All => {
                if let Some(next) = self.tracks.get(idx + 1) {
                    if next.queue_tier != QueueTier::Autoplay {
                        return Some(next);
                    }
                }
                self.tracks
                    .iter()
                    .find(|t| {
                        t.queue_tier != QueueTier::UserQueue && t.queue_tier != QueueTier::Autoplay
                    })
                    .or_else(|| {
                        self.tracks
                            .iter()
                            .find(|t| t.queue_tier != QueueTier::UserQueue)
                    })
                    .or_else(|| self.tracks.first())
            }
        }
    }

    /// Advances to the next track; under `RepeatMode::All`, prunes played `UserQueue` items on wrap.
    pub fn advance_next(&mut self) -> Option<&Track> {
        let idx = self.current_index?;
        match self.repeat_mode {
            RepeatMode::One => self.tracks.get(idx),
            RepeatMode::Off => {
                if let Some(next) = self.tracks.get(idx + 1) {
                    if next.queue_tier == QueueTier::Autoplay && !self.autoplay_enabled {
                        return None;
                    }
                    self.current_index = Some(idx + 1);
                    self.sync_playing_from();
                    self.tracks.get(idx + 1)
                } else {
                    None
                }
            }
            RepeatMode::All => {
                if idx + 1 < self.tracks.len()
                    && self.tracks[idx + 1].queue_tier != QueueTier::Autoplay
                {
                    self.current_index = Some(idx + 1);
                    self.sync_playing_from();
                    self.tracks.get(idx + 1)
                } else {
                    // Prune played USER_QUEUE entries when looping under Repeat All.
                    self.tracks.retain(|t| t.queue_tier != QueueTier::UserQueue);
                    if self.tracks.is_empty() {
                        self.current_index = None;
                        self.sync_playing_from();
                        None
                    } else {
                        self.current_index = Some(0);
                        self.sync_playing_from();
                        self.tracks.first()
                    }
                }
            }
        }
    }

    pub fn advance_previous(&mut self) -> Option<&Track> {
        let idx = self.current_index?;
        if idx > 0 {
            self.current_index = Some(idx - 1);
            self.sync_playing_from();
            self.tracks.get(idx - 1)
        } else if self.repeat_mode == RepeatMode::All && !self.tracks.is_empty() {
            let last = self.tracks.len() - 1;
            self.current_index = Some(last);
            self.sync_playing_from();
            self.tracks.get(last)
        } else {
            self.tracks.first()
        }
    }

    /// Jumps to `target_index` while enforcing BitChord's 3-tier jump invariants.
    pub fn jump_to(&mut self, target_index: usize) -> Option<&Track> {
        let cur = self.current_index?;
        if target_index >= self.tracks.len() {
            return None;
        }
        if target_index <= cur {
            self.current_index = Some(target_index);
            self.sync_playing_from();
            return self.tracks.get(target_index);
        }

        match self.tracks[target_index].queue_tier {
            QueueTier::Context => {
                let crossed_uq: Vec<usize> = ((cur + 1)..target_index)
                    .filter(|&i| self.tracks[i].queue_tier == QueueTier::UserQueue)
                    .collect();
                if crossed_uq.is_empty() {
                    self.current_index = Some(target_index);
                } else {
                    let mut rebuilt = Vec::with_capacity(self.tracks.len());
                    rebuilt.extend_from_slice(&self.tracks[..=cur]);
                    for track in &self.tracks[(cur + 1)..target_index] {
                        if track.queue_tier == QueueTier::Context {
                            rebuilt.push(track.clone());
                        }
                    }
                    let new_target = rebuilt.len();
                    rebuilt.push(self.tracks[target_index].clone());
                    for &i in &crossed_uq {
                        rebuilt.push(self.tracks[i].clone());
                    }
                    for track in &self.tracks[(target_index + 1)..] {
                        if track.queue_tier == QueueTier::UserQueue {
                            rebuilt.push(track.clone());
                        }
                    }
                    for track in &self.tracks[(target_index + 1)..] {
                        if track.queue_tier != QueueTier::UserQueue {
                            rebuilt.push(track.clone());
                        }
                    }
                    self.tracks = rebuilt;
                    self.current_index = Some(new_target);
                }
            }
            QueueTier::UserQueue => {
                // Prune bypassed manual queue items between cur and target.
                let mut rebuilt = Vec::with_capacity(self.tracks.len());
                rebuilt.extend_from_slice(&self.tracks[..=cur]);
                let new_target = rebuilt.len();
                rebuilt.extend_from_slice(&self.tracks[target_index..]);
                self.tracks = rebuilt;
                self.current_index = Some(new_target);
            }
            QueueTier::Autoplay => {
                // Promote target to Context and keep future UserQueue right behind it.
                let mut target = self.tracks[target_index].clone();
                target.queue_tier = QueueTier::Context;
                let future_uq: Vec<Track> = self.tracks[cur + 1..]
                    .iter()
                    .filter(|t| t.queue_tier == QueueTier::UserQueue)
                    .cloned()
                    .collect();
                let tail_autoplay: Vec<Track> = self.tracks[target_index + 1..]
                    .iter()
                    .filter(|t| t.queue_tier == QueueTier::Autoplay)
                    .cloned()
                    .collect();
                let mut rebuilt = Vec::new();
                rebuilt.extend_from_slice(&self.tracks[..=cur]);
                let new_target = rebuilt.len();
                rebuilt.push(target);
                rebuilt.extend(future_uq);
                rebuilt.extend(tail_autoplay);
                self.tracks = rebuilt;
                self.current_index = Some(new_target);
            }
        }
        self.sync_playing_from();
        self.current_index.and_then(|i| self.tracks.get(i))
    }

    /// Removes a track from the queue by its immutable `queue_entry_id`.
    /// Adjusts `current_index` so playback position remains consistent.
    pub fn remove_item(&mut self, queue_entry_id: &str) -> bool {
        let Some(pos) = self
            .tracks
            .iter()
            .position(|t| t.queue_entry_id.as_deref() == Some(queue_entry_id))
        else {
            return false;
        };

        self.tracks.remove(pos);
        if let Some(cur) = self.current_index {
            if self.tracks.is_empty() {
                self.current_index = None;
            } else if pos < cur {
                self.current_index = Some(cur - 1);
            } else if pos == cur && cur >= self.tracks.len() {
                self.current_index = Some(self.tracks.len() - 1);
            }
        }
        self.sync_playing_from();
        true
    }

    /// Removes all upcoming `UserQueue` items (entries after `current_index`).
    pub fn clear_user_queue(&mut self) -> usize {
        let start = self.current_index.map(|i| i + 1).unwrap_or(0);
        if start >= self.tracks.len() {
            return 0;
        }
        let before = self.tracks.len();
        let mut idx = 0usize;
        self.tracks.retain(|t| {
            let keep = idx < start || t.queue_tier != QueueTier::UserQueue;
            idx += 1;
            keep
        });
        before - self.tracks.len()
    }

    /// Updates repeat mode (`Off`, `All`, `One`).
    pub fn set_repeat_mode(&mut self, mode: RepeatMode) {
        self.repeat_mode = mode;
    }

    fn track_order_key(track: &Track) -> String {
        track
            .queue_entry_id
            .clone()
            .unwrap_or_else(|| track.video_id.clone())
    }

    fn shuffle_tier_at_indices(&mut self, indices: &[usize]) {
        if indices.len() <= 1 {
            return;
        }
        let original_keys: Vec<String> = indices
            .iter()
            .map(|&i| Self::track_order_key(&self.tracks[i]))
            .collect();
        let mut bucket: Vec<Track> = indices.iter().map(|&i| self.tracks[i].clone()).collect();
        let mut rng = rand::rng();
        bucket.shuffle(&mut rng);

        // Avoid a no-op identity permutation when there are >= 2 distinct tracks.
        let has_distinct = original_keys.windows(2).any(|w| w[0] != w[1]);
        if has_distinct {
            for _ in 0..8 {
                let changed = bucket
                    .iter()
                    .zip(original_keys.iter())
                    .any(|(t, orig)| Self::track_order_key(t) != *orig);
                if changed {
                    break;
                }
                bucket.shuffle(&mut rng);
            }
            let still_same = bucket
                .iter()
                .zip(original_keys.iter())
                .all(|(t, orig)| Self::track_order_key(t) == *orig);
            if still_same {
                bucket.rotate_left(1);
            }
        }

        for (&slot, track) in indices.iter().zip(bucket) {
            self.tracks[slot] = track;
        }
    }

    fn restore_tier_at_indices(
        &mut self,
        indices: &[usize],
        original_pos: &HashMap<String, usize>,
    ) {
        if indices.len() <= 1 {
            return;
        }
        let mut bucket: Vec<(usize, usize, Track)> = indices
            .iter()
            .enumerate()
            .map(|(rel_idx, &slot)| {
                let track = self.tracks[slot].clone();
                let key = Self::track_order_key(&track);
                let rank = original_pos.get(&key).copied().unwrap_or(usize::MAX);
                (rank, rel_idx, track)
            })
            .collect();
        bucket.sort_by_key(|&(rank, rel_idx, _)| (rank, rel_idx));
        for (&slot, (_, _, track)) in indices.iter().zip(bucket) {
            self.tracks[slot] = track;
        }
    }

    /// Toggles shuffle mode.
    ///
    /// - Keeps the currently playing track at `current_index` intact without interrupting or duplicating it.
    /// - When enabling shuffle: saves a copy of the original upcoming order, then shuffles all upcoming
    ///   `Context` tracks using `rand::seq::SliceRandom`. If upcoming `Context` has <= 1 track (e.g.
    ///   single-song playback from Search/Home relying on `Autoplay` radio), shuffles upcoming `Autoplay`
    ///   tracks as well so Shuffle remains effective.
    /// - When disabling shuffle: restores the original relative order of remaining upcoming tracks.
    pub fn toggle_shuffle(&mut self) -> bool {
        self.shuffle_enabled = !self.shuffle_enabled;
        let start = self.current_index.map(|i| i + 1).unwrap_or(0);

        if self.shuffle_enabled {
            if start < self.tracks.len() {
                for track in &mut self.tracks[start..] {
                    if track.queue_entry_id.is_none() {
                        track.queue_entry_id = Some(uuid::Uuid::new_v4().to_string());
                    }
                }
                self.original_upcoming_order = Some(
                    self.tracks[start..]
                        .iter()
                        .map(Self::track_order_key)
                        .collect(),
                );

                let ctx_indices: Vec<usize> = (start..self.tracks.len())
                    .filter(|&i| self.tracks[i].queue_tier == QueueTier::Context)
                    .collect();

                if ctx_indices.len() > 1 {
                    self.shuffle_tier_at_indices(&ctx_indices);
                } else {
                    let autoplay_indices: Vec<usize> = (start..self.tracks.len())
                        .filter(|&i| self.tracks[i].queue_tier == QueueTier::Autoplay)
                        .collect();
                    if autoplay_indices.len() > 1 {
                        self.shuffle_tier_at_indices(&autoplay_indices);
                    }
                }
            } else {
                self.original_upcoming_order = None;
            }
        } else if let Some(original_keys) = self.original_upcoming_order.take() {
            if start < self.tracks.len() {
                let original_pos: HashMap<String, usize> = original_keys
                    .into_iter()
                    .enumerate()
                    .map(|(pos, key)| (key, pos))
                    .collect();

                let ctx_indices: Vec<usize> = (start..self.tracks.len())
                    .filter(|&i| self.tracks[i].queue_tier == QueueTier::Context)
                    .collect();
                self.restore_tier_at_indices(&ctx_indices, &original_pos);

                let autoplay_indices: Vec<usize> = (start..self.tracks.len())
                    .filter(|&i| self.tracks[i].queue_tier == QueueTier::Autoplay)
                    .collect();
                self.restore_tier_at_indices(&autoplay_indices, &original_pos);
            }
        }

        self.shuffle_enabled
    }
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
    /// Returns a human-readable quality badge label (e.g. `FLAC 24-bit/96kHz`, `Opus • 48 kHz`, `AAC 256kbps`).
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
        } else if self.codec.eq_ignore_ascii_case("opus") {
            if let Some(hz) = self.sample_rate_hz {
                let khz = format!("{:.1}", hz as f32 / 1000.0);
                let khz_clean = khz.trim_end_matches(".0");
                format!("Opus • {khz_clean} kHz")
            } else {
                "Opus".to_string()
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

/// Controls when external lossless add-ons are resolved for playback.
/// Never performs automatic mid-song upgrades.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AddonResolutionMode {
    /// Resolve enabled add-ons before playback starts (default).
    #[default]
    BeforePlay,
    /// Play YouTube Music immediately without automatic add-on lookup; upgrade manually on demand.
    ManualOnDemand,
    /// Play YouTube Music only without querying external add-ons.
    Disabled,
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
    pub fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn from_normalized(r: f32, g: f32, b: f32) -> Self {
        Self {
            r: (r.clamp(0.0, 1.0) * 255.0).round() as u8,
            g: (g.clamp(0.0, 1.0) * 255.0).round() as u8,
            b: (b.clamp(0.0, 1.0) * 255.0).round() as u8,
        }
    }

    pub fn to_normalized(self) -> [f32; 3] {
        [
            self.r as f32 / 255.0,
            self.g as f32 / 255.0,
            self.b as f32 / 255.0,
        ]
    }

    /// Relative perceptual luminance (Rec.709).
    pub fn rec709_luminance(self) -> f32 {
        let [r, g, b] = self.to_normalized();
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

/// Reduced 3-color Apple Music ambient mesh mood palette (`deep`, `prim`, `acc`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackdropTrio {
    pub deep: RgbColor,
    pub prim: RgbColor,
    pub acc: RgbColor,
}

impl BackdropTrio {
    /// Neutral charcoal fallback specified in `docs/DESIGN_SYSTEM.md`.
    pub const FALLBACK: Self = Self {
        deep: RgbColor {
            r: 0x12,
            g: 0x12,
            b: 0x16,
        },
        prim: RgbColor {
            r: 0x29,
            g: 0x29,
            b: 0x30,
        },
        acc: RgbColor {
            r: 0x47,
            g: 0x47,
            b: 0x54,
        },
    };
}

impl Default for BackdropTrio {
    fn default() -> Self {
        Self::FALLBACK
    }
}

/// Dominant color palette extracted from album artwork (3-4 colors) + ambient `BackdropTrio`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaletteColors {
    pub colors: Vec<RgbColor>,
    pub hex_colors: Vec<String>,
    pub backdrop: BackdropTrio,
}

/// Public YouTube Music authentication state returned to UI/CLI consumers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YouTubeAuthStatus {
    pub signed_in: bool,
    pub account_id: Option<String>,
    pub display_name: Option<String>,
    pub email: Option<String>,
    pub avatar_url: Option<String>,
    pub auth_user: String,
}

impl Default for YouTubeAuthStatus {
    fn default() -> Self {
        Self {
            signed_in: false,
            account_id: None,
            display_name: None,
            email: None,
            avatar_url: None,
            auth_user: "0".to_string(),
        }
    }
}

/// Summary of a saved YouTube Music account (without raw cookies) for multi-account switching.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YouTubeAccountSummary {
    pub account_id: String,
    pub display_name: Option<String>,
    pub email: Option<String>,
    pub avatar_url: Option<String>,
    pub auth_user: String,
    pub is_active: bool,
    pub updated_at: i64,
}

/// Persisted authentication session row stored in SQLite (`auth_sessions`).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredAuthSession {
    pub account_id: String,
    pub provider: String,
    #[serde(skip_serializing, default)]
    pub cookie_header: String,
    #[serde(skip_serializing, default)]
    pub sapisid: String,
    pub auth_user: String,
    pub display_name: Option<String>,
    pub email: Option<String>,
    pub avatar_url: Option<String>,
    pub is_active: bool,
    pub updated_at: i64,
}

impl std::fmt::Debug for StoredAuthSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoredAuthSession")
            .field("account_id", &self.account_id)
            .field("provider", &self.provider)
            .field("cookie_header", &"[REDACTED]")
            .field("sapisid", &"[REDACTED]")
            .field("auth_user", &self.auth_user)
            .field("display_name", &self.display_name)
            .field("email", &self.email)
            .field("avatar_url", &self.avatar_url)
            .field("is_active", &self.is_active)
            .field("updated_at", &self.updated_at)
            .finish()
    }
}

/// Official BitChord Discord Application Client ID (from upstream `BitChord`).
pub const DEFAULT_DISCORD_CLIENT_ID: &str = "1543679166967193620";

/// Persisted Discord Rich Presence user settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscordRpcSettings {
    pub enabled: bool,
    pub show_lossless_badge: bool,
    pub clear_on_pause: bool,
    pub client_id: Option<String>,
}

impl Default for DiscordRpcSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            show_lossless_badge: true,
            clear_on_pause: false,
            client_id: None,
        }
    }
}

impl DiscordRpcSettings {
    /// Returns the active Discord Application Client ID (custom override or BitChord default).
    pub fn effective_client_id(&self) -> &str {
        self.client_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_DISCORD_CLIENT_ID)
    }

    /// Returns a normalized copy where empty or whitespace-only `client_id` becomes `None`.
    pub fn normalized(&self) -> Self {
        let client_id = self
            .client_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != DEFAULT_DISCORD_CLIENT_ID)
            .map(ToString::to_string);
        Self {
            enabled: self.enabled,
            show_lossless_badge: self.show_lossless_badge,
            clear_on_pause: self.clear_on_pause,
            client_id,
        }
    }
}

/// Live connection state between BitChord and Discord Desktop IPC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DiscordRpcStatus {
    Connected,
    #[default]
    Disconnected,
    Disabled,
}

/// Minimum continuous/accumulated listening time (15 seconds) required before a track play
/// is automatically recorded into `playback_history`.
pub const MIN_HISTORY_LISTEN_MS: u64 = 15_000;

/// Current version of the structured JSON backup format.
pub const BACKUP_FORMAT_VERSION: u32 = 1;

/// Single persisted playback history entry in SQLite (`playback_history`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackHistoryEntry {
    pub id: Option<i64>,
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
    pub thumbnail_url: Option<String>,
    pub source_name: Option<String>,
    pub played_at: i64,
    pub duration_listened_ms: u64,
}

/// Aggregated top-artist entry for yearly Replay statistics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayArtistStat {
    pub artist: String,
    pub play_count: u64,
    pub minutes_listened: u64,
    pub total_duration_ms: u64,
    pub thumbnail_url: Option<String>,
}

/// Aggregated top-song entry for yearly Replay statistics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplaySongStat {
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub thumbnail_url: Option<String>,
    pub play_count: u64,
    pub minutes_listened: u64,
    pub total_duration_ms: u64,
}

/// Aggregated top-album entry for yearly Replay statistics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayAlbumStat {
    pub album: String,
    pub artist: String,
    pub thumbnail_url: Option<String>,
    pub play_count: u64,
    pub minutes_listened: u64,
    pub total_duration_ms: u64,
}

/// Local Replay statistics summary for a calendar year with real-time December season flag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayStats {
    pub year: i32,
    pub is_december_season: bool,
    pub has_history: bool,
    pub total_plays: u64,
    pub total_minutes_listened: u64,
    pub total_duration_ms: u64,
    pub top_artists: Vec<ReplayArtistStat>,
    pub top_songs: Vec<ReplaySongStat>,
    pub top_albums: Vec<ReplayAlbumStat>,
}

/// Playlist row included in a structured BitChord JSON backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupPlaylistRecord {
    pub id: String,
    pub title: String,
    pub description: String,
    pub remote_browse_id: Option<String>,
    pub thumbnail_url: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Playlist track row included in a structured BitChord JSON backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupPlaylistTrackRecord {
    pub playlist_id: String,
    pub position: i64,
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_ms: Option<i64>,
    pub thumbnail_url: Option<String>,
    pub added_at: i64,
}

/// Add-on row included in a structured BitChord JSON backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupAddonRecord {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub version: String,
    pub description: String,
    pub enabled: bool,
    pub priority: i32,
    pub allow_downloads: bool,
    pub check_valid_lossless: bool,
    pub bitchord_auth: bool,
    pub quality_options_json: String,
    pub picked_quality: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// App setting key-value row included in a structured BitChord JSON backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupAppSettingRecord {
    pub key: String,
    pub value_json: String,
    pub updated_at: i64,
}

/// Unified JSON backup payload covering local history, playlists, add-ons, and settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupPayload {
    pub version: u32,
    pub exported_at: i64,
    pub app: String,
    #[serde(default)]
    pub playback_history: Vec<PlaybackHistoryEntry>,
    #[serde(default)]
    pub playlists: Vec<BackupPlaylistRecord>,
    #[serde(default)]
    pub playlist_tracks: Vec<BackupPlaylistTrackRecord>,
    #[serde(default)]
    pub addons: Vec<BackupAddonRecord>,
    #[serde(default)]
    pub app_settings: Vec<BackupAppSettingRecord>,
}

/// Summary returned after restoring a JSON backup into SQLite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupImportSummary {
    pub playback_history_count: usize,
    pub playlists_count: usize,
    pub playlist_tracks_count: usize,
    pub addons_count: usize,
    pub app_settings_count: usize,
}

/// Active WASAPI / system audio output device descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioOutputDevice {
    pub name: String,
    pub is_default: bool,
    pub sample_rate_hz: Option<u32>,
    pub channels: Option<u16>,
}

/// Built-in 7-band equalizer presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EqPreset {
    #[default]
    Flat,
    BassBoost,
    Vocal,
    Treble,
    Custom,
}

impl EqPreset {
    /// Returns the 7-band gain curve in dB (`[60Hz, 150Hz, 400Hz, 1kHz, 2.4kHz, 6kHz, 15kHz]`)
    /// for built-in presets, or `None` for `Custom`.
    pub const fn gains_db(self) -> Option<[f32; 7]> {
        match self {
            Self::Flat => Some([0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
            Self::BassBoost => Some([6.0, 4.5, 2.0, 0.0, -0.5, 0.5, 1.0]),
            Self::Vocal => Some([-2.0, -1.0, 2.0, 4.0, 3.5, 1.5, -1.0]),
            Self::Treble => Some([-1.0, -0.5, 0.0, 1.0, 3.0, 5.0, 6.0]),
            Self::Custom => None,
        }
    }
}

/// Persisted Playback & Audio DSP pipeline configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DspSettings {
    #[serde(default)]
    pub crossfade_seconds: f32,
    #[serde(default)]
    pub loudness_normalization_enabled: bool,
    #[serde(default)]
    pub skip_silence_enabled: bool,
    /// Stereo left/right balance (`-1.0` = full left, `0.0` = center, `+1.0` = full right).
    #[serde(default)]
    pub balance: f32,
    #[serde(default)]
    pub eq_enabled: bool,
    #[serde(default)]
    pub eq_preset: EqPreset,
    /// 7-band gains in dB (`60Hz`, `150Hz`, `400Hz`, `1kHz`, `2.4kHz`, `6kHz`, `15kHz`), `-12..=+12 dB`.
    #[serde(default)]
    pub eq_bands_db: [f32; 7],
    /// Selected WASAPI output device name (`None` = Windows System Default).
    #[serde(default)]
    pub output_device_name: Option<String>,
}

impl Default for DspSettings {
    fn default() -> Self {
        Self {
            crossfade_seconds: 0.0,
            loudness_normalization_enabled: false,
            skip_silence_enabled: false,
            balance: 0.0,
            eq_enabled: false,
            eq_preset: EqPreset::Flat,
            eq_bands_db: [0.0; 7],
            output_device_name: None,
        }
    }
}

impl DspSettings {
    /// Clamps all numeric values into valid real-time DSP bounds and trims `output_device_name`.
    pub fn normalized(&self) -> Self {
        let mut bands = self.eq_bands_db;
        for g in &mut bands {
            if !g.is_finite() {
                *g = 0.0;
            } else {
                *g = g.clamp(-12.0, 12.0);
            }
        }
        let crossfade = if self.crossfade_seconds.is_finite() {
            self.crossfade_seconds.clamp(0.0, 12.0)
        } else {
            0.0
        };
        let balance = if self.balance.is_finite() {
            let b = self.balance.clamp(-1.0, 1.0);
            if b.abs() < 1e-4 { 0.0 } else { b }
        } else {
            0.0
        };
        let output_device_name = self
            .output_device_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);

        Self {
            crossfade_seconds: crossfade,
            loudness_normalization_enabled: self.loudness_normalization_enabled,
            skip_silence_enabled: self.skip_silence_enabled,
            balance,
            eq_enabled: self.eq_enabled,
            eq_preset: self.eq_preset,
            eq_bands_db: bands,
            output_device_name,
        }
    }
}

/// Default minimum track duration (30 seconds) used when `filter_non_music_audio` is enabled.
pub const NON_MUSIC_FILTER_MIN_DURATION_MS: u64 = 30_000;

/// Supported source kinds for the local and network music library.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LocalSourceKind {
    #[default]
    Local,
    Smb,
    WebDav,
}

impl LocalSourceKind {
    pub fn as_db_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Smb => "smb",
            Self::WebDav => "webdav",
        }
    }

    pub fn from_db_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "smb" => Self::Smb,
            "webdav" => Self::WebDav,
            _ => Self::Local,
        }
    }

    pub fn display_source_name(self) -> &'static str {
        match self {
            Self::Local => "Local Music",
            Self::Smb => "SMB Network",
            Self::WebDav => "WebDAV",
        }
    }
}

/// Configured local folder or network share (SMB / WebDAV) persisted in SQLite (`local_folders`).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalFolder {
    pub id: String,
    pub kind: LocalSourceKind,
    pub name: String,
    pub path: String,
    pub username: Option<String>,
    /// Stored for WebDAV/SMB authentication; omitted when serializing to frontend,
    /// indicated via `has_password`.
    #[serde(skip_serializing, default)]
    pub password: Option<String>,
    pub has_password: bool,
    pub enabled: bool,
    pub last_scanned_at: Option<i64>,
    pub track_count: usize,
    pub created_at: i64,
    pub updated_at: i64,
}

impl std::fmt::Debug for LocalFolder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let redacted_password: Option<&str> = self.password.as_ref().map(|_| "[REDACTED]");
        f.debug_struct("LocalFolder")
            .field("id", &self.id)
            .field("kind", &self.kind)
            .field("name", &self.name)
            .field("path", &self.path)
            .field("username", &self.username)
            .field("password", &redacted_password)
            .field("has_password", &self.has_password)
            .field("enabled", &self.enabled)
            .field("last_scanned_at", &self.last_scanned_at)
            .field("track_count", &self.track_count)
            .field("created_at", &self.created_at)
            .field("updated_at", &self.updated_at)
            .finish()
    }
}

/// Request payload to configure an SMB or WebDAV network share.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkShareConfig {
    pub kind: LocalSourceKind,
    pub name: Option<String>,
    pub path: String,
    pub username: Option<String>,
    pub password: Option<String>,
}

impl std::fmt::Debug for NetworkShareConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let redacted_password: Option<&str> = self.password.as_ref().map(|_| "[REDACTED]");
        f.debug_struct("NetworkShareConfig")
            .field("kind", &self.kind)
            .field("name", &self.name)
            .field("path", &self.path)
            .field("username", &self.username)
            .field("password", &redacted_password)
            .finish()
    }
}

/// Indexed audio track from a local folder, SMB share, or WebDAV server (`local_tracks`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalTrack {
    pub id: String,
    pub folder_id: String,
    pub source_kind: LocalSourceKind,
    pub file_path: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub track_number: Option<u32>,
    pub duration_ms: Option<u64>,
    pub codec: Option<String>,
    pub sample_rate_hz: Option<u32>,
    pub bit_depth: Option<u8>,
    pub channels: Option<u8>,
    pub bitrate_kbps: Option<u32>,
    pub file_size: Option<u64>,
    pub modified_at: Option<i64>,
    pub artwork_data_url: Option<String>,
    pub indexed_at: i64,
}

impl LocalTrack {
    /// Converts an indexed local/network track into a playable `Track` for `PlayerEngine` and UI.
    pub fn to_playable_track(&self) -> Track {
        Track {
            video_id: self.id.clone(),
            title: self.title.clone(),
            artist: self.artist.clone(),
            artists: vec![ArtistRef {
                name: self.artist.clone(),
                browse_id: None,
            }],
            album_id: None,
            album_name: self.album.clone(),
            duration_ms: self.duration_ms,
            thumbnail_url: self.artwork_data_url.clone(),
            is_video: false,
            is_explicit: None,
            queue_tier: QueueTier::Context,
            queue_entry_id: None,
            playback_source: Some(self.source_kind.display_source_name().to_string()),
        }
    }
}

/// Local library preferences persisted in SQLite `app_settings`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalLibrarySettings {
    /// When true (default), hides audio clips shorter than 30 seconds from the music library.
    pub filter_non_music_audio: bool,
}

impl Default for LocalLibrarySettings {
    fn default() -> Self {
        Self {
            filter_non_music_audio: true,
        }
    }
}

/// Summary returned after scanning local folders and network shares.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalScanSummary {
    pub folders_scanned: usize,
    pub tracks_indexed: usize,
    pub tracks_filtered_out: usize,
    pub errors: Vec<String>,
}

/// Valid discrete UI zoom percentages supported by BitChord Desktop (native WebView2 zoom).
pub const VALID_UI_ZOOM_LEVELS: [u32; 7] = [70, 80, 90, 100, 110, 120, 130];

/// Default UI zoom percentage.
pub const DEFAULT_UI_ZOOM_PERCENT: u32 = 100;

/// Returns true if `zoom_percent` is one of `[70, 80, 90, 100, 110, 120, 130]`.
pub fn is_valid_ui_zoom_percent(zoom_percent: u32) -> bool {
    VALID_UI_ZOOM_LEVELS.contains(&zoom_percent)
}

/// Snaps any zoom percentage to the nearest valid discrete step in `VALID_UI_ZOOM_LEVELS`.
pub fn normalize_ui_zoom_percent(zoom_percent: u32) -> u32 {
    if is_valid_ui_zoom_percent(zoom_percent) {
        return zoom_percent;
    }
    VALID_UI_ZOOM_LEVELS
        .iter()
        .copied()
        .min_by_key(|&step| step.abs_diff(zoom_percent))
        .unwrap_or(DEFAULT_UI_ZOOM_PERCENT)
}

/// Normalizes `app_language` to `"en"` or `"id"` (defaults to `"en"`).
pub fn normalize_app_language(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "id" | "id-id" | "indonesian" | "bahasa" => "id".to_string(),
        _ => "en".to_string(),
    }
}

/// Canonical ordered list of all 11 supported lyrics provider IDs.
pub const CANONICAL_LYRICS_SOURCES: [&str; 11] = [
    "LRC_RED",
    "BINI_LYRICS",
    "BETTER_LYRICS",
    "BETTER_LYRICS_PORTATO",
    "LYRICS_PLUS",
    "UNISON",
    "YOUTUBE_TRANSCRIPT",
    "YOUTUBE_MUSIC",
    "KUGOU",
    "LRCLIB",
    "GENIUS",
];

fn default_true() -> bool {
    true
}

fn default_zoom_percent() -> u32 {
    DEFAULT_UI_ZOOM_PERCENT
}

fn default_app_language() -> String {
    "en".to_string()
}

/// User-facing content, Home shelf, lyrics display, zoom, and language preferences
/// persisted in SQLite (`app_settings`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiContentPreferences {
    /// When enabled, prefer official audio-only tracks (ATV) over music videos on YouTube Music.
    #[serde(default = "default_true")]
    pub prefer_music_only: bool,
    /// Hide the Recently Played / Listen Again shelf from the Home feed.
    #[serde(default)]
    pub hide_recents: bool,
    /// Hide music video shelves and video items from the Home feed.
    #[serde(default)]
    pub hide_videos_from_home: bool,
    /// Hide Top Picks / Quick Picks shelves from the Home feed.
    #[serde(default)]
    pub hide_top_picks: bool,
    /// Hide Moods & Genres shelves from the Home feed.
    #[serde(default)]
    pub hide_moods: bool,
    /// Native WebView2 zoom percentage (`70`, `80`, `90`, `100`, `110`, `120`, `130`).
    #[serde(default = "default_zoom_percent")]
    pub ui_zoom_percent: u32,
    /// Apply progressive blur to unfocused (inactive) lyric lines in synced lyrics view.
    #[serde(default = "default_true")]
    pub blur_unfocused_lyrics: bool,
    /// UI language code (`"en"` or `"id"`, defaults to `"en"`).
    #[serde(default = "default_app_language")]
    pub app_language: String,
    /// Report listening activity to YouTube Music history when signed in.
    #[serde(default = "default_true")]
    pub share_listening_activity: bool,
    /// Show Apple Music editorial artist photos/logos on Artist pages.
    #[serde(default = "default_true")]
    pub apple_artist_art: bool,
    /// Play Apple Music animated (motion) cover artwork where available.
    #[serde(default = "default_true")]
    pub apple_animated_artwork: bool,
}

impl Default for UiContentPreferences {
    fn default() -> Self {
        Self {
            prefer_music_only: true,
            hide_recents: false,
            hide_videos_from_home: false,
            hide_top_picks: false,
            hide_moods: false,
            ui_zoom_percent: DEFAULT_UI_ZOOM_PERCENT,
            blur_unfocused_lyrics: true,
            app_language: default_app_language(),
            share_listening_activity: true,
            apple_artist_art: true,
            apple_animated_artwork: true,
        }
    }
}

impl UiContentPreferences {
    pub fn normalized(&self) -> Self {
        Self {
            prefer_music_only: self.prefer_music_only,
            hide_recents: self.hide_recents,
            hide_videos_from_home: self.hide_videos_from_home,
            hide_top_picks: self.hide_top_picks,
            hide_moods: self.hide_moods,
            ui_zoom_percent: normalize_ui_zoom_percent(self.ui_zoom_percent),
            blur_unfocused_lyrics: self.blur_unfocused_lyrics,
            app_language: normalize_app_language(&self.app_language),
            share_listening_activity: self.share_listening_activity,
            apple_artist_art: self.apple_artist_art,
            apple_animated_artwork: self.apple_animated_artwork,
        }
    }
}

/// Priority & enablement entry for a single lyrics provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsSourceConfig {
    pub id: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

/// Ordered list of all 11 lyrics providers with per-source enablement persisted in SQLite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsSourcesConfig {
    pub sources: Vec<LyricsSourceConfig>,
}

impl Default for LyricsSourcesConfig {
    fn default() -> Self {
        Self {
            sources: CANONICAL_LYRICS_SOURCES
                .iter()
                .map(|&id| LyricsSourceConfig {
                    id: id.to_string(),
                    enabled: true,
                })
                .collect(),
        }
    }
}

impl LyricsSourcesConfig {
    /// Deduplicates, filters unknown IDs, preserves user priority ordering, and appends any
    /// missing canonical providers (enabled by default) so all 11 providers are always present.
    pub fn normalized(&self) -> Self {
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::with_capacity(CANONICAL_LYRICS_SOURCES.len());

        for entry in &self.sources {
            let upper = entry.id.trim().to_ascii_uppercase();
            if let Some(&canonical) = CANONICAL_LYRICS_SOURCES.iter().find(|&&c| c == upper) {
                if seen.insert(canonical) {
                    out.push(LyricsSourceConfig {
                        id: canonical.to_string(),
                        enabled: entry.enabled,
                    });
                }
            }
        }

        for &canonical in &CANONICAL_LYRICS_SOURCES {
            if seen.insert(canonical) {
                out.push(LyricsSourceConfig {
                    id: canonical.to_string(),
                    enabled: true,
                });
            }
        }

        Self { sources: out }
    }
}

/// Public Spotify authentication state returned to UI/CLI consumers.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpotifyAuthStatus {
    pub signed_in: bool,
    pub account_id: Option<String>,
    pub display_name: Option<String>,
    pub email: Option<String>,
    pub avatar_url: Option<String>,
}

/// Profile metadata fetched from Spotify for the signed-in user.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpotifyUserProfile {
    pub id: Option<String>,
    pub display_name: Option<String>,
    pub email: Option<String>,
    pub avatar_url: Option<String>,
}

/// Playlist entry from the signed-in user's Spotify library (including Liked Songs).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpotifyPlaylist {
    pub id: String,
    pub remote_browse_id: String,
    pub name: String,
    pub description: String,
    pub owner: Option<String>,
    pub image_url: Option<String>,
    pub track_count: Option<usize>,
    pub is_liked_songs: bool,
    pub synced_local_playlist_id: Option<String>,
    pub synced_track_count: Option<usize>,
    pub last_synced_at: Option<i64>,
}

/// Track metadata extracted from a Spotify playlist or Liked Songs collection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpotifyTrack {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub duration_ms: u64,
    pub isrc: Option<String>,
    pub thumbnail_url: Option<String>,
    pub is_explicit: Option<bool>,
}

/// Real-time progress snapshot emitted while matching a Spotify playlist to YouTube Music.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpotifySyncProgress {
    pub spotify_playlist_id: String,
    pub title: String,
    pub completed: usize,
    pub total: usize,
    pub matched: usize,
}

/// Summary returned after syncing/importing a Spotify playlist into local SQLite `playlists`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpotifySyncSummary {
    pub playlist_id: String,
    pub remote_browse_id: String,
    pub title: String,
    pub thumbnail_url: Option<String>,
    pub total_tracks: usize,
    pub matched_tracks: usize,
    pub unmatched_tracks: usize,
}

/// Local SQLite playlist summary (including playlists synced from Spotify).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalPlaylist {
    pub id: String,
    pub title: String,
    pub description: String,
    pub remote_browse_id: Option<String>,
    pub thumbnail_url: Option<String>,
    pub track_count: usize,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Persisted last playback session stored in SQLite `app_settings` so the app can
/// restore the last active track (including `is_video`) and position across restarts.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedPlaybackSession {
    pub track: Track,
    pub position_ms: u64,
    #[serde(default)]
    pub is_video: bool,
    pub updated_at: i64,
}

#[cfg(test)]
mod security_tests {
    use super::*;

    #[test]
    fn test_stored_auth_session_redacts_debug_and_skips_secret_serialization() {
        let session = StoredAuthSession {
            account_id: "youtube_music:alice@example.com:0".to_string(),
            provider: "youtube_music".to_string(),
            cookie_header: "SID=secret-cookie-val; SAPISID=secret-sapisid-val".to_string(),
            sapisid: "secret-sapisid-val".to_string(),
            auth_user: "0".to_string(),
            display_name: Some("Alice".to_string()),
            email: Some("alice@example.com".to_string()),
            avatar_url: None,
            is_active: true,
            updated_at: 1_700_000_000,
        };

        let dbg = format!("{session:?}");
        assert!(dbg.contains("[REDACTED]"));
        assert!(!dbg.contains("secret-cookie-val"));
        assert!(!dbg.contains("secret-sapisid-val"));

        let json = serde_json::to_value(&session).expect("serialize StoredAuthSession");
        let obj = json.as_object().expect("JSON object");
        assert!(!obj.contains_key("cookieHeader"));
        assert!(!obj.contains_key("sapisid"));
        assert_eq!(
            obj.get("accountId").and_then(|v| v.as_str()),
            Some("youtube_music:alice@example.com:0")
        );
    }

    #[test]
    fn test_local_folder_redacts_debug_and_skips_password_serialization() {
        let folder = LocalFolder {
            id: "folder-1".to_string(),
            kind: LocalSourceKind::Smb,
            name: "NAS".to_string(),
            path: "//nas/music".to_string(),
            username: Some("alice".to_string()),
            password: Some("ultra-secret-smb-password".to_string()),
            has_password: true,
            enabled: true,
            last_scanned_at: None,
            track_count: 10,
            created_at: 1_700_000_000,
            updated_at: 1_700_000_000,
        };

        let dbg = format!("{folder:?}");
        assert!(dbg.contains("[REDACTED]"));
        assert!(!dbg.contains("ultra-secret-smb-password"));

        let json = serde_json::to_value(&folder).expect("serialize LocalFolder");
        let obj = json.as_object().expect("JSON object");
        assert!(!obj.contains_key("password"));
        assert_eq!(obj.get("hasPassword").and_then(|v| v.as_bool()), Some(true));
    }

    #[test]
    fn test_network_share_config_redacts_debug_password() {
        let with_pw = NetworkShareConfig {
            kind: LocalSourceKind::WebDav,
            name: Some("Home NAS".to_string()),
            path: "https://nas.example.com/dav".to_string(),
            username: Some("alice".to_string()),
            password: Some("super-secret-webdav-pw".to_string()),
        };
        let dbg = format!("{with_pw:?}");
        assert!(dbg.contains("[REDACTED]"));
        assert!(!dbg.contains("super-secret-webdav-pw"));

        let without_pw = NetworkShareConfig {
            kind: LocalSourceKind::Smb,
            name: None,
            path: r"\\nas\music".to_string(),
            username: None,
            password: None,
        };
        let dbg_none = format!("{without_pw:?}");
        assert!(dbg_none.contains("password: None"));
        assert!(!dbg_none.contains("[REDACTED]"));
    }
}
