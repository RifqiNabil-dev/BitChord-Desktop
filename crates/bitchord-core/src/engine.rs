use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

use chrono::Utc;
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

use crate::addons::{AddonLookupOutcome, AddonManager, ResolvedSource, SourceResolver};
use crate::audio::{AudioEngine, AudioPipelineEvent, AudioSourceSpec};
use crate::discord::DiscordRpcManager;
use crate::error::{CoreError, CoreResult};
use crate::innertube::{
    extract_sapisid, CatalogItem, InnerTubeAuth, InnerTubeClient, MoodCategoryGroup,
};
use crate::local_library::{is_local_track_id, LocalLibraryManager};
use crate::lyrics::{LyricsManager, LyricsQuery};
use crate::models::{
    AddonConfig, AddonResolutionMode, AudioFormatInfo, AudioOutputDevice, BackupImportSummary,
    DiscordRpcSettings, DiscordRpcStatus, DspSettings, LocalFolder, LocalLibrarySettings,
    LocalPlaylist, LocalScanSummary, LocalTrack, LyricDocument, LyricsSourcesConfig,
    NetworkShareConfig, PaletteColors, PersistedPlaybackSession, PlaybackHistoryEntry,
    PlaybackState, PlaybackStatus, QueueTier, QueueTimeline, RepeatMode, ReplayStats,
    SpotifyAuthStatus, SpotifyPlaylist, SpotifySyncProgress, SpotifySyncSummary,
    StoredAuthSession, Track, UiContentPreferences, YouTubeAccountSummary, YouTubeAuthStatus,
    MIN_HISTORY_LISTEN_MS,
};
use crate::palette::extract_palette_from_url;
use crate::spotify::{
    extract_sp_dc, match_spotify_tracks, normalize_spotify_playlist_id,
    save_synced_spotify_playlist, SpotifyClient,
};
use crate::storage::Database;

const YOUTUBE_AUTH_PROVIDER: &str = "youtube_music";
const SPOTIFY_AUTH_PROVIDER: &str = "spotify";
const AUTOPLAY_MIN_UPCOMING: usize = 3;
const MAX_SESSION_HISTORY_IDS: usize = 200;

/// Filters YouTube Music radio candidates so the current track, existing queue items
/// (`UserQueue` / `Context` / existing `Autoplay`), and recently played session tracks
/// are never duplicated in the `Autoplay` tier.
fn filter_autoplay_candidates(
    candidates: Vec<Track>,
    current_video_id: &str,
    existing_queue_ids: &HashSet<String>,
    played_session_ids: &HashSet<String>,
) -> Vec<Track> {
    let mut seen = HashSet::new();
    let trimmed_cur = current_video_id.trim();
    if !trimmed_cur.is_empty() {
        seen.insert(trimmed_cur.to_string());
    }
    let mut filtered = Vec::new();
    for mut track in candidates {
        let vid = track.video_id.trim();
        if vid.is_empty()
            || is_local_track_id(vid)
            || existing_queue_ids.contains(vid)
            || played_session_ids.contains(vid)
            || !seen.insert(vid.to_string())
        {
            continue;
        }
        track.queue_tier = QueueTier::Autoplay;
        track.queue_entry_id = None;
        track.playback_source = None;
        filtered.push(track);
    }
    filtered
}

fn record_session_video_id(played: &Mutex<HashSet<String>>, video_id: &str) {
    let vid = video_id.trim();
    if vid.is_empty() || is_local_track_id(vid) {
        return;
    }
    if let Ok(mut set) = played.lock() {
        if set.len() >= MAX_SESSION_HISTORY_IDS {
            set.clear();
        }
        set.insert(vid.to_string());
    }
}

fn track_entry_key(track: &Track) -> String {
    track
        .queue_entry_id
        .clone()
        .unwrap_or_else(|| track.video_id.clone())
}

/// Runs a blocking audio-thread channel wait without starving the Tokio multi-threaded worker pool.
fn run_blocking_audio<F, T>(f: F) -> T
where
    F: FnOnce() -> T,
{
    match tokio::runtime::Handle::try_current() {
        Ok(h) if h.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread => {
            tokio::task::block_in_place(f)
        }
        _ => f(),
    }
}

struct InFlightKeyGuard {
    slot: Arc<Mutex<Option<String>>>,
    expected: String,
}

impl Drop for InFlightKeyGuard {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.slot.lock() {
            if guard.as_deref() == Some(self.expected.as_str()) {
                *guard = None;
            }
        }
    }
}

/// Fetches YouTube Music radio (`RDAMVM<video_id>`) asynchronously and updates the
/// `Autoplay` tier of `QueueTimeline`, emitting `EngineEvent::QueueChanged`.
async fn fetch_and_apply_autoplay(
    innertube: InnerTubeClient,
    queue: Arc<RwLock<QueueTimeline>>,
    played_session_ids: Arc<Mutex<HashSet<String>>>,
    autoplay_fetch_gen: Arc<AtomicU64>,
    events: broadcast::Sender<EngineEvent>,
    force_replace: bool,
) -> CoreResult<QueueTimeline> {
    let (seed_video_id, should_fetch) = {
        let q = queue.read().expect("queue lock poisoned");
        if !q.autoplay_enabled {
            return Ok(q.clone());
        }
        let seed = q
            .current_track()
            .map(|t| t.video_id.trim().to_string())
            .filter(|id| !id.is_empty() && !is_local_track_id(id));
        let need = force_replace || q.upcoming_autoplay_count() < AUTOPLAY_MIN_UPCOMING;
        (seed, need)
    };

    let Some(seed_video_id) = seed_video_id else {
        return Ok(queue.read().expect("queue lock poisoned").clone());
    };
    if !should_fetch {
        return Ok(queue.read().expect("queue lock poisoned").clone());
    }

    let gen = autoplay_fetch_gen.fetch_add(1, Ordering::AcqRel) + 1;
    let watch_queue = innertube.next(&seed_video_id).await?;

    // Discard stale responses if another refresh started or playback moved on.
    if autoplay_fetch_gen.load(Ordering::Acquire) != gen {
        return Ok(queue.read().expect("queue lock poisoned").clone());
    }

    let played_snapshot = played_session_ids
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();

    let (changed, snapshot) = {
        let mut q = queue.write().expect("queue lock poisoned");
        if !q.autoplay_enabled {
            return Ok(q.clone());
        }
        let active_matches = q
            .current_track()
            .is_some_and(|t| t.video_id.trim() == seed_video_id);
        if !active_matches {
            return Ok(q.clone());
        }

        let existing_ids: HashSet<String> = if force_replace {
            // When replacing upcoming autoplay, exclude current track, history, UserQueue, and Context.
            let start = q.current_index.map(|i| i + 1).unwrap_or(0);
            q.tracks
                .iter()
                .enumerate()
                .filter(|(idx, t)| *idx < start || t.queue_tier != QueueTier::Autoplay)
                .map(|(_, t)| t.video_id.trim().to_string())
                .filter(|id| !id.is_empty())
                .collect()
        } else {
            q.existing_video_ids()
        };

        let candidates = filter_autoplay_candidates(
            watch_queue.tracks,
            &seed_video_id,
            &existing_ids,
            &played_snapshot,
        );

        if force_replace {
            q.replace_upcoming_autoplay(candidates);
            (true, q.clone())
        } else if !candidates.is_empty() {
            q.append_autoplay(candidates);
            (true, q.clone())
        } else {
            (false, q.clone())
        }
    };

    if changed {
        let _ = events.send(EngineEvent::QueueChanged(snapshot.clone()));
    }
    Ok(snapshot)
}

#[derive(Debug, Clone)]
struct ActiveListenSession {
    track: Track,
    source_name: Option<String>,
    accumulated_ms: u64,
    playing_since: Option<Instant>,
    started_at_unix: i64,
    persisted_row_id: Option<i64>,
    activity_reported: bool,
}

impl ActiveListenSession {
    fn current_listened_ms(&self, now: Instant) -> u64 {
        let live_ms = self
            .playing_since
            .map(|since| now.saturating_duration_since(since).as_millis() as u64)
            .unwrap_or(0);
        self.accumulated_ms.saturating_add(live_ms)
    }

    fn to_history_entry(&self, duration_listened_ms: u64) -> PlaybackHistoryEntry {
        PlaybackHistoryEntry {
            id: self.persisted_row_id,
            video_id: self.track.video_id.clone(),
            title: self.track.title.clone(),
            artist: self.track.artist.clone(),
            album: self.track.album_name.clone(),
            duration_ms: self.track.duration_ms,
            thumbnail_url: self.track.thumbnail_url.clone(),
            source_name: self
                .source_name
                .clone()
                .or_else(|| self.track.playback_source.clone()),
            played_at: self.started_at_unix,
            duration_listened_ms,
        }
    }
}

/// Tracks active track listening time and automatically persists plays >= 15 seconds
/// into SQLite `playback_history`.
#[derive(Debug, Default)]
struct PlaybackHistoryTracker {
    active: Option<ActiveListenSession>,
}

impl PlaybackHistoryTracker {
    fn start_session(&mut self, db: &Database, track: Track, source_name: Option<String>) {
        self.finalize_current(db);
        if track.video_id.trim().is_empty() {
            return;
        }
        self.active = Some(ActiveListenSession {
            track,
            source_name,
            accumulated_ms: 0,
            playing_since: Some(Instant::now()),
            started_at_unix: Utc::now().timestamp(),
            persisted_row_id: None,
            activity_reported: false,
        });
    }

    fn pause(&mut self, db: &Database) {
        let now = Instant::now();
        if let Some(session) = self.active.as_mut() {
            if let Some(since) = session.playing_since.take() {
                session.accumulated_ms = session
                    .accumulated_ms
                    .saturating_add(now.saturating_duration_since(since).as_millis() as u64);
            }
            Self::persist_session(db, session, session.accumulated_ms, true);
        }
    }

    /// Returns `(video_id, listened_ms, duration_ms)` once per session after 10s of listening.
    fn take_activity_report(&mut self) -> Option<(String, u64, Option<u64>)> {
        let now = Instant::now();
        let session = self.active.as_mut()?;
        if session.activity_reported || session.playing_since.is_none() {
            return None;
        }
        let ms = session.current_listened_ms(now);
        if ms < crate::innertube::activity::SHARE_ACTIVITY_MIN_LISTEN_MS {
            return None;
        }
        session.activity_reported = true;
        Some((session.track.video_id.clone(), ms, session.track.duration_ms))
    }

    fn resume(&mut self) {
        if let Some(session) = self.active.as_mut() {
            if session.playing_since.is_none() {
                session.playing_since = Some(Instant::now());
            }
        }
    }

    fn checkpoint_if_threshold_reached(&mut self, db: &Database, force_update: bool) {
        let now = Instant::now();
        if let Some(session) = self.active.as_mut() {
            let total_ms = session.current_listened_ms(now);
            if total_ms >= MIN_HISTORY_LISTEN_MS {
                Self::persist_session(db, session, total_ms, force_update);
            }
        }
    }

    fn finalize_current(&mut self, db: &Database) {
        let now = Instant::now();
        if let Some(mut session) = self.active.take() {
            let total_ms = session.current_listened_ms(now);
            Self::persist_session(db, &mut session, total_ms, true);
        }
    }

    fn persist_session(
        db: &Database,
        session: &mut ActiveListenSession,
        total_ms: u64,
        update_existing: bool,
    ) {
        if total_ms < MIN_HISTORY_LISTEN_MS {
            return;
        }
        if let Some(row_id) = session.persisted_row_id {
            if update_existing {
                if let Err(err) = db.update_playback_history_duration(row_id, total_ms) {
                    tracing::warn!(%err, row_id, "Failed to update playback_history listened duration");
                }
            }
        } else {
            let entry = session.to_history_entry(total_ms);
            match db.record_playback_history(&entry) {
                Ok(row_id) => {
                    session.persisted_row_id = Some(row_id);
                }
                Err(err) => {
                    tracing::warn!(%err, video_id = %entry.video_id, "Failed to record playback_history entry");
                }
            }
        }
    }
}

/// Converts a resolved add-on or InnerTube stream into an `AudioSourceSpec` ready for `AudioEngine`.
fn resolved_source_to_audio_spec(resolved: ResolvedSource) -> AudioSourceSpec {
    match resolved {
        ResolvedSource::Addon {
            addon_name,
            stream_url,
            audio_format,
            mut headers,
            ..
        } => {
            headers
                .entry("User-Agent".to_string())
                .or_insert_with(|| "BitChord/0.1".to_string());
            let ext = audio_format.codec.to_ascii_lowercase();
            AudioSourceSpec::Http {
                url: stream_url,
                headers,
                content_length: None,
                source_name: addon_name,
                claimed_bitrate_kbps: audio_format.bitrate_kbps,
                hint_extension: if ext.is_empty() || ext == "unknown" {
                    None
                } else {
                    Some(ext)
                },
                loudness_db: None,
                allow_private_origin: false,
            }
        }
        ResolvedSource::InnerTube(stream) => {
            // Both WebM/Opus 48 kHz (`mkv` + pure-Rust Opus decoder) and MP4/AAC
            // (`isomp4` + `aac`) are decoded natively by `DecodedDeck`.
            let lower_mime = stream.mime_type.to_ascii_lowercase();
            let ext = if lower_mime.contains("webm") || stream.codec.eq_ignore_ascii_case("opus") {
                Some("webm".to_string())
            } else if lower_mime.contains("mp4") || stream.codec.eq_ignore_ascii_case("aac") {
                Some("m4a".to_string())
            } else {
                None
            };

            let source_name = stream.telemetry_source_label();

            AudioSourceSpec::Http {
                url: stream.url,
                headers: stream.headers,
                content_length: stream.content_length,
                source_name,
                claimed_bitrate_kbps: Some(stream.bitrate_kbps),
                hint_extension: ext,
                loudness_db: stream.loudness_db,
                allow_private_origin: false,
            }
        }
    }
}

/// Reason why playback fell back from an external add-on to YouTube Music.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AddonFallbackReason {
    AddonNetworkFailed,
    AddonNoMatch,
}

/// Non-fatal playback notice emitted to the UI (e.g. add-on fallback to YouTube Music).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackNotice {
    pub kind: String,
    pub reason: AddonFallbackReason,
    pub track_video_id: String,
    pub track_title: String,
    pub detail: Option<String>,
}

/// Push events emitted by `PlayerEngine` for UI / SMTC / CLI subscribers.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload", rename_all = "camelCase")]
pub enum EngineEvent {
    StateChanged(PlaybackState),
    TrackChanged(Option<Track>),
    TrackEnded(PlaybackState),
    PlaybackError { message: String, state: PlaybackState },
    PlaybackNotice(PlaybackNotice),
    Progress { position_ms: u64, duration_ms: u64 },
    VolumeChanged { volume: f32, muted: bool },
    AudioFormatChanged(Option<AudioFormatInfo>),
    PaletteChanged(Option<PaletteColors>),
    QueueChanged(QueueTimeline),
    YouTubeAuthChanged(YouTubeAuthStatus),
    SpotifyAuthChanged(SpotifyAuthStatus),
    SpotifySyncProgress(SpotifySyncProgress),
    DiscordStatusChanged(DiscordRpcStatus),
    ListenTogetherChanged(crate::listen_together::ListenTogetherState),
}

fn derive_spotify_account_id(
    user_id: Option<&str>,
    email: Option<&str>,
    display_name: Option<&str>,
    sp_dc: &str,
) -> String {
    if let Some(uid) = user_id.map(str::trim).filter(|s| !s.is_empty()) {
        return format!("{SPOTIFY_AUTH_PROVIDER}:{}", uid.to_ascii_lowercase());
    }
    if let Some(em) = email.map(str::trim).filter(|s| !s.is_empty()) {
        return format!("{SPOTIFY_AUTH_PROVIDER}:{}", em.to_ascii_lowercase());
    }
    if let Some(name) = display_name.map(str::trim).filter(|s| !s.is_empty()) {
        return format!("{SPOTIFY_AUTH_PROVIDER}:{}", name.to_ascii_lowercase());
    }
    let short = &sp_dc[..sp_dc.len().min(10)];
    format!("{SPOTIFY_AUTH_PROVIDER}:acct_{short}")
}

fn derive_youtube_account_id(
    email: Option<&str>,
    display_name: Option<&str>,
    auth_user: &str,
    sapisid: &str,
) -> String {
    if let Some(em) = email.map(str::trim).filter(|s| !s.is_empty()) {
        return format!("{YOUTUBE_AUTH_PROVIDER}:{}:{auth_user}", em.to_ascii_lowercase());
    }
    if let Some(name) = display_name.map(str::trim).filter(|s| !s.is_empty()) {
        return format!(
            "{YOUTUBE_AUTH_PROVIDER}:{}:{auth_user}",
            name.to_ascii_lowercase()
        );
    }
    let short = &sapisid[..sapisid.len().min(10)];
    format!("{YOUTUBE_AUTH_PROVIDER}:acct_{short}:{auth_user}")
}

/// Top-level pure Rust facade coordinating storage, InnerTube, add-ons, queue, audio, and lyrics.
pub struct PlayerEngine {
    pub db: Arc<Database>,
    pub innertube: InnerTubeClient,
    pub spotify: SpotifyClient,
    pub addons: AddonManager,
    pub local_library: LocalLibraryManager,
    pub source_resolver: SourceResolver,
    pub audio: AudioEngine,
    pub lyrics: LyricsManager,
    pub discord: Arc<DiscordRpcManager>,
    pub queue: Arc<RwLock<QueueTimeline>>,
    history_tracker: Arc<Mutex<PlaybackHistoryTracker>>,
    played_session_ids: Arc<Mutex<HashSet<String>>>,
    autoplay_fetch_gen: Arc<AtomicU64>,
    play_request_gen: Arc<AtomicU64>,
    playback_session_id: Arc<AtomicU64>,
    prebuffered_entry_key: Arc<Mutex<Option<String>>>,
    prebuffer_in_flight_key: Arc<Mutex<Option<String>>>,
    runtime_handle: Arc<RwLock<Option<tokio::runtime::Handle>>>,
    events: broadcast::Sender<EngineEvent>,
}

impl Drop for PlayerEngine {
    fn drop(&mut self) {
        self.innertube.stream_resolver.shutdown_solver();
        let state = self.audio.playback_state();
        if let Some(ref track) = state.current_track {
            Self::persist_last_session(&self.db, track, state.position_ms);
        }
        if let Ok(mut tracker) = self.history_tracker.lock() {
            tracker.finalize_current(&self.db);
        }
    }
}

impl PlayerEngine {
    /// Initializes a `PlayerEngine` backed by an on-disk SQLite database.
    pub fn new(db_path: impl AsRef<Path>) -> CoreResult<Self> {
        let db = Arc::new(Database::open(db_path)?);
        Self::with_database(db)
    }

    /// Initializes a `PlayerEngine` backed by an isolated in-memory SQLite database.
    pub fn new_in_memory() -> CoreResult<Self> {
        let db = Arc::new(Database::open_in_memory()?);
        Self::with_database(db)
    }

    fn with_database(db: Arc<Database>) -> CoreResult<Self> {
        let innertube = InnerTubeClient::new()?;
        // Restore any persisted YouTube Music session so signed-in requests work immediately.
        if let Ok(Some(session)) = db.get_auth_session(YOUTUBE_AUTH_PROVIDER) {
            if !session.cookie_header.trim().is_empty() {
                innertube.set_auth(Some(InnerTubeAuth {
                    cookie: session.cookie_header,
                    data_sync_id: None,
                    page_id: None,
                    auth_user: Some(session.auth_user),
                }));
            }
        }
        let spotify = SpotifyClient::new()?;
        // Restore any persisted Spotify `sp_dc` session so library requests work immediately.
        if let Ok(Some(session)) = db.get_auth_session(SPOTIFY_AUTH_PROVIDER) {
            if let Some(sp_dc) = extract_sp_dc(&session.cookie_header)
                .or_else(|| extract_sp_dc(&session.sapisid))
            {
                spotify.set_sp_dc(Some(sp_dc));
            }
        }
        let addons = AddonManager::new(Arc::clone(&db));
        let local_library = LocalLibraryManager::new(Arc::clone(&db))?;
        let source_resolver = SourceResolver::new(Arc::clone(&db), innertube.clone())?;
        let audio = AudioEngine::new();
        if let Ok(saved_dsp) = db.get_dsp_settings() {
            audio.update_dsp_settings(saved_dsp);
        }
        let lyrics = LyricsManager::with_context(Arc::clone(&db), innertube.clone());
        let initial_autoplay_enabled = db.get_autoplay_enabled().unwrap_or(true);
        let mut initial_queue = QueueTimeline::new();
        initial_queue.autoplay_enabled = initial_autoplay_enabled;
        let queue = Arc::new(RwLock::new(initial_queue));
        let played_session_ids = Arc::new(Mutex::new(HashSet::new()));
        let autoplay_fetch_gen = Arc::new(AtomicU64::new(0));
        let play_request_gen = Arc::new(AtomicU64::new(0));
        let playback_session_id = Arc::new(AtomicU64::new(1));
        let recovered_session_id = Arc::new(AtomicU64::new(0));
        let prebuffered_entry_key = Arc::new(Mutex::new(None));
        let prebuffer_in_flight_key = Arc::new(Mutex::new(None));
        let runtime_handle: Arc<RwLock<Option<tokio::runtime::Handle>>> =
            Arc::new(RwLock::new(None));
        let (events, _) = broadcast::channel(64);

        let initial_discord_settings = db.get_discord_rpc_settings().unwrap_or_default();
        let events_for_discord = events.clone();
        let discord = Arc::new(DiscordRpcManager::new(
            initial_discord_settings,
            Arc::new(move |status| {
                let _ = events_for_discord.send(EngineEvent::DiscordStatusChanged(status));
            }),
        ));

        // Bridge real-time decoder/Dual-Deck transitions to EngineEvent broadcast & QueueTimeline.
        let history_tracker = Arc::new(Mutex::new(PlaybackHistoryTracker::default()));
        let events_cb = events.clone();
        let queue_cb = Arc::clone(&queue);
        let discord_cb = Arc::clone(&discord);
        let db_cb = Arc::clone(&db);
        let history_cb = Arc::clone(&history_tracker);
        let played_cb = Arc::clone(&played_session_ids);
        let autoplay_gen_cb = Arc::clone(&autoplay_fetch_gen);
        let play_gen_cb = Arc::clone(&play_request_gen);
        let session_id_cb = Arc::clone(&playback_session_id);
        let recovered_session_cb = Arc::clone(&recovered_session_id);
        let prebuf_key_cb = Arc::clone(&prebuffered_entry_key);
        let rt_cb = Arc::clone(&runtime_handle);
        let innertube_cb = innertube.clone();
        let source_resolver_cb = source_resolver.clone();
        let weak_audio_cb = audio.downgrade();
        audio.set_event_callback(move |ev| match ev {
            AudioPipelineEvent::TrackPromoted { track, format } => {
                session_id_cb.fetch_add(1, Ordering::AcqRel);
                if let Ok(mut key) = prebuf_key_cb.lock() {
                    *key = None;
                }
                record_session_video_id(&played_cb, &track.video_id);
                Self::persist_last_session(&db_cb, &track, 0);
                if let Ok(mut tracker) = history_cb.lock() {
                    tracker.start_session(&db_cb, track.clone(), Some(format.source_name.clone()));
                }
                let (snapshot, needs_autoplay_topup) = if let Ok(mut q) = queue_cb.write() {
                    let _ = q.advance_next();
                    let need = q.autoplay_enabled
                        && q.upcoming_autoplay_count() < AUTOPLAY_MIN_UPCOMING;
                    (Some(q.clone()), need)
                } else {
                    (None, false)
                };
                let promoted_duration_ms = track.duration_ms.unwrap_or(0);
                let promoted_state = PlaybackState {
                    status: PlaybackStatus::Playing,
                    current_track: Some(track.clone()),
                    position_ms: 0,
                    duration_ms: promoted_duration_ms,
                    volume: 1.0,
                    muted: false,
                    crossfade_seconds: 0.0,
                    audio_format: Some(format.clone()),
                };
                discord_cb.update_playback(promoted_state);
                let _ = events_cb.send(EngineEvent::TrackChanged(Some(track)));
                let _ = events_cb.send(EngineEvent::Progress {
                    position_ms: 0,
                    duration_ms: promoted_duration_ms,
                });
                let _ = events_cb.send(EngineEvent::AudioFormatChanged(Some(format)));
                if let Some(q) = snapshot {
                    let _ = events_cb.send(EngineEvent::QueueChanged(q));
                }
                if needs_autoplay_topup {
                    if let Ok(guard) = rt_cb.read() {
                        if let Some(handle) = guard.as_ref() {
                            let it = innertube_cb.clone();
                            let q_arc = Arc::clone(&queue_cb);
                            let p_arc = Arc::clone(&played_cb);
                            let g_arc = Arc::clone(&autoplay_gen_cb);
                            let ev_tx = events_cb.clone();
                            handle.spawn(async move {
                                if let Err(err) = fetch_and_apply_autoplay(
                                    it, q_arc, p_arc, g_arc, ev_tx, false,
                                )
                                .await
                                {
                                    tracing::debug!(%err, "Background AutoPlay radio top-up failed");
                                }
                            });
                        }
                    }
                }
            }
            AudioPipelineEvent::TrackReplayed(state) => {
                session_id_cb.fetch_add(1, Ordering::AcqRel);
                if let Some(ref track) = state.current_track {
                    if let Ok(mut tracker) = history_cb.lock() {
                        let source_name = state
                            .audio_format
                            .as_ref()
                            .map(|f| f.source_name.clone());
                        tracker.start_session(&db_cb, track.clone(), source_name);
                    }
                }
                discord_cb.notify_seek(state.clone());
                let _ = events_cb.send(EngineEvent::Progress {
                    position_ms: 0,
                    duration_ms: state.duration_ms,
                });
                let _ = events_cb.send(EngineEvent::StateChanged(state));
            }
            AudioPipelineEvent::TrackEnded(state) => {
                if let Ok(mut key) = prebuf_key_cb.lock() {
                    *key = None;
                }
                if let Ok(mut tracker) = history_cb.lock() {
                    tracker.finalize_current(&db_cb);
                }
                discord_cb.update_playback(state.clone());
                let _ = events_cb.send(EngineEvent::Progress {
                    position_ms: 0,
                    duration_ms: state.duration_ms,
                });
                let _ = events_cb.send(EngineEvent::TrackEnded(state));
            }
            AudioPipelineEvent::Error {
                message,
                state,
                recoverable,
            } => {
                let last_pos_ms = state.position_ms;
                let recovery_track = state
                    .current_track
                    .clone()
                    .filter(|t| !t.video_id.trim().is_empty() && !is_local_track_id(&t.video_id));
                let cur_session = session_id_cb.load(Ordering::Acquire);
                let can_attempt_recovery = recoverable && last_pos_ms > 0 && recovery_track.is_some();

                let runtime_opt = if can_attempt_recovery {
                    rt_cb.read().ok().and_then(|g| g.clone())
                } else {
                    None
                };
                let audio_opt = if runtime_opt.is_some() {
                    weak_audio_cb.upgrade()
                } else {
                    None
                };

                if let (Some(track), Some(rt_handle), Some(audio_engine)) =
                    (recovery_track, runtime_opt, audio_opt)
                {
                    let prev_recovered = recovered_session_cb.swap(cur_session, Ordering::AcqRel);
                    if prev_recovered != cur_session {
                        tracing::warn!(
                            video_id = %track.video_id,
                            last_pos_ms,
                            %message,
                            "Mid-playback stream error detected; attempting single transparent auto-recovery"
                        );
                        let expected_play_gen = play_gen_cb.load(Ordering::Acquire);
                        let was_lossless = state
                            .audio_format
                            .as_ref()
                            .is_some_and(|f| f.is_lossless);

                        // Show Buffering at the exact interrupted position instead of Stopped/Error.
                        let buffering_state = audio_engine.mark_buffering_at(last_pos_ms);
                        let _ = events_cb.send(EngineEvent::StateChanged(buffering_state));

                        let it = innertube_cb.clone();
                        let resolver = source_resolver_cb.clone();
                        let ev_tx = events_cb.clone();
                        let discord = Arc::clone(&discord_cb);
                        let db_rec = Arc::clone(&db_cb);
                        let history = Arc::clone(&history_cb);
                        let play_gen_arc = Arc::clone(&play_gen_cb);
                        let session_arc = Arc::clone(&session_id_cb);
                        let rt_for_deck = rt_handle.clone();

                        rt_handle.spawn(async move {
                            // Invalidate stale cached stream URL so StreamResolver fetches a fresh URL.
                            it.stream_resolver.invalidate_video(&track.video_id);

                            let resolved_res = if was_lossless {
                                match resolver.resolve_addons_only(&track, true, true).await {
                                    Ok(Some(addon_src)) => Ok(addon_src),
                                    _ => resolver.resolve_innertube_only(&track).await,
                                }
                            } else {
                                resolver.resolve_innertube_only(&track).await
                            };

                            let is_stale = || {
                                play_gen_arc.load(Ordering::Acquire) != expected_play_gen
                                    || session_arc.load(Ordering::Acquire) != cur_session
                            };

                            if is_stale() {
                                return;
                            }

                            let recovery_result: CoreResult<AudioFormatInfo> = match resolved_res {
                                Ok(resolved) => {
                                    let spec = resolved_source_to_audio_spec(resolved);
                                    let start_paused = audio_engine.playback_state().status
                                        == PlaybackStatus::Paused;
                                    match run_blocking_audio(|| {
                                        audio_engine.load_and_play_at(
                                            spec,
                                            track.clone(),
                                            Some(rt_for_deck),
                                            Some(last_pos_ms),
                                            start_paused,
                                        )
                                    }) {
                                        Ok(format_info) => {
                                            // Ensure playback did not silently restart from 0ms.
                                            let st_after = audio_engine.playback_state();
                                            if last_pos_ms > 1_000 && st_after.position_ms == 0 {
                                                run_blocking_audio(|| {
                                                    audio_engine.seek_to(last_pos_ms)
                                                })
                                                .map(|_| format_info)
                                            } else {
                                                Ok(format_info)
                                            }
                                        }
                                        Err(err) => Err(err),
                                    }
                                }
                                Err(err) => Err(err),
                            };

                            if is_stale() {
                                return;
                            }

                            match recovery_result {
                                Ok(format_info) => {
                                    let recovered_state = audio_engine.playback_state();
                                    tracing::info!(
                                        video_id = %track.video_id,
                                        resumed_position_ms = recovered_state.position_ms,
                                        source = %format_info.source_name,
                                        "Mid-playback stream auto-recovery succeeded"
                                    );
                                    if recovered_state.status == PlaybackStatus::Playing {
                                        if let Ok(mut tracker) = history.lock() {
                                            tracker.resume();
                                        }
                                    }
                                    discord.notify_seek(recovered_state.clone());
                                    let _ = ev_tx.send(EngineEvent::AudioFormatChanged(Some(
                                        format_info,
                                    )));
                                    let _ = ev_tx.send(EngineEvent::Progress {
                                        position_ms: recovered_state.position_ms,
                                        duration_ms: recovered_state.duration_ms,
                                    });
                                    let _ = ev_tx.send(EngineEvent::StateChanged(recovered_state));
                                }
                                Err(rec_err) => {
                                    tracing::warn!(
                                        video_id = %track.video_id,
                                        last_pos_ms,
                                        %rec_err,
                                        original_error = %message,
                                        "Mid-playback stream auto-recovery failed; emitting PlaybackError"
                                    );
                                    if let Ok(mut tracker) = history.lock() {
                                        tracker.pause(&db_rec);
                                    }
                                    let failed_state = audio_engine.mark_stopped_at(last_pos_ms);
                                    discord.update_playback(failed_state.clone());
                                    let _ = ev_tx
                                        .send(EngineEvent::StateChanged(failed_state.clone()));
                                    let _ = ev_tx.send(EngineEvent::PlaybackError {
                                        message: format!(
                                            "{rec_err} (after mid-stream error: {message})"
                                        ),
                                        state: failed_state,
                                    });
                                }
                            }
                        });
                        return;
                    }
                }

                if let Ok(mut tracker) = history_cb.lock() {
                    tracker.pause(&db_cb);
                }
                tracing::warn!(%message, "Audio pipeline reported playback error");
                discord_cb.update_playback(state.clone());
                let _ = events_cb.send(EngineEvent::StateChanged(state.clone()));
                let _ = events_cb.send(EngineEvent::PlaybackError { message, state });
            }
        });

        Ok(Self {
            db,
            innertube,
            spotify,
            addons,
            local_library,
            source_resolver,
            audio,
            lyrics,
            discord,
            queue,
            history_tracker,
            played_session_ids,
            autoplay_fetch_gen,
            play_request_gen,
            playback_session_id,
            prebuffered_entry_key,
            prebuffer_in_flight_key,
            runtime_handle,
            events,
        })
    }

    /// Publishes an event to all subscribers (used by auxiliary managers such as Listen Together).
    pub fn publish_event(&self, event: EngineEvent) {
        let _ = self.events.send(event);
    }

    pub fn subscribe(&self) -> broadcast::Receiver<EngineEvent> {
        self.events.subscribe()
    }

    pub fn playback_state(&self) -> PlaybackState {
        let state = self.audio.playback_state();
        if state.status == PlaybackStatus::Playing {
            let report = if let Ok(mut tracker) = self.history_tracker.lock() {
                tracker.checkpoint_if_threshold_reached(&self.db, false);
                tracker.take_activity_report()
            } else {
                None
            };
            if let Some((video_id, listened_ms, duration_ms)) = report {
                self.spawn_share_listening_activity(video_id, listened_ms, duration_ms);
            }
        }
        state
    }

    /// Non-blocking background report of listening activity to YouTube Music history.
    fn spawn_share_listening_activity(
        &self,
        video_id: String,
        listened_ms: u64,
        duration_ms: Option<u64>,
    ) {
        if !self.innertube.has_auth() {
            return;
        }
        let enabled = self
            .db
            .get_ui_content_preferences()
            .map(|p| p.share_listening_activity)
            .unwrap_or(true);
        if !enabled {
            return;
        }
        let handle = tokio::runtime::Handle::try_current()
            .ok()
            .or_else(|| self.runtime_handle.read().ok().and_then(|g| g.clone()));
        let Some(handle) = handle else {
            return;
        };
        let it = self.innertube.clone();
        handle.spawn(async move {
            match it
                .report_listening_activity(&video_id, listened_ms, duration_ms)
                .await
            {
                Ok(_) => {}
                Err(err) => tracing::debug!(%err, "Share listening activity failed"),
            }
        });
    }

    pub fn play(&self) -> PlaybackState {
        let state = self.audio.play();
        if let Ok(mut tracker) = self.history_tracker.lock() {
            tracker.resume();
        }
        self.discord.notify_seek(state.clone());
        let _ = self.events.send(EngineEvent::StateChanged(state.clone()));
        state
    }

    pub fn pause(&self) -> PlaybackState {
        let state = self.audio.pause();
        if let Some(ref track) = state.current_track {
            Self::persist_last_session(&self.db, track, state.position_ms);
        }
        if let Ok(mut tracker) = self.history_tracker.lock() {
            tracker.pause(&self.db);
        }
        self.discord.update_playback(state.clone());
        let _ = self.events.send(EngineEvent::StateChanged(state.clone()));
        state
    }

    pub fn stop(&self) -> PlaybackState {
        self.play_request_gen.fetch_add(1, Ordering::AcqRel);
        self.playback_session_id.fetch_add(1, Ordering::AcqRel);
        if let Ok(mut key) = self.prebuffered_entry_key.lock() {
            *key = None;
        }
        let state = self.audio.stop();
        if let Ok(mut tracker) = self.history_tracker.lock() {
            tracker.finalize_current(&self.db);
        }
        self.discord.update_playback(state.clone());
        let _ = self.events.send(EngineEvent::StateChanged(state.clone()));
        state
    }

    pub fn toggle_playback(&self) -> PlaybackState {
        let state = self.audio.toggle_playback();
        if state.status == PlaybackStatus::Playing {
            if let Ok(mut tracker) = self.history_tracker.lock() {
                tracker.resume();
            }
            self.discord.notify_seek(state.clone());
        } else {
            if let Ok(mut tracker) = self.history_tracker.lock() {
                tracker.pause(&self.db);
            }
            self.discord.update_playback(state.clone());
        }
        let _ = self.events.send(EngineEvent::StateChanged(state.clone()));
        state
    }

    pub fn seek_to(&self, position_ms: u64) -> CoreResult<PlaybackState> {
        let state = self.audio.seek_to(position_ms)?;
        if let Some(ref track) = state.current_track {
            Self::persist_last_session(&self.db, track, state.position_ms);
        }
        self.discord.notify_seek(state.clone());
        let _ = self.events.send(EngineEvent::Progress {
            position_ms: state.position_ms,
            duration_ms: state.duration_ms,
        });
        let _ = self.events.send(EngineEvent::StateChanged(state.clone()));
        Ok(state)
    }

    /// Returns persisted Discord Rich Presence settings.
    pub fn get_discord_rpc_settings(&self) -> CoreResult<DiscordRpcSettings> {
        self.db.get_discord_rpc_settings()
    }

    /// Saves Discord Rich Presence settings to SQLite and applies them live.
    pub fn update_discord_rpc_settings(
        &self,
        settings: DiscordRpcSettings,
    ) -> CoreResult<DiscordRpcSettings> {
        let saved = self.db.set_discord_rpc_settings(&settings)?;
        self.discord.update_settings(saved.clone());
        if saved.enabled {
            let current = self.audio.playback_state();
            if current.current_track.is_some() {
                self.discord.notify_seek(current);
            }
        }
        Ok(saved)
    }

    /// Returns the live Discord Desktop IPC connection status.
    pub fn get_discord_rpc_status(&self) -> DiscordRpcStatus {
        self.discord.status()
    }

    /// Clears any active Discord Rich Presence activity and closes IPC cleanly.
    pub fn shutdown_discord_rpc(&self) {
        self.discord.shutdown();
    }

    /// Injects (or clears) the optional browser-backed `WEB_REMIX` solver.
    pub fn set_web_remix_solver(
        &self,
        solver: Option<Arc<dyn crate::innertube::WebRemixSolver>>,
    ) {
        self.innertube.set_web_remix_solver(solver);
    }

    /// Releases any active hidden `WEB_REMIX` solver resources immediately.
    pub fn shutdown_web_remix_solver(&self) {
        self.innertube.stream_resolver.shutdown_solver();
    }

    pub fn set_volume(&self, volume: f32) -> PlaybackState {
        let state = self.audio.set_volume(volume);
        let _ = self.events.send(EngineEvent::VolumeChanged {
            volume: state.volume,
            muted: state.muted,
        });
        state
    }

    pub fn set_muted(&self, muted: bool) -> PlaybackState {
        let state = self.audio.set_muted(muted);
        let _ = self.events.send(EngineEvent::VolumeChanged {
            volume: state.volume,
            muted: state.muted,
        });
        state
    }

    pub fn set_crossfade_seconds(&self, seconds: f32) -> PlaybackState {
        let state = self.audio.set_crossfade_seconds(seconds);
        if let Ok(mut saved) = self.db.get_dsp_settings() {
            saved.crossfade_seconds = state.crossfade_seconds;
            let _ = self.db.set_dsp_settings(&saved);
        }
        let _ = self.events.send(EngineEvent::StateChanged(state.clone()));
        state
    }

    /// Lists all active WASAPI / system audio output devices on this machine.
    pub fn list_audio_output_devices(&self) -> CoreResult<Vec<AudioOutputDevice>> {
        AudioEngine::list_output_devices()
    }

    /// Dynamically switches the active WASAPI output device (`None` = Windows System Default)
    /// and persists the selection to SQLite `app_settings`.
    pub fn set_audio_output_device(
        &self,
        device_name: Option<String>,
    ) -> CoreResult<Option<String>> {
        let applied = self.audio.set_output_device(device_name)?;
        self.db.set_audio_output_device(applied.as_deref())
    }

    /// Returns the persisted Playback & Audio DSP settings from SQLite `app_settings`.
    pub fn get_dsp_settings(&self) -> CoreResult<DspSettings> {
        self.db.get_dsp_settings()
    }

    /// Updates and persists `DspSettings` to SQLite `app_settings` and applies them live to `DspChain`.
    pub fn update_dsp_settings(&self, mut settings: DspSettings) -> CoreResult<DspSettings> {
        // Keep output_device_name aligned with the currently selected device unless explicitly set.
        if settings.output_device_name.is_none() {
            if let Ok(current) = self.db.get_dsp_settings() {
                settings.output_device_name = current.output_device_name;
            }
        }
        let saved = self.db.set_dsp_settings(&settings)?;
        let applied = self.audio.update_dsp_settings(saved);
        let state = self.audio.playback_state();
        let _ = self.events.send(EngineEvent::StateChanged(state));
        Ok(applied)
    }

    pub fn queue_snapshot(&self) -> QueueTimeline {
        self.queue
            .read()
            .expect("queue lock poisoned")
            .clone()
    }

    /// Returns whether YouTube Music AutoPlay radio is currently enabled.
    pub fn get_autoplay_enabled(&self) -> bool {
        self.queue
            .read()
            .expect("queue lock poisoned")
            .autoplay_enabled
    }

    /// Enables or disables AutoPlay, persists the choice to SQLite `app_settings`,
    /// emits `EngineEvent::QueueChanged`, and populates/clears the `Autoplay` tier.
    pub async fn set_autoplay_enabled(&self, enabled: bool) -> CoreResult<QueueTimeline> {
        self.db.set_autoplay_enabled(enabled)?;
        let snapshot = {
            let mut q = self.queue.write().expect("queue lock poisoned");
            q.set_autoplay_enabled(enabled);
            q.clone()
        };
        if !enabled {
            self.autoplay_fetch_gen.fetch_add(1, Ordering::AcqRel);
            if let Ok(mut key) = self.prebuffered_entry_key.lock() {
                *key = None;
            }
            self.audio.clear_standby();
        }
        let _ = self.events.send(EngineEvent::QueueChanged(snapshot.clone()));

        if enabled {
            match self.refresh_autoplay_queue().await {
                Ok(updated) => return Ok(updated),
                Err(err) => {
                    tracing::warn!(%err, "Failed to populate AutoPlay queue immediately after enabling");
                }
            }
        }
        Ok(snapshot)
    }

    /// Refreshes the `Autoplay` tier from YouTube Music Radio (`RDAMVM<current_video_id>`),
    /// filtering duplicates against the active track, queue tiers, and session history.
    pub async fn refresh_autoplay_queue(&self) -> CoreResult<QueueTimeline> {
        fetch_and_apply_autoplay(
            self.innertube.clone(),
            Arc::clone(&self.queue),
            Arc::clone(&self.played_session_ids),
            Arc::clone(&self.autoplay_fetch_gen),
            self.events.clone(),
            true,
        )
        .await
    }

    fn spawn_background_autoplay(&self, force_replace: bool) {
        let handle = tokio::runtime::Handle::try_current().ok().or_else(|| {
            self.runtime_handle
                .read()
                .ok()
                .and_then(|g| g.clone())
        });
        let Some(handle) = handle else {
            return;
        };
        let it = self.innertube.clone();
        let q_arc = Arc::clone(&self.queue);
        let p_arc = Arc::clone(&self.played_session_ids);
        let g_arc = Arc::clone(&self.autoplay_fetch_gen);
        let ev_tx = self.events.clone();
        handle.spawn(async move {
            if let Err(err) =
                fetch_and_apply_autoplay(it, q_arc, p_arc, g_arc, ev_tx, force_replace).await
            {
                tracing::debug!(%err, "Background AutoPlay radio fetch failed");
            }
        });
    }

    pub fn play_next(&self, track: Track) -> QueueTimeline {
        let snapshot = {
            let mut q = self.queue.write().expect("queue lock poisoned");
            q.play_next(track);
            q.clone()
        };
        let _ = self.events.send(EngineEvent::QueueChanged(snapshot.clone()));
        snapshot
    }

    pub fn add_to_queue(&self, track: Track) -> QueueTimeline {
        let snapshot = {
            let mut q = self.queue.write().expect("queue lock poisoned");
            q.add_to_queue(track);
            q.clone()
        };
        let _ = self.events.send(EngineEvent::QueueChanged(snapshot.clone()));
        snapshot
    }

    pub fn remove_queue_item(&self, queue_entry_id: &str) -> QueueTimeline {
        let snapshot = {
            let mut q = self.queue.write().expect("queue lock poisoned");
            q.remove_item(queue_entry_id);
            q.clone()
        };
        let _ = self.events.send(EngineEvent::QueueChanged(snapshot.clone()));
        snapshot
    }

    pub fn clear_user_queue(&self) -> QueueTimeline {
        let snapshot = {
            let mut q = self.queue.write().expect("queue lock poisoned");
            q.clear_user_queue();
            q.clone()
        };
        let _ = self.events.send(EngineEvent::QueueChanged(snapshot.clone()));
        snapshot
    }

    pub fn set_repeat_mode(&self, mode: RepeatMode) -> QueueTimeline {
        self.audio.set_repeat_one(mode == RepeatMode::One);
        let snapshot = {
            let mut q = self.queue.write().expect("queue lock poisoned");
            q.set_repeat_mode(mode);
            q.clone()
        };
        let _ = self.events.send(EngineEvent::QueueChanged(snapshot.clone()));
        snapshot
    }

    /// Invalidates any pre-buffered Standby Deck track if it no longer matches `peek_next()`.
    fn invalidate_standby_if_stale(&self) {
        let next_key = {
            let q = self.queue.read().expect("queue lock poisoned");
            if q.repeat_mode == RepeatMode::One {
                None
            } else {
                q.peek_next().map(track_entry_key)
            }
        };
        let is_stale = self
            .prebuffered_entry_key
            .lock()
            .map(|k| k.as_deref() != next_key.as_deref())
            .unwrap_or(true);
        if is_stale {
            if let Ok(mut key) = self.prebuffered_entry_key.lock() {
                *key = None;
            }
            if let Ok(mut inflight) = self.prebuffer_in_flight_key.lock() {
                if inflight.as_deref() != next_key.as_deref() {
                    *inflight = None;
                }
            }
            self.audio.clear_standby();
        }
    }

    pub fn toggle_shuffle(&self) -> QueueTimeline {
        let snapshot = {
            let mut q = self.queue.write().expect("queue lock poisoned");
            q.toggle_shuffle();
            q.clone()
        };
        // Immediately cancel any stale Standby Deck buffer so the next pre-buffer loads
        // the newly shuffled (or restored) upcoming track.
        self.invalidate_standby_if_stale();
        let _ = self.events.send(EngineEvent::QueueChanged(snapshot.clone()));
        snapshot
    }

    pub fn start_context_queue(
        &self,
        tracks: Vec<Track>,
        selected_index: usize,
        source_title: Option<&str>,
    ) -> Option<Track> {
        let (current, snapshot) = {
            let mut q = self.queue.write().expect("queue lock poisoned");
            q.start_context(tracks, selected_index, source_title);
            (q.current_track().cloned(), q.clone())
        };
        let _ = self.events.send(EngineEvent::QueueChanged(snapshot));
        current
    }

    fn persist_last_session(db: &Database, track: &Track, position_ms: u64) {
        if track.video_id.trim().is_empty() {
            return;
        }
        let session = PersistedPlaybackSession {
            track: track.clone(),
            position_ms,
            is_video: track.is_video,
            updated_at: Utc::now().timestamp(),
        };
        if let Err(err) = db.set_last_playback_session(&session) {
            tracing::debug!(%err, video_id = %track.video_id, "Failed to persist last playback session");
        }
    }

    /// When `prefer_music_only` is enabled and `track.is_video` is true, resolves the official
    /// studio ATV counterpart before any add-on or InnerTube stream lookup.
    async fn maybe_resolve_atv_track(&self, track: Track) -> (Track, bool) {
        if !is_local_track_id(&track.video_id)
            && track.is_video
            && self
                .db
                .get_ui_content_preferences()
                .map(|p| p.prefer_music_only)
                .unwrap_or(true)
        {
            if let Ok(Some(atv_track)) = self.innertube.resolve_official_audio_track(&track).await {
                tracing::info!(
                    original_video_id = %track.video_id,
                    atv_video_id = %atv_track.video_id,
                    title = %atv_track.title,
                    "Resolved official ATV audio version for prefer_music_only"
                );
                return (atv_track, true);
            }
        }
        (track, false)
    }

    /// Restores the last persisted playback session on startup (paused at its last position),
    /// ensuring `is_video` is preserved and ATV resolution runs before add-on lookup.
    pub async fn restore_last_session(
        &self,
        output_supports_lossless: bool,
    ) -> CoreResult<Option<PlaybackState>> {
        let Some(session) = self.db.get_last_playback_session()? else {
            return Ok(None);
        };
        let mut track = session.track;
        track.is_video = track.is_video || session.is_video;
        if track.video_id.trim().is_empty() {
            return Ok(None);
        }

        let initial_gen = self.play_request_gen.load(Ordering::Acquire);
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            if let Ok(mut slot) = self.runtime_handle.write() {
                *slot = Some(handle);
            }
        }

        // Always resolve official ATV counterpart BEFORE add-on lookup when prefer_music_only is on.
        let (resolved_track, upgraded_to_atv) = self.maybe_resolve_atv_track(track).await;
        track = resolved_track;

        if self.play_request_gen.load(Ordering::Acquire) != initial_gen {
            return Ok(None);
        }

        if upgraded_to_atv {
            Self::persist_last_session(&self.db, &track, session.position_ms);
        }

        let (spec, fallback_notice) = self
            .resolve_audio_source_spec_with_notice(&track, output_supports_lossless, false)
            .await?;

        if self.play_request_gen.load(Ordering::Acquire) != initial_gen {
            return Ok(None);
        }

        let queue_snapshot = {
            let mut q = self.queue.write().expect("queue lock poisoned");
            q.start_one_off(track.clone(), track.playback_source.as_deref());
            q.clone()
        };
        let _ = self.events.send(EngineEvent::QueueChanged(queue_snapshot));
        let _ = self.events.send(EngineEvent::TrackChanged(Some(track.clone())));

        let rt_handle = tokio::runtime::Handle::current();
        let resume_pos = (session.position_ms > 0).then_some(session.position_ms);
        let format_info = run_blocking_audio(|| {
            self.audio.load_and_play_at(
                spec,
                track.clone(),
                Some(rt_handle),
                resume_pos,
                true, // Start paused on startup restore
            )
        })?;

        if self.play_request_gen.load(Ordering::Acquire) != initial_gen {
            return Ok(None);
        }

        let state = self.audio.playback_state();
        let _ = self
            .events
            .send(EngineEvent::AudioFormatChanged(Some(format_info)));
        let _ = self.events.send(EngineEvent::Progress {
            position_ms: state.position_ms,
            duration_ms: state.duration_ms,
        });
        let _ = self.events.send(EngineEvent::StateChanged(state.clone()));
        if let Some(notice) = fallback_notice {
            let _ = self.events.send(EngineEvent::PlaybackNotice(notice));
        }
        Ok(Some(state))
    }

    async fn play_resolved_track(
        &self,
        mut track: Track,
        output_supports_lossless: bool,
        force_refresh_autoplay: bool,
    ) -> CoreResult<AudioFormatInfo> {
        let req_gen = self.play_request_gen.fetch_add(1, Ordering::AcqRel) + 1;
        self.playback_session_id.fetch_add(1, Ordering::AcqRel);

        // Capture the active Tokio runtime handle so decoder-thread callbacks
        // (gapless TrackPromoted) can spawn async AutoPlay top-ups.
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            if let Ok(mut slot) = self.runtime_handle.write() {
                *slot = Some(handle);
            }
        }
        if let Ok(mut key) = self.prebuffered_entry_key.lock() {
            *key = None;
        }
        record_session_video_id(&self.played_session_ids, &track.video_id);
        self.spawn_background_autoplay(force_refresh_autoplay);

        // Fast path: if the Standby Deck already pre-buffered this exact track, promote it
        // immediately (<1ms) without re-querying add-ons or InnerTube.
        if let Ok(Some(format_info)) =
            run_blocking_audio(|| self.audio.promote_standby_if_matches(&track.video_id))
        {
            let mut state = self.audio.playback_state();
            state.position_ms = 0;
            if let Ok(mut tracker) = self.history_tracker.lock() {
                tracker.start_session(
                    &self.db,
                    track.clone(),
                    Some(format_info.source_name.clone()),
                );
            }
            self.discord.notify_seek(state.clone());
            let _ = self.events.send(EngineEvent::TrackChanged(Some(track)));
            let _ = self
                .events
                .send(EngineEvent::AudioFormatChanged(Some(format_info.clone())));
            let _ = self.events.send(EngineEvent::Progress {
                position_ms: 0,
                duration_ms: state.duration_ms,
            });
            let _ = self.events.send(EngineEvent::StateChanged(state));
            return Ok(format_info);
        }

        // Broadcast Buffering + TrackChanged immediately so UI shows the buffer spinner
        // during Next/Previous/Queue/Auto-advance stream resolution.
        let mut buffering_state = self.audio.playback_state();
        buffering_state.status = PlaybackStatus::Buffering;
        buffering_state.current_track = Some(track.clone());
        buffering_state.position_ms = 0;
        buffering_state.duration_ms = track.duration_ms.unwrap_or(0);
        let _ = self.events.send(EngineEvent::TrackChanged(Some(track.clone())));
        let _ = self
            .events
            .send(EngineEvent::StateChanged(buffering_state));

        // When `prefer_music_only` is enabled, automatically resolve official ATV audio
        // tracks instead of music video uploads BEFORE add-on / InnerTube stream lookup.
        let (resolved_track, upgraded_to_atv) = self.maybe_resolve_atv_track(track).await;
        if self.play_request_gen.load(Ordering::Acquire) != req_gen {
            return Ok(self
                .audio
                .playback_state()
                .audio_format
                .unwrap_or(AudioFormatInfo {
                    codec: "unknown".to_string(),
                    sample_rate_hz: None,
                    bit_depth: None,
                    bitrate_kbps: None,
                    channels: None,
                    source_name: "Superseded".to_string(),
                    is_lossless: false,
                    is_hi_res: false,
                }));
        }
        track = resolved_track;
        if upgraded_to_atv {
            let _ = self.events.send(EngineEvent::TrackChanged(Some(track.clone())));
        }

        // Ensure duration_ms is populated before add-on resolution so TrackMatcher's strict ±4s
        // duration gate always rejects sped-up / slowed / extended takes from add-ons.
        if !is_local_track_id(&track.video_id)
            && track.duration_ms.is_none()
            && !track.video_id.trim().is_empty()
        {
            if let Ok(watch_q) = self.innertube.next(&track.video_id).await {
                if let Some(first) = watch_q.tracks.into_iter().next() {
                    if first.duration_ms.is_some() {
                        track.duration_ms = first.duration_ms;
                    }
                    if track.album_name.is_none() && first.album_name.is_some() {
                        track.album_name = first.album_name;
                    }
                }
            }
        }

        if self.play_request_gen.load(Ordering::Acquire) != req_gen {
            return Ok(self
                .audio
                .playback_state()
                .audio_format
                .unwrap_or(AudioFormatInfo {
                    codec: "unknown".to_string(),
                    sample_rate_hz: None,
                    bit_depth: None,
                    bitrate_kbps: None,
                    channels: None,
                    source_name: "Superseded".to_string(),
                    is_lossless: false,
                    is_hi_res: false,
                }));
        }

        let (spec, fallback_notice) = match self
            .resolve_audio_source_spec_with_notice(&track, output_supports_lossless, false)
            .await
        {
            Ok(res) => res,
            Err(err) => {
                if self.play_request_gen.load(Ordering::Acquire) == req_gen {
                    let mut failed_state = self.audio.playback_state();
                    if failed_state.current_track.is_none() {
                        failed_state.current_track = Some(track.clone());
                        if failed_state.duration_ms == 0 {
                            failed_state.duration_ms = track.duration_ms.unwrap_or(0);
                        }
                    }
                    if failed_state.status == PlaybackStatus::Buffering {
                        failed_state.status = PlaybackStatus::Paused;
                    }
                    let _ = self.events.send(EngineEvent::StateChanged(failed_state));
                }
                return Err(err);
            }
        };

        if self.play_request_gen.load(Ordering::Acquire) != req_gen {
            return Ok(self
                .audio
                .playback_state()
                .audio_format
                .unwrap_or(AudioFormatInfo {
                    codec: "unknown".to_string(),
                    sample_rate_hz: None,
                    bit_depth: None,
                    bitrate_kbps: None,
                    channels: None,
                    source_name: "Superseded".to_string(),
                    is_lossless: false,
                    is_hi_res: false,
                }));
        }

        let rt_handle = tokio::runtime::Handle::current();
        let format_info = match run_blocking_audio(|| {
            self.audio
                .load_and_play(spec, track.clone(), Some(rt_handle))
        }) {
            Ok(info) => info,
            Err(err) => {
                if self.play_request_gen.load(Ordering::Acquire) == req_gen {
                    let mut failed_state = self.audio.playback_state();
                    if failed_state.current_track.is_none() {
                        failed_state.current_track = Some(track.clone());
                        if failed_state.duration_ms == 0 {
                            failed_state.duration_ms = track.duration_ms.unwrap_or(0);
                        }
                    }
                    if failed_state.status == PlaybackStatus::Buffering {
                        failed_state.status = PlaybackStatus::Paused;
                    }
                    let _ = self.events.send(EngineEvent::StateChanged(failed_state));
                }
                return Err(err);
            }
        };

        let state = self.audio.playback_state();
        Self::persist_last_session(&self.db, &track, state.position_ms);
        if let Ok(mut tracker) = self.history_tracker.lock() {
            tracker.start_session(&self.db, track, Some(format_info.source_name.clone()));
        }
        self.discord.notify_seek(state.clone());
        let _ = self
            .events
            .send(EngineEvent::AudioFormatChanged(Some(format_info.clone())));
        let _ = self.events.send(EngineEvent::Progress {
            position_ms: state.position_ms,
            duration_ms: state.duration_ms,
        });
        let _ = self.events.send(EngineEvent::StateChanged(state));
        if let Some(notice) = fallback_notice {
            let _ = self.events.send(EngineEvent::PlaybackNotice(notice));
        }
        Ok(format_info)
    }

    /// Resolves a `Track` (add-ons first -> automatic InnerTube fallback), starts WASAPI
    /// audio playback, and broadcasts `TrackChanged`, `AudioFormatChanged`, `QueueChanged`, and `StateChanged`.
    pub async fn play_track(
        &self,
        track: Track,
        output_supports_lossless: bool,
    ) -> CoreResult<AudioFormatInfo> {
        let snapshot = {
            let mut q = self.queue.write().expect("queue lock poisoned");
            q.start_one_off(track.clone(), track.playback_source.as_deref());
            q.clone()
        };
        let _ = self.events.send(EngineEvent::QueueChanged(snapshot));
        self.play_resolved_track(track, output_supports_lossless, true)
            .await
    }

    /// Starts playback of an ordered context (Album, Artist Top Songs, Playlist), optionally shuffled.
    pub async fn play_context(
        &self,
        mut tracks: Vec<Track>,
        start_index: usize,
        shuffle: bool,
        source_title: Option<&str>,
        output_supports_lossless: bool,
    ) -> CoreResult<Option<AudioFormatInfo>> {
        if tracks.is_empty() {
            return Ok(None);
        }
        if shuffle && tracks.len() > 1 {
            tracks.shuffle(&mut rand::rng());
        }
        let idx = if shuffle { 0 } else { start_index.min(tracks.len() - 1) };
        let Some(first) = self.start_context_queue(tracks, idx, source_title) else {
            return Ok(None);
        };
        let fmt = self
            .play_resolved_track(first, output_supports_lossless, true)
            .await?;
        Ok(Some(fmt))
    }

    /// Advances the queue to the next track and starts playback if available.
    pub async fn play_next_in_queue(
        &self,
        output_supports_lossless: bool,
    ) -> CoreResult<Option<AudioFormatInfo>> {
        let (next, snapshot) = {
            let mut q = self.queue.write().expect("queue lock poisoned");
            let next = q.advance_next().cloned();
            (next, q.clone())
        };
        let _ = self.events.send(EngineEvent::QueueChanged(snapshot));
        match next {
            Some(track) => Ok(Some(
                self.play_resolved_track(track, output_supports_lossless, false)
                    .await?,
            )),
            None => Ok(None),
        }
    }

    /// Moves to the previous track in the queue and starts playback if available.
    pub async fn play_previous_in_queue(
        &self,
        output_supports_lossless: bool,
    ) -> CoreResult<Option<AudioFormatInfo>> {
        let (prev, snapshot) = {
            let mut q = self.queue.write().expect("queue lock poisoned");
            let prev = q.advance_previous().cloned();
            (prev, q.clone())
        };
        let _ = self.events.send(EngineEvent::QueueChanged(snapshot));
        match prev {
            Some(track) => Ok(Some(
                self.play_resolved_track(track, output_supports_lossless, false)
                    .await?,
            )),
            None => Ok(None),
        }
    }

    /// Jumps to a specific queue index enforcing 3-tier invariants and plays that track.
    pub async fn jump_to_queue_index(
        &self,
        index: usize,
        output_supports_lossless: bool,
    ) -> CoreResult<Option<AudioFormatInfo>> {
        let (target, was_autoplay, snapshot) = {
            let mut q = self.queue.write().expect("queue lock poisoned");
            let was_autoplay = q
                .tracks
                .get(index)
                .is_some_and(|t| t.queue_tier == QueueTier::Autoplay);
            let target = q.jump_to(index).cloned();
            (target, was_autoplay, q.clone())
        };
        let _ = self.events.send(EngineEvent::QueueChanged(snapshot));
        match target {
            Some(track) => Ok(Some(
                self.play_resolved_track(track, output_supports_lossless, was_autoplay)
                    .await?,
            )),
            None => Ok(None),
        }
    }

    /// Resolves and plays a YouTube Music `video_id` directly to Windows speakers via WASAPI.
    pub async fn play_video_id(&self, video_id: &str) -> CoreResult<(Track, AudioFormatInfo)> {
        let mut track = Track {
            video_id: video_id.trim().to_string(),
            title: video_id.trim().to_string(),
            artist: "YouTube Music".to_string(),
            artists: Vec::new(),
            album_id: None,
            album_name: None,
            duration_ms: None,
            thumbnail_url: None,
            is_video: false,
            is_explicit: None,
            queue_tier: QueueTier::Context,
            queue_entry_id: None,
            playback_source: Some("YouTube Music".to_string()),
        };

        // Enrich metadata from `next` if available (non-fatal if offline/anonymous fails).
        if let Ok(watch_q) = self.innertube.next(video_id).await {
            if let Some(first) = watch_q.tracks.into_iter().next() {
                track = first;
            }
        }

        let format_info = self.play_track(track.clone(), true).await?;
        Ok((track, format_info))
    }

    /// Pre-buffers the next track in `QueueTimeline` into the Standby Deck for gapless playback.
    pub async fn prebuffer_next_in_queue(
        &self,
        output_supports_lossless: bool,
    ) -> CoreResult<Option<AudioFormatInfo>> {
        let (next_track, is_repeat_one) = {
            let q = self.queue.read().expect("queue lock poisoned");
            (q.peek_next().cloned(), q.repeat_mode == RepeatMode::One)
        };
        if is_repeat_one {
            if let Ok(mut key) = self.prebuffered_entry_key.lock() {
                *key = None;
            }
            self.audio.clear_standby();
            return Ok(None);
        }
        let Some(track) = next_track else {
            if let Ok(mut key) = self.prebuffered_entry_key.lock() {
                *key = None;
            }
            self.audio.clear_standby();
            return Ok(None);
        };
        let entry_key = track_entry_key(&track);
        if let Ok(key) = self.prebuffered_entry_key.lock() {
            if key.as_deref() == Some(entry_key.as_str()) {
                return Ok(None);
            }
        }
        {
            let mut in_flight = self
                .prebuffer_in_flight_key
                .lock()
                .expect("prebuffer_in_flight_key lock poisoned");
            if in_flight.as_deref() == Some(entry_key.as_str()) {
                return Ok(None);
            }
            *in_flight = Some(entry_key.clone());
        }
        let _in_flight_guard = InFlightKeyGuard {
            slot: Arc::clone(&self.prebuffer_in_flight_key),
            expected: entry_key.clone(),
        };

        let (track, _) = self.maybe_resolve_atv_track(track).await;
        let spec = self
            .resolve_audio_source_spec(&track, output_supports_lossless, false)
            .await?;

        // Re-verify the target is still next in queue after async stream resolution.
        let still_next = {
            let q = self.queue.read().expect("queue lock poisoned");
            q.repeat_mode != RepeatMode::One
                && q.peek_next()
                    .is_some_and(|t| track_entry_key(t) == entry_key)
        };
        if !still_next {
            return Ok(None);
        }

        let rt_handle = tokio::runtime::Handle::current();
        let format = run_blocking_audio(|| {
            self.audio.prebuffer_standby(spec, track, Some(rt_handle))
        })?;
        if let Ok(mut key) = self.prebuffered_entry_key.lock() {
            *key = Some(entry_key);
        }
        Ok(Some(format))
    }

    /// Reads the persisted lossless add-on resolution mode (`BeforePlay`, `ManualOnDemand`, or `Disabled`).
    pub fn addon_resolution_mode(&self) -> CoreResult<AddonResolutionMode> {
        self.db.get_addon_resolution_mode()
    }

    /// Updates and persists the lossless add-on resolution mode in SQLite.
    pub fn set_addon_resolution_mode(
        &self,
        mode: AddonResolutionMode,
    ) -> CoreResult<AddonResolutionMode> {
        self.db.set_addon_resolution_mode(mode)?;
        Ok(mode)
    }

    /// Manually resolves enabled add-ons for the currently active track and switches playback
    /// to the lossless stream while seeking back to the last playback position.
    pub async fn upgrade_current_track_to_lossless(
        &self,
        output_supports_lossless: bool,
    ) -> CoreResult<AudioFormatInfo> {
        let initial_state = self.audio.playback_state();
        let mut track = initial_state.current_track.ok_or_else(|| {
            CoreError::InvalidInput("No track is currently active to upgrade".to_string())
        })?;

        if let Some(existing_fmt) = initial_state.audio_format {
            if existing_fmt.is_lossless {
                return Ok(existing_fmt);
            }
        }

        if track.duration_ms.is_none() && initial_state.duration_ms > 0 {
            track.duration_ms = Some(initial_state.duration_ms);
        }

        // Enrich missing album / duration_ms metadata from InnerTube so `/search` receives
        // complete track metadata (`title`, `artist`, `album`, `duration_ms`).
        if (track.duration_ms.is_none() || track.album_name.is_none())
            && !track.video_id.trim().is_empty()
        {
            if let Ok(watch_q) = self.innertube.next(&track.video_id).await {
                if let Some(first) = watch_q.tracks.into_iter().next() {
                    if track.duration_ms.is_none() && first.duration_ms.is_some() {
                        track.duration_ms = first.duration_ms;
                    }
                    if track.album_name.is_none() && first.album_name.is_some() {
                        track.album_name = first.album_name;
                    }
                }
            }
        }

        let resolved = self
            .source_resolver
            .resolve_addons_only(&track, output_supports_lossless, true)
            .await?
            .ok_or_else(|| {
                CoreError::LosslessUnavailable(
                    "Versi lossless tidak tersedia untuk lagu ini".to_string(),
                )
            })?;

        let spec = self.resolved_source_to_spec(&track, resolved).await?;

        // Capture fresh position right before swapping so playback resumes seamlessly.
        let latest_state = self.audio.playback_state();
        if latest_state
            .current_track
            .as_ref()
            .is_some_and(|cur| cur.video_id != track.video_id)
        {
            return Err(CoreError::InvalidInput(
                "Active track changed while resolving lossless upgrade".to_string(),
            ));
        }
        let resume_pos_ms = latest_state.position_ms;
        let was_paused = latest_state.status == PlaybackStatus::Paused;

        let rt_handle = tokio::runtime::Handle::current();
        self.playback_session_id.fetch_add(1, Ordering::AcqRel);
        let format_info = run_blocking_audio(|| {
            self.audio.load_and_play_at(
                spec,
                track.clone(),
                Some(rt_handle),
                (resume_pos_ms > 0).then_some(resume_pos_ms),
                was_paused,
            )
        })?;

        let state = self.audio.playback_state();
        Self::persist_last_session(&self.db, &track, state.position_ms);
        if let Ok(mut tracker) = self.history_tracker.lock() {
            tracker.start_session(&self.db, track, Some(format_info.source_name.clone()));
        }
        self.discord.notify_seek(state.clone());
        let _ = self
            .events
            .send(EngineEvent::AudioFormatChanged(Some(format_info.clone())));
        let _ = self.events.send(EngineEvent::Progress {
            position_ms: state.position_ms,
            duration_ms: state.duration_ms,
        });
        let _ = self.events.send(EngineEvent::StateChanged(state));
        Ok(format_info)
    }

    /// Manually switches the currently active track to the original YouTube Music stream
    /// (bypassing external lossless add-ons) while preserving the current playback position.
    pub async fn switch_current_track_to_youtube(&self) -> CoreResult<AudioFormatInfo> {
        let initial_state = self.audio.playback_state();
        let track = initial_state.current_track.ok_or_else(|| {
            CoreError::InvalidInput("No track is currently active to switch".to_string())
        })?;

        if let Some(existing_fmt) = initial_state.audio_format {
            if !existing_fmt.is_lossless
                && existing_fmt
                    .source_name
                    .to_ascii_lowercase()
                    .contains("youtube music")
            {
                return Ok(existing_fmt);
            }
        }

        let resolved = self.source_resolver.resolve_innertube_only(&track).await?;
        let spec = self.resolved_source_to_spec(&track, resolved).await?;

        let latest_state = self.audio.playback_state();
        if latest_state
            .current_track
            .as_ref()
            .is_some_and(|cur| cur.video_id != track.video_id)
        {
            return Err(CoreError::InvalidInput(
                "Active track changed while switching to YouTube Music".to_string(),
            ));
        }
        let resume_pos_ms = latest_state.position_ms;
        let was_paused = latest_state.status == PlaybackStatus::Paused;

        let rt_handle = tokio::runtime::Handle::current();
        self.playback_session_id.fetch_add(1, Ordering::AcqRel);
        let format_info = run_blocking_audio(|| {
            self.audio.load_and_play_at(
                spec,
                track.clone(),
                Some(rt_handle),
                (resume_pos_ms > 0).then_some(resume_pos_ms),
                was_paused,
            )
        })?;

        let state = self.audio.playback_state();
        Self::persist_last_session(&self.db, &track, state.position_ms);
        if let Ok(mut tracker) = self.history_tracker.lock() {
            tracker.start_session(&self.db, track, Some(format_info.source_name.clone()));
        }
        self.discord.notify_seek(state.clone());
        let _ = self
            .events
            .send(EngineEvent::AudioFormatChanged(Some(format_info.clone())));
        let _ = self.events.send(EngineEvent::Progress {
            position_ms: state.position_ms,
            duration_ms: state.duration_ms,
        });
        let _ = self.events.send(EngineEvent::StateChanged(state));
        Ok(format_info)
    }

    async fn resolve_audio_source_spec(
        &self,
        track: &Track,
        output_supports_lossless: bool,
        force_addon_lookup: bool,
    ) -> CoreResult<AudioSourceSpec> {
        let (spec, _) = self
            .resolve_audio_source_spec_with_notice(
                track,
                output_supports_lossless,
                force_addon_lookup,
            )
            .await?;
        Ok(spec)
    }

    async fn resolve_audio_source_spec_with_notice(
        &self,
        track: &Track,
        output_supports_lossless: bool,
        force_addon_lookup: bool,
    ) -> CoreResult<(AudioSourceSpec, Option<PlaybackNotice>)> {
        // Local folders, SMB network shares, and WebDAV tracks bypass add-ons & InnerTube
        // and stream directly through Symphonia + WASAPI with native format telemetry.
        if is_local_track_id(&track.video_id) {
            return Ok((self.local_library.resolve_audio_source(&track.video_id)?, None));
        }

        let mode = self.addon_resolution_mode().unwrap_or_default();
        let (resolved, fallback_notice) = if force_addon_lookup
            || mode == AddonResolutionMode::BeforePlay
        {
            match self
                .source_resolver
                .resolve_addons_with_status(track, output_supports_lossless, force_addon_lookup)
                .await?
            {
                AddonLookupOutcome::Resolved(addon_source) => (addon_source, None),
                AddonLookupOutcome::Skipped => (
                    self.source_resolver.resolve_innertube_only(track).await?,
                    None,
                ),
                AddonLookupOutcome::AddonNoMatch => {
                    let yt = self.source_resolver.resolve_innertube_only(track).await?;
                    let notice = if !force_addon_lookup && mode == AddonResolutionMode::BeforePlay {
                        Some(PlaybackNotice {
                            kind: "addon_fallback".to_string(),
                            reason: AddonFallbackReason::AddonNoMatch,
                            track_video_id: track.video_id.clone(),
                            track_title: track.title.clone(),
                            detail: None,
                        })
                    } else {
                        None
                    };
                    (yt, notice)
                }
                AddonLookupOutcome::AddonNetworkFailed { message } => {
                    let yt = self.source_resolver.resolve_innertube_only(track).await?;
                    let notice = if !force_addon_lookup && mode == AddonResolutionMode::BeforePlay {
                        Some(PlaybackNotice {
                            kind: "addon_fallback".to_string(),
                            reason: AddonFallbackReason::AddonNetworkFailed,
                            track_video_id: track.video_id.clone(),
                            track_title: track.title.clone(),
                            detail: Some(message),
                        })
                    } else {
                        None
                    };
                    (yt, notice)
                }
            }
        } else {
            (
                self.source_resolver.resolve_innertube_only(track).await?,
                None,
            )
        };

        let spec = self.resolved_source_to_spec(track, resolved).await?;
        Ok((spec, fallback_notice))
    }

    async fn resolved_source_to_spec(
        &self,
        _track: &Track,
        resolved: ResolvedSource,
    ) -> CoreResult<AudioSourceSpec> {
        Ok(resolved_source_to_audio_spec(resolved))
    }

    /// Fetches synced lyrics for a track using the multi-provider race + 12h SQLite cache.
    pub async fn fetch_lyrics(&self, query: &LyricsQuery) -> CoreResult<Option<LyricDocument>> {
        self.lyrics.fetch_query(query).await
    }

    /// Fetches Moods & Genres (`FEmusic_moods_and_genres`) with automatic cover resolution
    /// (bounded to 6 concurrent InnerTube requests) backed by the 24h SQLite cover cache.
    pub async fn get_moods_and_genres(&self) -> CoreResult<Vec<MoodCategoryGroup>> {
        self.innertube
            .browse_moods_and_genres_with_cache(Some(&self.db))
            .await
    }

    /// Reads persisted UI/content preferences (music-only, Home filters, zoom, blur, language).
    pub fn get_ui_content_preferences(&self) -> CoreResult<UiContentPreferences> {
        self.db.get_ui_content_preferences()
    }

    /// Updates and persists UI/content preferences in SQLite `app_settings`.
    pub fn update_ui_content_preferences(
        &self,
        prefs: UiContentPreferences,
    ) -> CoreResult<UiContentPreferences> {
        self.db.set_ui_content_preferences(&prefs)
    }

    /// Validates and persists the discrete UI zoom level (`70..=130`, step 10) in SQLite.
    pub fn set_ui_zoom_level(&self, zoom_percent: u32) -> CoreResult<u32> {
        self.db.set_ui_zoom_percent(zoom_percent)
    }

    /// Reads the persisted priority order and enabled flags for all 11 lyrics providers.
    pub fn get_lyrics_sources_config(&self) -> CoreResult<LyricsSourcesConfig> {
        self.db.get_lyrics_sources_config()
    }

    /// Updates and persists the lyrics providers priority & enabled list in SQLite.
    pub fn update_lyrics_sources_config(
        &self,
        config: LyricsSourcesConfig,
    ) -> CoreResult<LyricsSourcesConfig> {
        self.db.set_lyrics_sources_config(&config)
    }

    /// Extracts dominant colors and `BackdropTrio` from an artwork URL and broadcasts `PaletteChanged`.
    pub async fn extract_palette_for_url(&self, artwork_url: &str) -> CoreResult<PaletteColors> {
        let http = crate::palette::build_palette_http_client()?;
        let palette = extract_palette_from_url(&http, artwork_url).await?;
        let _ = self
            .events
            .send(EngineEvent::PaletteChanged(Some(palette.clone())));
        Ok(palette)
    }

    pub fn list_addons(&self) -> CoreResult<Vec<AddonConfig>> {
        self.addons.list()
    }

    pub async fn install_addon(&self, manifest_url: &str) -> CoreResult<AddonConfig> {
        self.addons.install_from_url(manifest_url).await
    }

    pub fn set_addon_enabled(&self, addon_id: &str, enabled: bool) -> CoreResult<bool> {
        self.addons.set_enabled(addon_id, enabled)
    }

    pub fn set_addon_priority(&self, addon_id: &str, priority: i32) -> CoreResult<bool> {
        self.addons.set_priority(addon_id, priority)
    }

    pub fn reorder_addons(&self, ordered_ids: &[String]) -> CoreResult<()> {
        self.addons.reorder(ordered_ids)
    }

    pub fn set_addon_quality(
        &self,
        addon_id: &str,
        picked_quality: Option<&str>,
    ) -> CoreResult<bool> {
        self.addons.set_picked_quality(addon_id, picked_quality)
    }

    pub fn remove_addon(&self, addon_id: &str) -> CoreResult<bool> {
        self.addons.remove(addon_id)
    }

    // ── Local Music & Network Sources (SMB / WebDAV) ──────────────────────

    pub fn list_local_folders(&self) -> CoreResult<Vec<LocalFolder>> {
        self.local_library.list_folders()
    }

    pub fn add_local_folder(
        &self,
        path: &str,
        name: Option<&str>,
    ) -> CoreResult<LocalFolder> {
        self.local_library.add_local_folder(path, name)
    }

    pub fn remove_local_folder(&self, folder_id: &str) -> CoreResult<bool> {
        self.local_library.remove_folder(folder_id)
    }

    pub fn configure_network_share(&self, config: NetworkShareConfig) -> CoreResult<LocalFolder> {
        self.local_library.configure_network_share(config)
    }

    pub async fn scan_local_library(
        &self,
        folder_id: Option<&str>,
    ) -> CoreResult<LocalScanSummary> {
        self.local_library.scan_library(folder_id).await
    }

    pub fn get_local_tracks(
        &self,
        filter_non_music: Option<bool>,
    ) -> CoreResult<Vec<LocalTrack>> {
        self.local_library.get_tracks(filter_non_music)
    }

    pub fn get_local_library_settings(&self) -> CoreResult<LocalLibrarySettings> {
        self.local_library.get_settings()
    }

    pub fn set_local_filter_non_music(&self, enabled: bool) -> CoreResult<LocalLibrarySettings> {
        self.local_library.set_filter_non_music(enabled)
    }

    /// Resolves a track across enabled add-ons with automatic fallback to YouTube Music.
    pub async fn resolve_track(
        &self,
        track: &Track,
        output_supports_lossless: bool,
    ) -> CoreResult<ResolvedSource> {
        self.source_resolver
            .resolve_track(track, output_supports_lossless)
            .await
    }

    /// Saves a YouTube Music session cookie, verifies it via `account/account_menu`,
    /// persists it to SQLite (`auth_sessions`) as the active account without overwriting
    /// other saved accounts, and activates authenticated InnerTube requests.
    pub async fn set_youtube_auth(
        &self,
        cookie_header: String,
        auth_user: Option<String>,
    ) -> CoreResult<YouTubeAuthStatus> {
        let trimmed_cookie = cookie_header.trim().to_string();
        let sapisid = extract_sapisid(&trimmed_cookie)
            .ok_or_else(|| {
                CoreError::InvalidInput(
                    "YouTube cookie header is missing SAPISID / __Secure-3PAPISID / __Secure-1PAPISID"
                        .to_string(),
                )
            })?
            .to_string();

        let effective_auth_user = auth_user
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "0".to_string());

        self.innertube.set_auth(Some(InnerTubeAuth {
            cookie: trimmed_cookie.clone(),
            data_sync_id: None,
            page_id: None,
            auth_user: Some(effective_auth_user.clone()),
        }));

        let (display_name, email, avatar_url) = match self.innertube.get_account_profile().await {
            Ok(Some(profile)) => (profile.display_name, profile.email, profile.avatar_url),
            Ok(None) => (None, None, None),
            Err(err) => {
                tracing::warn!(%err, "account/account_menu lookup failed after setting YouTube cookies");
                (None, None, None)
            }
        };

        let account_id = derive_youtube_account_id(
            email.as_deref(),
            display_name.as_deref(),
            &effective_auth_user,
            &sapisid,
        );

        let record = StoredAuthSession {
            account_id: account_id.clone(),
            provider: YOUTUBE_AUTH_PROVIDER.to_string(),
            cookie_header: trimmed_cookie,
            sapisid,
            auth_user: effective_auth_user.clone(),
            display_name: display_name.clone(),
            email: email.clone(),
            avatar_url: avatar_url.clone(),
            is_active: true,
            updated_at: chrono::Utc::now().timestamp(),
        };
        self.db.upsert_auth_session(&record)?;

        let status = YouTubeAuthStatus {
            signed_in: true,
            account_id: Some(account_id),
            display_name,
            email,
            avatar_url,
            auth_user: effective_auth_user,
        };
        let _ = self
            .events
            .send(EngineEvent::YouTubeAuthChanged(status.clone()));
        Ok(status)
    }

    /// Lists all saved YouTube Music accounts ordered with the active account first.
    pub fn list_youtube_accounts(&self) -> CoreResult<Vec<YouTubeAccountSummary>> {
        let sessions = self.db.list_auth_sessions(YOUTUBE_AUTH_PROVIDER)?;
        Ok(sessions
            .into_iter()
            .map(|s| YouTubeAccountSummary {
                account_id: s.account_id,
                display_name: s.display_name,
                email: s.email,
                avatar_url: s.avatar_url,
                auth_user: s.auth_user,
                is_active: s.is_active,
                updated_at: s.updated_at,
            })
            .collect())
    }

    /// Switches the active YouTube Music account to `account_id`, reloads profile metadata
    /// via `account/account_menu`, and emits `EngineEvent::YouTubeAuthChanged`.
    pub async fn switch_youtube_account(&self, account_id: &str) -> CoreResult<YouTubeAuthStatus> {
        let trimmed = account_id.trim();
        if trimmed.is_empty() {
            return Err(CoreError::InvalidInput(
                "account_id cannot be empty".to_string(),
            ));
        }

        let Some(session) = self
            .db
            .set_active_auth_session(YOUTUBE_AUTH_PROVIDER, trimmed)?
        else {
            return Err(CoreError::InvalidInput(format!(
                "YouTube Music account not found: {trimmed}"
            )));
        };

        self.innertube.set_auth(Some(InnerTubeAuth {
            cookie: session.cookie_header.clone(),
            data_sync_id: None,
            page_id: None,
            auth_user: Some(session.auth_user.clone()),
        }));

        let (display_name, email, avatar_url) = match self.innertube.get_account_profile().await {
            Ok(Some(profile)) => {
                let _ = self.db.update_auth_profile(
                    &session.account_id,
                    profile.display_name.as_deref(),
                    profile.email.as_deref(),
                    profile.avatar_url.as_deref(),
                );
                (
                    profile.display_name.or(session.display_name),
                    profile.email.or(session.email),
                    profile.avatar_url.or(session.avatar_url),
                )
            }
            Ok(None) | Err(_) => (session.display_name, session.email, session.avatar_url),
        };

        let status = YouTubeAuthStatus {
            signed_in: true,
            account_id: Some(session.account_id),
            display_name,
            email,
            avatar_url,
            auth_user: session.auth_user,
        };
        let _ = self
            .events
            .send(EngineEvent::YouTubeAuthChanged(status.clone()));
        Ok(status)
    }

    /// Removes a single saved YouTube Music account. If the removed account was active,
    /// automatically switches to the next remaining account (or signs out if none remain).
    pub async fn remove_youtube_account(&self, account_id: &str) -> CoreResult<YouTubeAuthStatus> {
        let trimmed = account_id.trim();
        if trimmed.is_empty() {
            return Err(CoreError::InvalidInput(
                "account_id cannot be empty".to_string(),
            ));
        }

        let was_active = self
            .db
            .get_auth_session_by_id(trimmed)?
            .is_some_and(|s| s.is_active);
        let _ = self.db.delete_auth_session_by_id(trimmed)?;

        if was_active {
            let remaining = self.db.list_auth_sessions(YOUTUBE_AUTH_PROVIDER)?;
            if let Some(next_session) = remaining.into_iter().next() {
                return self.switch_youtube_account(&next_session.account_id).await;
            }
            self.innertube.set_auth(None);
            let status = YouTubeAuthStatus::default();
            let _ = self
                .events
                .send(EngineEvent::YouTubeAuthChanged(status.clone()));
            return Ok(status);
        }

        let status = self.get_youtube_auth_status().await?;
        let _ = self
            .events
            .send(EngineEvent::YouTubeAuthChanged(status.clone()));
        Ok(status)
    }

    /// Clears all stored YouTube Music sessions from memory and SQLite.
    pub fn clear_youtube_auth(&self) -> CoreResult<YouTubeAuthStatus> {
        self.innertube.set_auth(None);
        let _ = self.db.delete_auth_session(YOUTUBE_AUTH_PROVIDER)?;
        let status = YouTubeAuthStatus::default();
        let _ = self
            .events
            .send(EngineEvent::YouTubeAuthChanged(status.clone()));
        Ok(status)
    }

    /// Verifies the active YouTube Music session via `account/account_menu` and returns
    /// the current `YouTubeAuthStatus` (`display_name`, `email`, `avatar_url`).
    pub async fn get_youtube_auth_status(&self) -> CoreResult<YouTubeAuthStatus> {
        let Some(session) = self.db.get_active_auth_session(YOUTUBE_AUTH_PROVIDER)? else {
            self.innertube.set_auth(None);
            return Ok(YouTubeAuthStatus::default());
        };

        if session.cookie_header.trim().is_empty() {
            self.innertube.set_auth(None);
            return Ok(YouTubeAuthStatus::default());
        }

        if !self.innertube.has_auth() {
            self.innertube.set_auth(Some(InnerTubeAuth {
                cookie: session.cookie_header.clone(),
                data_sync_id: None,
                page_id: None,
                auth_user: Some(session.auth_user.clone()),
            }));
        }

        match self.innertube.get_account_profile().await {
            Ok(Some(profile)) => {
                let _ = self.db.update_auth_profile(
                    &session.account_id,
                    profile.display_name.as_deref(),
                    profile.email.as_deref(),
                    profile.avatar_url.as_deref(),
                );
                Ok(YouTubeAuthStatus {
                    signed_in: true,
                    account_id: Some(session.account_id),
                    display_name: profile.display_name.or(session.display_name),
                    email: profile.email.or(session.email),
                    avatar_url: profile.avatar_url.or(session.avatar_url),
                    auth_user: session.auth_user,
                })
            }
            Ok(None) => {
                // Server returned an unauthenticated menu; session has expired.
                let _ = self.db.delete_auth_session_by_id(&session.account_id);
                let remaining = self.db.list_auth_sessions(YOUTUBE_AUTH_PROVIDER)?;
                if let Some(next_session) = remaining.into_iter().next() {
                    let _ = self
                        .db
                        .set_active_auth_session(YOUTUBE_AUTH_PROVIDER, &next_session.account_id);
                    self.innertube.set_auth(Some(InnerTubeAuth {
                        cookie: next_session.cookie_header,
                        data_sync_id: None,
                        page_id: None,
                        auth_user: Some(next_session.auth_user.clone()),
                    }));
                    return Ok(YouTubeAuthStatus {
                        signed_in: true,
                        account_id: Some(next_session.account_id),
                        display_name: next_session.display_name,
                        email: next_session.email,
                        avatar_url: next_session.avatar_url,
                        auth_user: next_session.auth_user,
                    });
                }
                self.innertube.set_auth(None);
                Ok(YouTubeAuthStatus::default())
            }
            Err(err) => {
                // Offline or transient network error: keep cached signed-in profile.
                tracing::warn!(%err, "Unable to verify YouTube Music session online; returning cached profile");
                Ok(YouTubeAuthStatus {
                    signed_in: true,
                    account_id: Some(session.account_id),
                    display_name: session.display_name,
                    email: session.email,
                    avatar_url: session.avatar_url,
                    auth_user: session.auth_user,
                })
            }
        }
    }

    /// Fetches the signed-in user's liked/library songs (`FEmusic_liked_videos`).
    pub async fn get_liked_songs(&self) -> CoreResult<Vec<Track>> {
        if !self.innertube.has_auth() {
            return Ok(Vec::new());
        }
        self.innertube.browse_liked_songs().await
    }

    /// Fetches the signed-in user's playlists (`FEmusic_liked_playlists`).
    pub async fn get_user_playlists(&self) -> CoreResult<Vec<CatalogItem>> {
        if !self.innertube.has_auth() {
            return Ok(Vec::new());
        }
        self.innertube.browse_user_playlists().await
    }

    /// Fetches the signed-in user's library albums (`FEmusic_liked_albums`).
    pub async fn get_library_albums(&self) -> CoreResult<Vec<CatalogItem>> {
        if !self.innertube.has_auth() {
            return Ok(Vec::new());
        }
        self.innertube.browse_library_albums().await
    }

    /// Fetches the signed-in user's library artists (`FEmusic_library_corpus_track_artists`).
    pub async fn get_library_artists(&self) -> CoreResult<Vec<CatalogItem>> {
        if !self.innertube.has_auth() {
            return Ok(Vec::new());
        }
        self.innertube.browse_library_artists().await
    }

    /// Fetches tracks for a local SQLite playlist (including synced Spotify playlists)
    /// or a YouTube Music playlist (`browseId`).
    pub async fn get_playlist_tracks(&self, browse_id: &str) -> CoreResult<Vec<Track>> {
        let trimmed = browse_id.trim();
        if let Some(local_pl) = self.db.get_local_playlist_by_id_or_remote(trimmed)? {
            return self.db.get_local_playlist_tracks(&local_pl.id);
        }
        self.innertube.browse_playlist_tracks(trimmed).await
    }

    /// Lists all locally stored playlists in SQLite (including synced Spotify playlists).
    pub fn list_local_playlists(&self) -> CoreResult<Vec<LocalPlaylist>> {
        self.db.list_local_playlists()
    }

    /// Creates a new local SQLite playlist with optional initial tracks.
    pub fn create_local_playlist(
        &self,
        title: &str,
        description: Option<&str>,
        initial_tracks: &[Track],
    ) -> CoreResult<LocalPlaylist> {
        self.db
            .create_local_playlist(title, description.unwrap_or(""), initial_tracks)
    }

    /// Appends a track to a local SQLite playlist (preventing duplicate `video_id` entries).
    pub fn add_track_to_local_playlist(
        &self,
        playlist_id: &str,
        track: &Track,
    ) -> CoreResult<LocalPlaylist> {
        self.db.add_track_to_local_playlist(playlist_id, track)
    }

    /// Adds a track (`video_id`) to a signed-in user's YouTube Music cloud playlist.
    pub async fn add_track_to_youtube_playlist(
        &self,
        playlist_id: &str,
        video_id: &str,
    ) -> CoreResult<()> {
        self.innertube
            .add_track_to_playlist(playlist_id, video_id)
            .await
    }

    /// Creates a new YouTube Music cloud playlist on the signed-in user's account
    /// and returns the created `playlistId`.
    pub async fn create_youtube_playlist(
        &self,
        title: &str,
        description: Option<&str>,
        privacy_status: Option<&str>,
        video_ids: &[String],
    ) -> CoreResult<String> {
        self.innertube
            .create_playlist(
                title,
                description.unwrap_or(""),
                privacy_status.unwrap_or("PRIVATE"),
                video_ids,
            )
            .await
    }

    /// Deletes a local SQLite playlist by ID.
    pub fn delete_local_playlist(&self, playlist_id: &str) -> CoreResult<bool> {
        self.db.delete_local_playlist(playlist_id)
    }

    // ── Spotify Account & Playlist Sync ───────────────────────────────────

    /// Saves a Spotify `sp_dc` session cookie, exchanges it to verify validity, fetches profile
    /// metadata, persists it in SQLite `auth_sessions` (`provider = "spotify"`), and emits
    /// `EngineEvent::SpotifyAuthChanged`.
    pub async fn set_spotify_auth(&self, sp_dc_or_cookie: String) -> CoreResult<SpotifyAuthStatus> {
        let sp_dc = extract_sp_dc(&sp_dc_or_cookie).ok_or_else(|| {
            CoreError::InvalidInput("Spotify sp_dc session cookie is missing or empty".to_string())
        })?;

        self.spotify.set_sp_dc(Some(sp_dc.clone()));

        // Exchange token first to ensure the cookie represents a valid authenticated session.
        if let Err(err) = self.spotify.verify_tokens().await {
            tracing::warn!(%err, "Spotify token exchange failed during set_spotify_auth; keeping cookie for retry");
        }

        let (user_id, display_name, email, avatar_url) =
            match self.spotify.fetch_user_profile().await {
                Ok(profile) => (
                    profile.id,
                    profile.display_name,
                    profile.email,
                    profile.avatar_url,
                ),
                Err(err) => {
                    tracing::warn!(%err, "Spotify /v1/me profile lookup failed after setting sp_dc");
                    (None, None, None, None)
                }
            };

        let account_id = derive_spotify_account_id(
            user_id.as_deref(),
            email.as_deref(),
            display_name.as_deref(),
            &sp_dc,
        );

        let record = StoredAuthSession {
            account_id: account_id.clone(),
            provider: SPOTIFY_AUTH_PROVIDER.to_string(),
            cookie_header: format!("sp_dc={sp_dc}"),
            sapisid: sp_dc,
            auth_user: user_id.unwrap_or_else(|| "0".to_string()),
            display_name: display_name.clone(),
            email: email.clone(),
            avatar_url: avatar_url.clone(),
            is_active: true,
            updated_at: Utc::now().timestamp(),
        };
        // Keep a single clean active Spotify session per app.
        let _ = self.db.delete_auth_session(SPOTIFY_AUTH_PROVIDER);
        self.db.upsert_auth_session(&record)?;

        let status = SpotifyAuthStatus {
            signed_in: true,
            account_id: Some(account_id),
            display_name,
            email,
            avatar_url,
        };
        let _ = self
            .events
            .send(EngineEvent::SpotifyAuthChanged(status.clone()));
        Ok(status)
    }

    /// Returns the current Spotify authentication status, refreshing profile metadata online
    /// when possible and gracefully falling back to the cached SQLite profile if offline.
    pub async fn get_spotify_auth_status(&self) -> CoreResult<SpotifyAuthStatus> {
        let Some(session) = self.db.get_active_auth_session(SPOTIFY_AUTH_PROVIDER)? else {
            self.spotify.set_sp_dc(None);
            return Ok(SpotifyAuthStatus::default());
        };

        let Some(sp_dc) = extract_sp_dc(&session.cookie_header)
            .or_else(|| extract_sp_dc(&session.sapisid))
        else {
            self.spotify.set_sp_dc(None);
            return Ok(SpotifyAuthStatus::default());
        };

        if !self.spotify.has_auth() {
            self.spotify.set_sp_dc(Some(sp_dc));
        }

        // Refresh profile online when missing or stale; keep cached profile on transient errors.
        match self.spotify.fetch_user_profile().await {
            Ok(profile) => {
                let _ = self.db.update_auth_profile(
                    &session.account_id,
                    profile.display_name.as_deref(),
                    profile.email.as_deref(),
                    profile.avatar_url.as_deref(),
                );
                Ok(SpotifyAuthStatus {
                    signed_in: true,
                    account_id: Some(session.account_id),
                    display_name: profile.display_name.or(session.display_name),
                    email: profile.email.or(session.email),
                    avatar_url: profile.avatar_url.or(session.avatar_url),
                })
            }
            Err(CoreError::Spotify(msg))
                if msg.to_ascii_lowercase().contains("anonymous")
                    || msg.contains("401") =>
            {
                let _ = self.db.delete_auth_session(SPOTIFY_AUTH_PROVIDER);
                self.spotify.set_sp_dc(None);
                Ok(SpotifyAuthStatus::default())
            }
            Err(err) => {
                tracing::debug!(%err, "Unable to refresh Spotify profile online; returning cached session");
                Ok(SpotifyAuthStatus {
                    signed_in: true,
                    account_id: Some(session.account_id),
                    display_name: session.display_name,
                    email: session.email,
                    avatar_url: session.avatar_url,
                })
            }
        }
    }

    /// Signs out of Spotify, clearing the `sp_dc` cookie, cached tokens, and SQLite session,
    /// then emits `EngineEvent::SpotifyAuthChanged`.
    pub fn clear_spotify_auth(&self) -> CoreResult<SpotifyAuthStatus> {
        self.spotify.set_sp_dc(None);
        let _ = self.db.delete_auth_session(SPOTIFY_AUTH_PROVIDER)?;
        let status = SpotifyAuthStatus::default();
        let _ = self
            .events
            .send(EngineEvent::SpotifyAuthChanged(status.clone()));
        Ok(status)
    }

    /// Lists all Spotify playlists (including Liked Songs) for the signed-in account,
    /// annotated with local sync state from SQLite `playlists`.
    pub async fn list_spotify_playlists(&self) -> CoreResult<Vec<SpotifyPlaylist>> {
        if !self.spotify.has_auth() {
            if let Some(session) = self.db.get_active_auth_session(SPOTIFY_AUTH_PROVIDER)? {
                if let Some(sp_dc) = extract_sp_dc(&session.cookie_header)
                    .or_else(|| extract_sp_dc(&session.sapisid))
                {
                    self.spotify.set_sp_dc(Some(sp_dc));
                }
            }
        }
        if !self.spotify.has_auth() {
            return Err(CoreError::Spotify(
                "Sign in to Spotify to view your playlists".to_string(),
            ));
        }

        let mut playlists = self.spotify.fetch_playlists().await?;
        let local_playlists = self.db.list_local_playlists().unwrap_or_default();
        let synced_map: std::collections::HashMap<String, LocalPlaylist> = local_playlists
            .into_iter()
            .filter_map(|lp| lp.remote_browse_id.clone().map(|rid| (rid, lp)))
            .collect();

        for pl in &mut playlists {
            if let Some(local) = synced_map.get(&pl.remote_browse_id) {
                pl.synced_local_playlist_id = Some(local.id.clone());
                pl.synced_track_count = Some(local.track_count);
                pl.last_synced_at = Some(local.updated_at);
            }
        }
        Ok(playlists)
    }

    /// Syncs a Spotify playlist (or Liked Songs when `spotify_playlist_id` is `"liked"` /
    /// `"spotify:liked"`) by fetching all tracks, matching them against YouTube Music via
    /// `InnerTubeClient` (`SearchFilter::Songs`) + `TrackMatcher` with bounded concurrency (max 5),
    /// and upserting the result into local SQLite `playlists` / `playlist_tracks` without duplication.
    pub async fn sync_spotify_playlist(
        &self,
        spotify_playlist_id: &str,
        title: Option<&str>,
        description: Option<&str>,
        thumbnail_url: Option<&str>,
    ) -> CoreResult<SpotifySyncSummary> {
        if !self.spotify.has_auth() {
            if let Some(session) = self.db.get_active_auth_session(SPOTIFY_AUTH_PROVIDER)? {
                if let Some(sp_dc) = extract_sp_dc(&session.cookie_header)
                    .or_else(|| extract_sp_dc(&session.sapisid))
                {
                    self.spotify.set_sp_dc(Some(sp_dc));
                }
            }
        }
        if !self.spotify.has_auth() {
            return Err(CoreError::Spotify(
                "Sign in to Spotify before syncing playlists".to_string(),
            ));
        }

        let norm_id = normalize_spotify_playlist_id(spotify_playlist_id);
        if norm_id.is_empty() {
            return Err(CoreError::InvalidInput(
                "spotify_playlist_id cannot be empty".to_string(),
            ));
        }

        let provided_title = title.map(str::trim).filter(|s| !s.is_empty());
        let provided_desc = description.map(str::trim);
        let provided_thumb = thumbnail_url.map(str::trim).filter(|s| !s.is_empty());

        let (effective_title, effective_desc, effective_thumb) =
            if let Some(t) = provided_title {
                (
                    t.to_string(),
                    provided_desc.unwrap_or_default().to_string(),
                    provided_thumb.map(ToString::to_string),
                )
            } else {
                let meta = self.spotify.fetch_playlist_metadata(&norm_id).await?;
                (
                    meta.name,
                    provided_desc
                        .filter(|s| !s.is_empty())
                        .map(ToString::to_string)
                        .unwrap_or(meta.description),
                    provided_thumb
                        .map(ToString::to_string)
                        .or(meta.image_url),
                )
            };

        let sp_tracks = self.spotify.fetch_playlist_tracks(&norm_id).await?;
        let total = sp_tracks.len();

        let _ = self
            .events
            .send(EngineEvent::SpotifySyncProgress(SpotifySyncProgress {
                spotify_playlist_id: norm_id.clone(),
                title: effective_title.clone(),
                completed: 0,
                total,
                matched: 0,
            }));

        let events_tx = self.events.clone();
        let progress_id = norm_id.clone();
        let progress_title = effective_title.clone();
        let matched_tracks = match_spotify_tracks(&self.innertube, &sp_tracks, move |completed, total, matched| {
            let _ = events_tx.send(EngineEvent::SpotifySyncProgress(SpotifySyncProgress {
                spotify_playlist_id: progress_id.clone(),
                title: progress_title.clone(),
                completed,
                total,
                matched,
            }));
        })
        .await;

        save_synced_spotify_playlist(
            &self.db,
            &norm_id,
            &effective_title,
            &effective_desc,
            effective_thumb.as_deref(),
            total,
            &matched_tracks,
        )
    }

    /// Adds or removes a track from the signed-in user's YouTube Music Liked Music.
    pub async fn set_track_liked(&self, video_id: &str, liked: bool) -> CoreResult<()> {
        self.innertube.rate_track(video_id, liked).await
    }

    /// Computes local Replay statistics for `year` (defaults to current local system year).
    pub fn get_replay_stats(&self, year: Option<i32>) -> CoreResult<ReplayStats> {
        if let Ok(mut tracker) = self.history_tracker.lock() {
            tracker.checkpoint_if_threshold_reached(&self.db, true);
        }
        self.db.get_replay_stats(year)
    }

    /// Exports local playback history, playlists, add-ons, and settings as a JSON backup string.
    pub fn export_backup_json(&self) -> CoreResult<String> {
        self.export_backup_json_with_options(true)
    }

    /// Exports local playback history, playlists, settings, and optionally add-ons as a JSON backup string.
    pub fn export_backup_json_with_options(&self, include_addons: bool) -> CoreResult<String> {
        if let Ok(mut tracker) = self.history_tracker.lock() {
            tracker.checkpoint_if_threshold_reached(&self.db, true);
        }
        self.db.export_backup_json_with_options(include_addons)
    }

    /// Atomically restores local playback history, playlists, add-ons, and settings from JSON.
    pub fn import_backup_json(&self, json_str: &str) -> CoreResult<BackupImportSummary> {
        let summary = self.db.import_backup_json(json_str)?;
        if let Ok(settings) = self.db.get_discord_rpc_settings() {
            self.discord.update_settings(settings);
        }
        if let Ok(dsp_settings) = self.db.get_dsp_settings() {
            let _ = self
                .audio
                .set_output_device(dsp_settings.output_device_name.clone());
            self.audio.update_dsp_settings(dsp_settings);
        }
        if let Ok(autoplay_enabled) = self.db.get_autoplay_enabled() {
            let snapshot = {
                let mut q = self.queue.write().expect("queue lock poisoned");
                q.set_autoplay_enabled(autoplay_enabled);
                q.clone()
            };
            let _ = self.events.send(EngineEvent::QueueChanged(snapshot));
        }
        Ok(summary)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_track(id: &str, title: &str) -> Track {
        Track {
            video_id: id.to_string(),
            title: title.to_string(),
            artist: "Artist".to_string(),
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
        }
    }

    #[test]
    fn test_three_tier_queue_timeline_invariants() {
        let mut q = QueueTimeline::new();
        q.start_context(
            vec![
                sample_track("c1", "Ctx 1"),
                sample_track("c2", "Ctx 2"),
                sample_track("c3", "Ctx 3"),
            ],
            1,
            Some("Album"),
        );
        assert_eq!(q.current_index, Some(1));
        assert_eq!(q.current_track().unwrap().video_id, "c2");
        assert!(q.current_track().unwrap().queue_entry_id.is_some());

        // Play Next goes to head of UserQueue (index 2); Add to Queue goes to tail of UserQueue (index 3).
        q.play_next(sample_track("u1", "User 1"));
        q.add_to_queue(sample_track("u2", "User 2"));
        let ids: Vec<&str> = q.tracks.iter().map(|t| t.video_id.as_str()).collect();
        assert_eq!(ids, vec!["c1", "c2", "u1", "u2", "c3"]);

        // Jumping across UserQueue into Context pins unplayed UserQueue right after target (c3).
        let jumped = q.jump_to(4).unwrap();
        assert_eq!(jumped.video_id, "c3");
        let ids_after: Vec<&str> = q.tracks.iter().map(|t| t.video_id.as_str()).collect();
        assert_eq!(ids_after, vec!["c1", "c2", "c3", "u1", "u2"]);
    }

    #[test]
    fn test_player_engine_event_broadcast() {
        let engine = PlayerEngine::new_in_memory().unwrap();
        let mut rx = engine.subscribe();
        let st = engine.set_volume(0.65);
        assert!((st.volume - 0.65).abs() < 1e-6);
        let ev = rx.try_recv().unwrap();
        assert!(matches!(
            ev,
            EngineEvent::VolumeChanged { volume, muted: false } if (volume - 0.65).abs() < 1e-6
        ));
    }

    #[test]
    fn test_player_engine_addon_resolution_mode() {
        let engine = PlayerEngine::new_in_memory().unwrap();
        assert_eq!(
            engine.addon_resolution_mode().unwrap(),
            AddonResolutionMode::BeforePlay
        );
        assert_eq!(
            engine
                .set_addon_resolution_mode(AddonResolutionMode::ManualOnDemand)
                .unwrap(),
            AddonResolutionMode::ManualOnDemand
        );
        assert_eq!(
            engine.addon_resolution_mode().unwrap(),
            AddonResolutionMode::ManualOnDemand
        );
    }

    #[test]
    fn test_playback_history_tracker_15s_threshold_and_engine_replay() {
        let engine = PlayerEngine::new_in_memory().unwrap();
        let track_short = sample_track("short1", "Skipped Track");
        let track_long = sample_track("long1", "Listened Track");

        // Under 15s -> must NOT be recorded
        {
            let mut tracker = engine.history_tracker.lock().unwrap();
            tracker.active = Some(ActiveListenSession {
                track: track_short,
                source_name: Some("YouTube Music".to_string()),
                accumulated_ms: 14_999,
                playing_since: None,
                started_at_unix: Utc::now().timestamp(),
                persisted_row_id: None,
                activity_reported: false,
            });
            tracker.finalize_current(&engine.db);
        }
        assert_eq!(engine.get_replay_stats(None).unwrap().total_plays, 0);

        // >= 15s -> must be recorded and updated when finalized
        {
            let mut tracker = engine.history_tracker.lock().unwrap();
            tracker.active = Some(ActiveListenSession {
                track: track_long,
                source_name: Some("Lossless".to_string()),
                accumulated_ms: 15_000,
                playing_since: None,
                started_at_unix: Utc::now().timestamp(),
                persisted_row_id: None,
                activity_reported: false,
            });
            tracker.checkpoint_if_threshold_reached(&engine.db, false);
            assert!(tracker.active.as_ref().unwrap().persisted_row_id.is_some());
            // Simulate listening up to 2 minutes total, then finalize
            tracker.active.as_mut().unwrap().accumulated_ms = 120_000;
            tracker.finalize_current(&engine.db);
        }

        let stats = engine.get_replay_stats(None).unwrap();
        assert_eq!(stats.total_plays, 1);
        assert_eq!(stats.total_minutes_listened, 2);
        assert_eq!(stats.top_songs[0].video_id, "long1");

        // Export & re-import via PlayerEngine
        let backup = engine.export_backup_json().unwrap();
        let engine2 = PlayerEngine::new_in_memory().unwrap();
        let summary = engine2.import_backup_json(&backup).unwrap();
        assert_eq!(summary.playback_history_count, 1);
        assert_eq!(engine2.get_replay_stats(None).unwrap().total_plays, 1);
    }

    #[test]
    fn test_dsp_settings_and_output_device_persistence() {
        use crate::models::EqPreset;

        let engine = PlayerEngine::new_in_memory().unwrap();
        let defaults = engine.get_dsp_settings().unwrap();
        assert!(!defaults.loudness_normalization_enabled);
        assert!(!defaults.skip_silence_enabled);
        assert!(!defaults.eq_enabled);
        assert_eq!(defaults.balance, 0.0);
        assert_eq!(defaults.output_device_name, None);

        let updated = engine
            .update_dsp_settings(DspSettings {
                crossfade_seconds: 5.5,
                loudness_normalization_enabled: true,
                skip_silence_enabled: true,
                balance: -0.35,
                eq_enabled: true,
                eq_preset: EqPreset::BassBoost,
                eq_bands_db: EqPreset::BassBoost.gains_db().unwrap(),
                output_device_name: None,
            })
            .unwrap();
        assert!(updated.loudness_normalization_enabled);
        assert!(updated.skip_silence_enabled);
        assert!((updated.balance + 0.35).abs() < 1e-6);
        assert_eq!(updated.eq_preset, EqPreset::BassBoost);

        let saved_dev = engine
            .set_audio_output_device(Some("Headphones (WASAPI)".to_string()))
            .unwrap();
        assert_eq!(saved_dev.as_deref(), Some("Headphones (WASAPI)"));

        let reloaded = engine.get_dsp_settings().unwrap();
        assert_eq!(
            reloaded.output_device_name.as_deref(),
            Some("Headphones (WASAPI)")
        );
        assert!((reloaded.crossfade_seconds - 5.5).abs() < 1e-6);

        let reset_dev = engine.set_audio_output_device(None).unwrap();
        assert_eq!(reset_dev, None);
        assert_eq!(engine.get_dsp_settings().unwrap().output_device_name, None);
    }

    #[tokio::test]
    async fn test_autoplay_persistence_and_queue_transitions() {
        let engine = PlayerEngine::new_in_memory().unwrap();
        assert!(engine.get_autoplay_enabled());
        assert!(engine.db.get_autoplay_enabled().unwrap());

        // Seed queue with 1 Context track + 2 Autoplay tracks.
        {
            let mut q = engine.queue.write().unwrap();
            q.start_one_off(sample_track("seed1", "Seed Song"), Some("Search"));
            q.append_autoplay(vec![
                sample_track("radio1", "Radio One"),
                sample_track("radio2", "Radio Two"),
            ]);
        }
        let snap = engine.queue_snapshot();
        assert_eq!(snap.playing_from.as_deref(), Some("Search"));
        assert_eq!(snap.upcoming_autoplay_count(), 2);
        assert_eq!(snap.peek_next().map(|t| t.video_id.as_str()), Some("radio1"));

        // Turning AutoPlay off persists to SQLite, clears upcoming autoplay, and emits QueueChanged.
        let mut rx = engine.subscribe();
        let disabled_snap = engine.set_autoplay_enabled(false).await.unwrap();
        assert!(!disabled_snap.autoplay_enabled);
        assert!(!engine.get_autoplay_enabled());
        assert!(!engine.db.get_autoplay_enabled().unwrap());
        assert_eq!(disabled_snap.upcoming_autoplay_count(), 0);
        assert!(disabled_snap.peek_next().is_none());
        let ev = rx.try_recv().unwrap();
        assert!(matches!(ev, EngineEvent::QueueChanged(q) if !q.autoplay_enabled));

        // Even if an Autoplay track were present while disabled, peek_next / advance_next stop cleanly.
        let mut q = QueueTimeline::new();
        q.start_one_off(sample_track("seed1", "Seed Song"), None);
        q.append_autoplay(vec![sample_track("radio1", "Radio One")]);
        assert_eq!(q.playing_from.as_deref(), Some("Seed Song"));
        q.autoplay_enabled = false;
        assert!(q.peek_next().is_none());
        assert!(q.advance_next().is_none());

        // Re-enabling allows seamless advance into Autoplay tier.
        q.autoplay_enabled = true;
        assert_eq!(q.peek_next().map(|t| t.video_id.as_str()), Some("radio1"));
        assert_eq!(q.advance_next().map(|t| t.video_id.as_str()), Some("radio1"));
    }

    #[test]
    fn test_filter_autoplay_candidates_deduplicates() {
        let existing: HashSet<String> = ["uq1".to_string(), "ctx1".to_string()].into_iter().collect();
        let played: HashSet<String> = ["old1".to_string()].into_iter().collect();

        let candidates = vec![
            sample_track("cur1", "Current"),
            sample_track("uq1", "In UserQueue"),
            sample_track("ctx1", "In Context"),
            sample_track("old1", "Recently Played"),
            sample_track("new1", "Fresh 1"),
            sample_track("new1", "Fresh 1 Duplicate"),
            sample_track("local:track:abc", "Local Track"),
            sample_track("new2", "Fresh 2"),
        ];

        let filtered = filter_autoplay_candidates(candidates, "cur1", &existing, &played);
        let ids: Vec<&str> = filtered.iter().map(|t| t.video_id.as_str()).collect();
        assert_eq!(ids, vec!["new1", "new2"]);
        assert!(filtered.iter().all(|t| t.queue_tier == QueueTier::Autoplay));
    }

    #[test]
    fn test_toggle_shuffle_context_preserves_active_and_restores_original_order() {
        let mut q = QueueTimeline::new();
        q.start_context(
            vec![
                sample_track("c0", "Track 0"),
                sample_track("c1", "Track 1"),
                sample_track("c2", "Track 2"),
                sample_track("c3", "Track 3"),
                sample_track("c4", "Track 4"),
                sample_track("c5", "Track 5"),
            ],
            1,
            Some("Album"),
        );
        q.play_next(sample_track("u1", "Manual Next"));

        // Before shuffle: [c0, c1 (active), u1, c2, c3, c4, c5]
        assert!(!q.shuffle_enabled);
        assert_eq!(q.current_index, Some(1));
        assert_eq!(q.current_track().unwrap().video_id, "c1");

        // Enable shuffle
        assert!(q.toggle_shuffle());
        assert!(q.shuffle_enabled);
        assert_eq!(q.current_index, Some(1));
        assert_eq!(q.tracks[0].video_id, "c0");
        assert_eq!(q.tracks[1].video_id, "c1");
        assert_eq!(q.tracks[2].video_id, "u1");

        let shuffled_ctx: Vec<&str> = q.tracks[3..].iter().map(|t| t.video_id.as_str()).collect();
        let mut sorted_shuffled = shuffled_ctx.clone();
        sorted_shuffled.sort();
        assert_eq!(sorted_shuffled, vec!["c2", "c3", "c4", "c5"]);
        assert_ne!(shuffled_ctx, vec!["c2", "c3", "c4", "c5"]);

        // Disable shuffle -> original upcoming order is restored
        assert!(!q.toggle_shuffle());
        assert!(!q.shuffle_enabled);
        assert_eq!(q.current_index, Some(1));
        assert_eq!(q.current_track().unwrap().video_id, "c1");
        let restored_ids: Vec<&str> = q.tracks.iter().map(|t| t.video_id.as_str()).collect();
        assert_eq!(restored_ids, vec!["c0", "c1", "u1", "c2", "c3", "c4", "c5"]);
    }

    #[test]
    fn test_toggle_shuffle_autoplay_when_single_context_track_and_restores_remaining() {
        let mut q = QueueTimeline::new();
        q.start_one_off(sample_track("seed", "Seed Track"), Some("Search"));
        q.append_autoplay(vec![
            sample_track("a1", "Auto 1"),
            sample_track("a2", "Auto 2"),
            sample_track("a3", "Auto 3"),
            sample_track("a4", "Auto 4"),
        ]);

        // Enable shuffle -> Context has only 1 active track, so Autoplay tier gets shuffled
        assert!(q.toggle_shuffle());
        assert!(q.shuffle_enabled);
        assert_eq!(q.current_index, Some(0));
        assert_eq!(q.current_track().unwrap().video_id, "seed");

        let shuffled_auto: Vec<&str> = q.tracks[1..].iter().map(|t| t.video_id.as_str()).collect();
        let mut sorted_auto = shuffled_auto.clone();
        sorted_auto.sort();
        assert_eq!(sorted_auto, vec!["a1", "a2", "a3", "a4"]);
        assert_ne!(shuffled_auto, vec!["a1", "a2", "a3", "a4"]);

        // Advance to next track while shuffled, then turn shuffle off
        let active_after_next = q.advance_next().unwrap().video_id.clone();
        assert_eq!(q.current_index, Some(1));

        assert!(!q.toggle_shuffle());
        assert_eq!(q.current_index, Some(1));
        assert_eq!(q.current_track().unwrap().video_id, active_after_next);

        // Remaining unplayed autoplay tracks must be in their original relative order and not repeat active
        let remaining: Vec<&str> = q.tracks[2..].iter().map(|t| t.video_id.as_str()).collect();
        let expected_remaining: Vec<&str> = ["a1", "a2", "a3", "a4"]
            .into_iter()
            .filter(|&id| id != active_after_next.as_str())
            .collect();
        assert_eq!(remaining, expected_remaining);
    }

    #[test]
    fn test_engine_toggle_shuffle_emits_queue_changed_and_clears_stale_standby() {
        let engine = PlayerEngine::new_in_memory().unwrap();
        engine.start_context_queue(
            vec![
                sample_track("t0", "Track 0"),
                sample_track("t1", "Track 1"),
                sample_track("t2", "Track 2"),
                sample_track("t3", "Track 3"),
            ],
            0,
            Some("Playlist"),
        );

        // Simulate stale pre-buffered entry matching the pre-shuffle next track ("t1")
        let pre_shuffle_next_key = track_entry_key(engine.queue_snapshot().peek_next().unwrap());
        {
            let mut prebuf = engine.prebuffered_entry_key.lock().unwrap();
            *prebuf = Some(pre_shuffle_next_key);
        }

        let mut rx = engine.subscribe();
        let shuffled_snap = engine.toggle_shuffle();
        assert!(shuffled_snap.shuffle_enabled);
        assert_eq!(shuffled_snap.current_track().unwrap().video_id, "t0");

        let ev = rx.try_recv().unwrap();
        assert!(matches!(ev, EngineEvent::QueueChanged(q) if q.shuffle_enabled));

        // If the shuffled next track changed, stale prebuffered key must have been cleared
        let post_shuffle_next_key = track_entry_key(shuffled_snap.peek_next().unwrap());
        let cached_key = engine.prebuffered_entry_key.lock().unwrap().clone();
        if post_shuffle_next_key != track_entry_key(&shuffled_snap.tracks[0]) {
            assert!(
                cached_key.is_none() || cached_key.as_deref() == Some(post_shuffle_next_key.as_str())
            );
        }

        // Toggle back off -> emits QueueChanged and restores original order
        let restored_snap = engine.toggle_shuffle();
        assert!(!restored_snap.shuffle_enabled);
        let ids: Vec<&str> = restored_snap.tracks.iter().map(|t| t.video_id.as_str()).collect();
        assert_eq!(ids, vec!["t0", "t1", "t2", "t3"]);
        let ev2 = rx.try_recv().unwrap();
        assert!(matches!(ev2, EngineEvent::QueueChanged(q) if !q.shuffle_enabled));
    }

    #[test]
    fn test_last_playback_session_persists_is_video_flag() {
        let engine = PlayerEngine::new_in_memory().unwrap();
        let mut video_track = sample_track("mv_xyz", "Jalaraning Tresna (feat. Yesa Oktavia)");
        video_track.is_video = true;

        PlayerEngine::persist_last_session(&engine.db, &video_track, 42_500);
        let restored = engine
            .db
            .get_last_playback_session()
            .unwrap()
            .expect("session should be persisted");
        assert_eq!(restored.track.video_id, "mv_xyz");
        assert!(restored.is_video);
        assert!(restored.track.is_video);
        assert_eq!(restored.position_ms, 42_500);
    }
}
