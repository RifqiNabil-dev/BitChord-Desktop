use std::path::Path;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

use crate::addons::{AddonManager, ResolvedSource, SourceResolver};
use crate::audio::{AudioEngine, AudioPipelineEvent, AudioSourceSpec};
use crate::discord::DiscordRpcManager;
use crate::error::{CoreError, CoreResult};
use crate::innertube::{extract_sapisid, CatalogItem, InnerTubeAuth, InnerTubeClient};
use crate::local_library::{is_local_track_id, LocalLibraryManager};
use crate::lyrics::{LyricsManager, LyricsQuery};
use crate::models::{
    AddonConfig, AddonResolutionMode, AudioFormatInfo, AudioOutputDevice, BackupImportSummary,
    DiscordRpcSettings, DiscordRpcStatus, DspSettings, LocalFolder, LocalLibrarySettings,
    LocalScanSummary, LocalTrack, LyricDocument, LyricsSourcesConfig, NetworkShareConfig,
    PaletteColors, PlaybackHistoryEntry, PlaybackState, PlaybackStatus, QueueTier, QueueTimeline,
    RepeatMode, ReplayStats, StoredAuthSession, Track, UiContentPreferences,
    YouTubeAccountSummary, YouTubeAuthStatus, MIN_HISTORY_LISTEN_MS,
};
use crate::palette::extract_palette_from_url;
use crate::storage::Database;

const YOUTUBE_AUTH_PROVIDER: &str = "youtube_music";

#[derive(Debug, Clone)]
struct ActiveListenSession {
    track: Track,
    source_name: Option<String>,
    accumulated_ms: u64,
    playing_since: Option<Instant>,
    started_at_unix: i64,
    persisted_row_id: Option<i64>,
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

/// Push events emitted by `PlayerEngine` for UI / SMTC / CLI subscribers.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload", rename_all = "camelCase")]
pub enum EngineEvent {
    StateChanged(PlaybackState),
    TrackChanged(Option<Track>),
    TrackEnded(PlaybackState),
    Progress { position_ms: u64, duration_ms: u64 },
    AudioFormatChanged(Option<AudioFormatInfo>),
    PaletteChanged(Option<PaletteColors>),
    QueueChanged(QueueTimeline),
    YouTubeAuthChanged(YouTubeAuthStatus),
    DiscordStatusChanged(DiscordRpcStatus),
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
    pub addons: AddonManager,
    pub local_library: LocalLibraryManager,
    pub source_resolver: SourceResolver,
    pub audio: AudioEngine,
    pub lyrics: LyricsManager,
    pub discord: Arc<DiscordRpcManager>,
    pub queue: Arc<RwLock<QueueTimeline>>,
    history_tracker: Arc<Mutex<PlaybackHistoryTracker>>,
    events: broadcast::Sender<EngineEvent>,
}

impl Drop for PlayerEngine {
    fn drop(&mut self) {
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
        let addons = AddonManager::new(Arc::clone(&db));
        let local_library = LocalLibraryManager::new(Arc::clone(&db))?;
        let source_resolver = SourceResolver::new(Arc::clone(&db), innertube.clone())?;
        let audio = AudioEngine::new();
        if let Ok(saved_dsp) = db.get_dsp_settings() {
            audio.update_dsp_settings(saved_dsp);
        }
        let lyrics = LyricsManager::with_context(Arc::clone(&db), innertube.clone());
        let queue = Arc::new(RwLock::new(QueueTimeline::new()));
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
        audio.set_event_callback(move |ev| match ev {
            AudioPipelineEvent::TrackPromoted { track, format } => {
                if let Ok(mut tracker) = history_cb.lock() {
                    tracker.start_session(&db_cb, track.clone(), Some(format.source_name.clone()));
                }
                let snapshot = if let Ok(mut q) = queue_cb.write() {
                    let _ = q.advance_next();
                    Some(q.clone())
                } else {
                    None
                };
                let promoted_state = PlaybackState {
                    status: PlaybackStatus::Playing,
                    current_track: Some(track.clone()),
                    position_ms: 0,
                    duration_ms: track.duration_ms.unwrap_or(0),
                    volume: 1.0,
                    muted: false,
                    crossfade_seconds: 0.0,
                    audio_format: Some(format.clone()),
                };
                discord_cb.update_playback(promoted_state);
                let _ = events_cb.send(EngineEvent::TrackChanged(Some(track)));
                let _ = events_cb.send(EngineEvent::AudioFormatChanged(Some(format)));
                if let Some(q) = snapshot {
                    let _ = events_cb.send(EngineEvent::QueueChanged(q));
                }
            }
            AudioPipelineEvent::TrackReplayed(state) => {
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
            AudioPipelineEvent::Error { message, state } => {
                if let Ok(mut tracker) = history_cb.lock() {
                    tracker.pause(&db_cb);
                }
                tracing::warn!(%message, "Audio pipeline reported playback error");
                discord_cb.update_playback(state.clone());
                let _ = events_cb.send(EngineEvent::StateChanged(state));
            }
        });

        Ok(Self {
            db,
            innertube,
            addons,
            local_library,
            source_resolver,
            audio,
            lyrics,
            discord,
            queue,
            history_tracker,
            events,
        })
    }

    pub fn subscribe(&self) -> broadcast::Receiver<EngineEvent> {
        self.events.subscribe()
    }

    pub fn playback_state(&self) -> PlaybackState {
        let state = self.audio.playback_state();
        if state.status == PlaybackStatus::Playing {
            if let Ok(mut tracker) = self.history_tracker.lock() {
                tracker.checkpoint_if_threshold_reached(&self.db, false);
            }
        }
        state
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
        if let Ok(mut tracker) = self.history_tracker.lock() {
            tracker.pause(&self.db);
        }
        self.discord.update_playback(state.clone());
        let _ = self.events.send(EngineEvent::StateChanged(state.clone()));
        state
    }

    pub fn stop(&self) -> PlaybackState {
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

    pub fn set_volume(&self, volume: f32) -> PlaybackState {
        let state = self.audio.set_volume(volume);
        let _ = self.events.send(EngineEvent::StateChanged(state.clone()));
        state
    }

    pub fn set_muted(&self, muted: bool) -> PlaybackState {
        let state = self.audio.set_muted(muted);
        let _ = self.events.send(EngineEvent::StateChanged(state.clone()));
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

    pub fn toggle_shuffle(&self) -> QueueTimeline {
        let snapshot = {
            let mut q = self.queue.write().expect("queue lock poisoned");
            q.toggle_shuffle();
            q.clone()
        };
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

    async fn play_resolved_track(
        &self,
        mut track: Track,
        output_supports_lossless: bool,
    ) -> CoreResult<AudioFormatInfo> {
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
        // tracks instead of music video uploads before add-on / InnerTube stream lookup.
        if !is_local_track_id(&track.video_id)
            && track.is_video
            && self
                .db
                .get_ui_content_preferences()
                .map(|p| p.prefer_music_only)
                .unwrap_or(false)
        {
            if let Ok(Some(atv_track)) = self.innertube.resolve_official_audio_track(&track).await {
                tracing::info!(
                    original_video_id = %track.video_id,
                    atv_video_id = %atv_track.video_id,
                    title = %atv_track.title,
                    "Resolved official ATV audio version for prefer_music_only"
                );
                track = atv_track;
                let _ = self.events.send(EngineEvent::TrackChanged(Some(track.clone())));
            }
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

        let spec = match self
            .resolve_audio_source_spec(&track, output_supports_lossless, false)
            .await
        {
            Ok(spec) => spec,
            Err(err) => {
                let mut failed_state = self.audio.playback_state();
                if failed_state.status == PlaybackStatus::Buffering {
                    failed_state.status = PlaybackStatus::Paused;
                }
                let _ = self.events.send(EngineEvent::StateChanged(failed_state));
                return Err(err);
            }
        };

        let rt_handle = tokio::runtime::Handle::current();
        let format_info = match self
            .audio
            .load_and_play(spec, track.clone(), Some(rt_handle))
        {
            Ok(info) => info,
            Err(err) => {
                let mut failed_state = self.audio.playback_state();
                if failed_state.status == PlaybackStatus::Buffering {
                    failed_state.status = PlaybackStatus::Paused;
                }
                let _ = self.events.send(EngineEvent::StateChanged(failed_state));
                return Err(err);
            }
        };

        let state = self.audio.playback_state();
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
        self.play_resolved_track(track, output_supports_lossless).await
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
            let mut seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0x9E37_79B9_7F4A_7C15);
            if seed == 0 {
                seed = 0x517C_C1B7_2722_0A95;
            }
            for i in (1..tracks.len()).rev() {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                let j = (seed as usize) % (i + 1);
                tracks.swap(i, j);
            }
        }
        let idx = if shuffle { 0 } else { start_index.min(tracks.len() - 1) };
        let Some(first) = self.start_context_queue(tracks, idx, source_title) else {
            return Ok(None);
        };
        let fmt = self
            .play_resolved_track(first, output_supports_lossless)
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
                self.play_resolved_track(track, output_supports_lossless)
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
                self.play_resolved_track(track, output_supports_lossless)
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
        let (target, snapshot) = {
            let mut q = self.queue.write().expect("queue lock poisoned");
            let target = q.jump_to(index).cloned();
            (target, q.clone())
        };
        let _ = self.events.send(EngineEvent::QueueChanged(snapshot));
        match target {
            Some(track) => Ok(Some(
                self.play_resolved_track(track, output_supports_lossless)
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
        let next_track = {
            let q = self.queue.read().expect("queue lock poisoned");
            q.peek_next().cloned()
        };
        let Some(track) = next_track else {
            return Ok(None);
        };
        let spec = self
            .resolve_audio_source_spec(&track, output_supports_lossless, false)
            .await?;
        let rt_handle = tokio::runtime::Handle::current();
        let format = self.audio.prebuffer_standby(spec, track, Some(rt_handle))?;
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
        let format_info = self
            .audio
            .load_and_play(spec, track.clone(), Some(rt_handle))?;

        if resume_pos_ms > 0 {
            let _ = self.audio.seek_to(resume_pos_ms);
        }
        if was_paused {
            let _ = self.audio.pause();
        }

        let state = self.audio.playback_state();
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
        let format_info = self
            .audio
            .load_and_play(spec, track.clone(), Some(rt_handle))?;

        if resume_pos_ms > 0 {
            let _ = self.audio.seek_to(resume_pos_ms);
        }
        if was_paused {
            let _ = self.audio.pause();
        }

        let state = self.audio.playback_state();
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
        // Local folders, SMB network shares, and WebDAV tracks bypass add-ons & InnerTube
        // and stream directly through Symphonia + WASAPI with native format telemetry.
        if is_local_track_id(&track.video_id) {
            return self.local_library.resolve_audio_source(&track.video_id);
        }

        let mode = self.addon_resolution_mode().unwrap_or_default();
        let resolved = if force_addon_lookup || mode == AddonResolutionMode::BeforePlay {
            if let Some(addon_source) = self
                .source_resolver
                .resolve_addons_only(track, output_supports_lossless, force_addon_lookup)
                .await?
            {
                addon_source
            } else {
                self.source_resolver.resolve_innertube_only(track).await?
            }
        } else {
            self.source_resolver.resolve_innertube_only(track).await?
        };

        self.resolved_source_to_spec(track, resolved).await
    }

    async fn resolved_source_to_spec(
        &self,
        _track: &Track,
        resolved: ResolvedSource,
    ) -> CoreResult<AudioSourceSpec> {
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
                Ok(AudioSourceSpec::Http {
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
                })
            }
            ResolvedSource::InnerTube(stream) => {
                // Both WebM/Opus 48 kHz (`mkv` + pure-Rust Opus decoder) and MP4/AAC
                // (`isomp4` + `aac`) are decoded natively by `DecodedDeck`.
                let lower_mime = stream.mime_type.to_ascii_lowercase();
                let ext = if lower_mime.contains("webm") || stream.codec.eq_ignore_ascii_case("opus")
                {
                    Some("webm".to_string())
                } else if lower_mime.contains("mp4") || stream.codec.eq_ignore_ascii_case("aac") {
                    Some("m4a".to_string())
                } else {
                    None
                };

                let source_name = stream.telemetry_source_label();

                Ok(AudioSourceSpec::Http {
                    url: stream.url,
                    headers: stream.headers,
                    content_length: stream.content_length,
                    source_name,
                    claimed_bitrate_kbps: Some(stream.bitrate_kbps),
                    hint_extension: ext,
                    loudness_db: stream.loudness_db,
                })
            }
        }
    }

    /// Fetches synced lyrics for a track using the multi-provider race + 12h SQLite cache.
    pub async fn fetch_lyrics(&self, query: &LyricsQuery) -> CoreResult<Option<LyricDocument>> {
        self.lyrics.fetch_query(query).await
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
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(8))
            .build()?;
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

    /// Fetches tracks for a YouTube Music playlist (`browseId`).
    pub async fn get_playlist_tracks(&self, browse_id: &str) -> CoreResult<Vec<Track>> {
        self.innertube.browse_playlist_tracks(browse_id).await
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
        if let Ok(mut tracker) = self.history_tracker.lock() {
            tracker.checkpoint_if_threshold_reached(&self.db, true);
        }
        self.db.export_backup_json()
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
        assert!(matches!(ev, EngineEvent::StateChanged(_)));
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
}
