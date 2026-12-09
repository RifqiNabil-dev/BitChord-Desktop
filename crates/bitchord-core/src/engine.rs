use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

use crate::addons::{AddonManager, ResolvedSource, SourceResolver};
use crate::audio::AudioEngine;
use crate::error::CoreResult;
use crate::innertube::InnerTubeClient;
use crate::lyrics::LyricsManager;
use crate::models::{AddonConfig, AudioFormatInfo, PaletteColors, PlaybackState, Track};
use crate::storage::Database;

/// Push events emitted by `PlayerEngine` for UI / SMTC / CLI subscribers.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload", rename_all = "camelCase")]
pub enum EngineEvent {
    StateChanged(PlaybackState),
    TrackChanged(Option<Track>),
    Progress { position_ms: u64, duration_ms: u64 },
    AudioFormatChanged(Option<AudioFormatInfo>),
    PaletteChanged(Option<PaletteColors>),
}

/// Top-level pure Rust facade coordinating storage, InnerTube, add-ons, audio, and lyrics.
pub struct PlayerEngine {
    pub db: Arc<Database>,
    pub innertube: InnerTubeClient,
    pub addons: AddonManager,
    pub source_resolver: SourceResolver,
    pub audio: AudioEngine,
    pub lyrics: LyricsManager,
    events: broadcast::Sender<EngineEvent>,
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
        let addons = AddonManager::new(Arc::clone(&db));
        let source_resolver = SourceResolver::new(Arc::clone(&db), innertube.clone())?;
        let audio = AudioEngine::new();
        let lyrics = LyricsManager::new();
        let (events, _) = broadcast::channel(64);
        Ok(Self {
            db,
            innertube,
            addons,
            source_resolver,
            audio,
            lyrics,
            events,
        })
    }

    pub fn subscribe(&self) -> broadcast::Receiver<EngineEvent> {
        self.events.subscribe()
    }

    pub fn playback_state(&self) -> PlaybackState {
        self.audio.playback_state()
    }

    pub fn toggle_playback(&self) -> PlaybackState {
        let state = self.audio.toggle_playback();
        let _ = self.events.send(EngineEvent::StateChanged(state.clone()));
        state
    }

    pub fn set_volume(&self, volume: f32) -> PlaybackState {
        let state = self.audio.set_volume(volume);
        let _ = self.events.send(EngineEvent::StateChanged(state.clone()));
        state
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

    pub fn remove_addon(&self, addon_id: &str) -> CoreResult<bool> {
        self.addons.remove(addon_id)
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
}
