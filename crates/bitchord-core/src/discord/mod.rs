//! Native Discord Rich Presence integration over local Discord Desktop IPC.
//!
//! Runs on a dedicated background OS thread driven by a non-blocking `mpsc` channel
//! so blocking named-pipe / Unix socket IPC never stalls the Tokio runtime or audio pipeline.

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use discord_rich_presence::activity::{Activity, ActivityType, Assets, Timestamps};
use discord_rich_presence::{DiscordIpc, DiscordIpcClient};

use crate::models::{
    AudioFormatInfo, DiscordRpcSettings, DiscordRpcStatus, PlaybackState, PlaybackStatus, Track,
};

const MAX_DISCORD_FIELD_LEN: usize = 128;
/// Discord RPC `status_display_type = 2` (`Details`) displays the song title (`details`)
/// in compact user status lines (member list / friend list) instead of the app name.
const STATUS_DISPLAY_TYPE_DETAILS: u8 = 2;
const INITIAL_RECONNECT_DELAY: Duration = Duration::from_secs(5);
const MAX_RECONNECT_DELAY: Duration = Duration::from_secs(15);
const WORKER_POLL_INTERVAL: Duration = Duration::from_secs(1);
const SHUTDOWN_ACK_TIMEOUT: Duration = Duration::from_millis(800);

/// Pure, testable representation of a Discord Rich Presence activity payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscordPresenceSnapshot {
    pub details: String,
    pub state: String,
    pub large_image: Option<String>,
    pub large_text: Option<String>,
    pub small_image: Option<String>,
    pub small_text: String,
    pub start_timestamp: Option<i64>,
    pub end_timestamp: Option<i64>,
}

/// Normalizes a text field for Discord IPC (`2..=128` characters).
pub fn normalize_discord_field(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    let base = if trimmed.is_empty() { fallback } else { trimmed };
    let char_count = base.chars().count();
    if char_count == 1 {
        // Discord rejects 1-character details/state strings.
        return format!("{base} ");
    }
    if char_count <= MAX_DISCORD_FIELD_LEN {
        return base.to_string();
    }
    let truncated: String = base.chars().take(MAX_DISCORD_FIELD_LEN - 1).collect();
    format!("{truncated}…")
}

/// Upgrades common YouTube/Google thumbnail size suffixes to 512px for crisp Discord cover art.
fn resolve_artwork_url(raw: Option<&str>) -> Option<String> {
    let url = raw?.trim();
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return None;
    }
    if url.len() > 256 {
        // Discord external image URLs have a 256-char cap.
        return None;
    }
    Some(url.to_string())
}

/// Formats `assets.large_text` for Discord Rich Presence.
///
/// Discord renders `large_text` as the third line in Listening cards, so we omit it when the
/// album name duplicates the track title (common on singles) or is absent.
pub fn format_large_text(
    track: &Track,
    audio_format: Option<&AudioFormatInfo>,
    show_lossless_badge: bool,
) -> Option<String> {
    if show_lossless_badge {
        if let Some(fmt) = audio_format {
            if fmt.is_lossless {
                let label = format!("{} • BitChord", fmt.badge_label());
                return Some(normalize_discord_field(&label, "BitChord"));
            }
        }
    }
    let title = track.title.trim();
    if let Some(album) = track
        .album_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if !album.eq_ignore_ascii_case(title) {
            return Some(normalize_discord_field(album, "BitChord"));
        }
    }
    None
}

/// Computes the desired Discord Rich Presence snapshot for a given playback state and settings.
///
/// Returns `None` when presence should be cleared (`Stopped`, no active track, or `Paused` with
/// `clear_on_pause = true`).
pub fn build_presence_snapshot(
    playback: &PlaybackState,
    settings: &DiscordRpcSettings,
    now_epoch_secs: i64,
) -> Option<DiscordPresenceSnapshot> {
    if !settings.enabled {
        return None;
    }
    let track = playback.current_track.as_ref()?;

    match playback.status {
        PlaybackStatus::Stopped => None,
        PlaybackStatus::Buffering => None,
        PlaybackStatus::Paused => {
            if settings.clear_on_pause {
                return None;
            }
            let details = normalize_discord_field(&track.title, "Unknown Track");
            let artist_paused = if track.artist.trim().is_empty() {
                "Paused".to_string()
            } else {
                format!("{} • Paused", track.artist.trim())
            };
            let state = normalize_discord_field(&artist_paused, "Paused");
            let large_image = resolve_artwork_url(track.thumbnail_url.as_deref());
            let large_text = format_large_text(
                track,
                playback.audio_format.as_ref(),
                settings.show_lossless_badge,
            );
            Some(DiscordPresenceSnapshot {
                details,
                state,
                large_image,
                large_text,
                small_image: Some("bitchord".to_string()),
                small_text: "Paused".to_string(),
                start_timestamp: None,
                end_timestamp: None,
            })
        }
        PlaybackStatus::Playing => {
            let details = normalize_discord_field(&track.title, "Unknown Track");
            let state = normalize_discord_field(&track.artist, "Unknown Artist");
            let large_image = resolve_artwork_url(track.thumbnail_url.as_deref());
            let large_text = format_large_text(
                track,
                playback.audio_format.as_ref(),
                settings.show_lossless_badge,
            );

            let effective_duration_ms = if playback.duration_ms > 0 {
                playback.duration_ms
            } else {
                track.duration_ms.unwrap_or(0)
            };
            let clamped_pos_ms = if effective_duration_ms > 0 {
                playback.position_ms.min(effective_duration_ms)
            } else {
                playback.position_ms
            };

            let pos_secs = (clamped_pos_ms / 1000) as i64;
            let dur_secs = (effective_duration_ms / 1000) as i64;
            let start_ts = now_epoch_secs.saturating_sub(pos_secs);
            let end_ts = if dur_secs > 0 {
                Some(start_ts.saturating_add(dur_secs).max(start_ts + 1))
            } else {
                None
            };

            Some(DiscordPresenceSnapshot {
                details,
                state,
                large_image,
                large_text,
                small_image: Some("bitchord".to_string()),
                small_text: "Playing on BitChord".to_string(),
                start_timestamp: Some(start_ts),
                end_timestamp: end_ts,
            })
        }
    }
}

#[allow(clippy::large_enum_variant)]
enum DiscordCommand {
    UpdatePlayback {
        state: PlaybackState,
        force: bool,
    },
    UpdateSettings(DiscordRpcSettings),
    Clear,
    Shutdown(Option<Sender<()>>),
}

type StatusCallback = Arc<dyn Fn(DiscordRpcStatus) + Send + Sync>;

/// Non-blocking manager for Discord Desktop Rich Presence IPC.
pub struct DiscordRpcManager {
    tx: Sender<DiscordCommand>,
    status: Arc<RwLock<DiscordRpcStatus>>,
    settings: Arc<RwLock<DiscordRpcSettings>>,
}

impl DiscordRpcManager {
    /// Spawns the background Discord RPC worker thread.
    pub fn new(initial_settings: DiscordRpcSettings, on_status_change: StatusCallback) -> Self {
        let normalized = initial_settings.normalized();
        let initial_status = if normalized.enabled {
            DiscordRpcStatus::Disconnected
        } else {
            DiscordRpcStatus::Disabled
        };

        let status = Arc::new(RwLock::new(initial_status));
        let settings = Arc::new(RwLock::new(normalized.clone()));
        let (tx, rx) = mpsc::channel();

        let status_bg = Arc::clone(&status);
        let spawn_res = std::thread::Builder::new()
            .name("bitchord-discord-rpc".to_string())
            .spawn(move || {
                run_worker(rx, normalized, status_bg, on_status_change);
            });
        if let Err(err) = spawn_res {
            tracing::warn!(%err, "Failed to spawn Discord RPC background thread");
        }

        Self {
            tx,
            status,
            settings,
        }
    }

    /// Returns the current connection status (`Connected`, `Disconnected`, or `Disabled`).
    pub fn status(&self) -> DiscordRpcStatus {
        *self.status.read().expect("discord status lock poisoned")
    }

    /// Returns the current in-memory Discord RPC settings.
    pub fn settings(&self) -> DiscordRpcSettings {
        self.settings
            .read()
            .expect("discord settings lock poisoned")
            .clone()
    }

    /// Applies updated settings asynchronously on the background worker.
    pub fn update_settings(&self, new_settings: DiscordRpcSettings) {
        let normalized = new_settings.normalized();
        if let Ok(mut guard) = self.settings.write() {
            *guard = normalized.clone();
        }
        let _ = self.tx.send(DiscordCommand::UpdateSettings(normalized));
    }

    /// Notifies the worker of a playback state / track / audio format update.
    pub fn update_playback(&self, state: PlaybackState) {
        let _ = self.tx.send(DiscordCommand::UpdatePlayback {
            state,
            force: false,
        });
    }

    /// Notifies the worker of a seek event so Discord timestamps are immediately recalculated.
    pub fn notify_seek(&self, state: PlaybackState) {
        let _ = self.tx.send(DiscordCommand::UpdatePlayback { state, force: true });
    }

    /// Clears the current Discord Rich Presence activity without disabling the manager.
    pub fn clear(&self) {
        let _ = self.tx.send(DiscordCommand::Clear);
    }

    /// Clears Discord activity, closes IPC cleanly, and waits briefly for confirmation.
    pub fn shutdown(&self) {
        let (ack_tx, ack_rx) = mpsc::channel();
        if self.tx.send(DiscordCommand::Shutdown(Some(ack_tx))).is_ok() {
            let _ = ack_rx.recv_timeout(SHUTDOWN_ACK_TIMEOUT);
        }
    }
}

impl Drop for DiscordRpcManager {
    fn drop(&mut self) {
        let _ = self.tx.send(DiscordCommand::Shutdown(None));
    }
}

fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn set_status(
    status_lock: &Arc<RwLock<DiscordRpcStatus>>,
    on_status_change: &StatusCallback,
    next: DiscordRpcStatus,
) {
    let changed = {
        let mut guard = status_lock.write().expect("discord status lock poisoned");
        if *guard == next {
            false
        } else {
            *guard = next;
            true
        }
    };
    if changed {
        on_status_change(next);
    }
}

fn presence_dedup_key(playback: &PlaybackState, settings: &DiscordRpcSettings) -> String {
    let video_id = playback
        .current_track
        .as_ref()
        .map(|t| t.video_id.as_str())
        .unwrap_or("");
    let title = playback
        .current_track
        .as_ref()
        .map(|t| t.title.as_str())
        .unwrap_or("");
    let fmt = playback
        .audio_format
        .as_ref()
        .map(|f| format!("{}:{}", f.is_lossless, f.badge_label()))
        .unwrap_or_default();
    format!(
        "{:?}|{video_id}|{title}|{fmt}|{}|{}",
        playback.status, settings.show_lossless_badge, settings.clear_on_pause
    )
}

fn build_set_activity_payload(snapshot: &DiscordPresenceSnapshot) -> serde_json::Value {
    let mut assets = Assets::new().small_text(&snapshot.small_text);
    if let Some(ref large_img) = snapshot.large_image {
        assets = assets.large_image(large_img);
    }
    if let Some(ref large_txt) = snapshot.large_text {
        assets = assets.large_text(large_txt);
    }
    if let Some(ref small_img) = snapshot.small_image {
        assets = assets.small_image(small_img);
    }

    let mut activity = Activity::new()
        .activity_type(ActivityType::Listening)
        .details(&snapshot.details)
        .state(&snapshot.state)
        .assets(assets);

    if snapshot.start_timestamp.is_some() || snapshot.end_timestamp.is_some() {
        let mut ts = Timestamps::new();
        if let Some(start) = snapshot.start_timestamp {
            ts = ts.start(start);
        }
        if let Some(end) = snapshot.end_timestamp {
            ts = ts.end(end);
        }
        activity = activity.timestamps(ts);
    }

    let mut activity_json =
        serde_json::to_value(activity).unwrap_or_else(|_| serde_json::json!({}));
    if let Some(obj) = activity_json.as_object_mut() {
        obj.insert(
            "status_display_type".to_string(),
            serde_json::json!(STATUS_DISPLAY_TYPE_DETAILS),
        );
    }

    serde_json::json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": std::process::id(),
            "activity": activity_json,
        },
        "nonce": uuid::Uuid::new_v4().to_string(),
    })
}

fn push_snapshot(
    client: &mut DiscordIpcClient,
    snapshot: &DiscordPresenceSnapshot,
) -> Result<(), Box<dyn std::error::Error>> {
    let payload = build_set_activity_payload(snapshot);
    client.send(payload, 1)
}

fn disconnect_client(client: &mut Option<DiscordIpcClient>, clear_first: bool) {
    if let Some(mut c) = client.take() {
        if clear_first {
            let _ = c.clear_activity();
        }
        let _ = c.close();
    }
}

fn try_connect(client_id: &str) -> Result<DiscordIpcClient, Box<dyn std::error::Error>> {
    let mut client = DiscordIpcClient::new(client_id)?;
    client.connect()?;
    Ok(client)
}

fn run_worker(
    rx: mpsc::Receiver<DiscordCommand>,
    mut settings: DiscordRpcSettings,
    status_lock: Arc<RwLock<DiscordRpcStatus>>,
    on_status_change: StatusCallback,
) {
    let mut client: Option<DiscordIpcClient> = None;
    let mut connected_client_id: Option<String> = None;
    let mut last_playback: Option<PlaybackState> = None;
    let mut last_dedup_key: Option<String> = None;
    let mut reconnect_delay = INITIAL_RECONNECT_DELAY;
    let mut next_reconnect_at: Option<Instant> = if settings.enabled {
        Some(Instant::now())
    } else {
        None
    };

    let apply_playback = |client: &mut Option<DiscordIpcClient>,
                          settings: &DiscordRpcSettings,
                          playback: &PlaybackState,
                          force: bool,
                          last_dedup_key: &mut Option<String>,
                          status_lock: &Arc<RwLock<DiscordRpcStatus>>,
                          on_status_change: &StatusCallback,
                          next_reconnect_at: &mut Option<Instant>,
                          reconnect_delay: Duration| {
        if !settings.enabled {
            return;
        }
        // Keep current presence steady during brief buffering stalls.
        if playback.status == PlaybackStatus::Buffering {
            return;
        }

        let key = presence_dedup_key(playback, settings);
        if !force && last_dedup_key.as_deref() == Some(key.as_str()) {
            return;
        }

        let Some(c) = client.as_mut() else {
            return;
        };

        let result = match build_presence_snapshot(playback, settings, now_unix_secs()) {
            Some(snapshot) => push_snapshot(c, &snapshot),
            None => c.clear_activity(),
        };

        match result {
            Ok(()) => {
                *last_dedup_key = Some(key);
            }
            Err(err) => {
                tracing::debug!(%err, "Discord IPC write failed; scheduling auto-reconnect");
                disconnect_client(client, false);
                *last_dedup_key = None;
                set_status(status_lock, on_status_change, DiscordRpcStatus::Disconnected);
                *next_reconnect_at = Some(Instant::now() + reconnect_delay);
            }
        }
    };

    loop {
        // Attempt initial connect / auto-reconnect when due.
        if settings.enabled && client.is_none() {
            let due = next_reconnect_at.is_some_and(|t| Instant::now() >= t);
            if due {
                let cid = settings.effective_client_id().to_string();
                match try_connect(&cid) {
                    Ok(c) => {
                        tracing::info!(client_id = %cid, "Connected to Discord Desktop IPC");
                        client = Some(c);
                        connected_client_id = Some(cid);
                        reconnect_delay = INITIAL_RECONNECT_DELAY;
                        next_reconnect_at = None;
                        set_status(&status_lock, &on_status_change, DiscordRpcStatus::Connected);

                        if let Some(ref playback) = last_playback {
                            apply_playback(
                                &mut client,
                                &settings,
                                playback,
                                true,
                                &mut last_dedup_key,
                                &status_lock,
                                &on_status_change,
                                &mut next_reconnect_at,
                                reconnect_delay,
                            );
                        }
                    }
                    Err(err) => {
                        tracing::trace!(%err, "Discord Desktop IPC not available; will retry");
                        set_status(
                            &status_lock,
                            &on_status_change,
                            DiscordRpcStatus::Disconnected,
                        );
                        next_reconnect_at = Some(Instant::now() + reconnect_delay);
                        reconnect_delay = (reconnect_delay + Duration::from_secs(5)).min(MAX_RECONNECT_DELAY);
                    }
                }
            }
        }

        match rx.recv_timeout(WORKER_POLL_INTERVAL) {
            Ok(DiscordCommand::UpdatePlayback { state, force }) => {
                if state.status != PlaybackStatus::Buffering {
                    last_playback = Some(state.clone());
                }
                apply_playback(
                    &mut client,
                    &settings,
                    &state,
                    force,
                    &mut last_dedup_key,
                    &status_lock,
                    &on_status_change,
                    &mut next_reconnect_at,
                    reconnect_delay,
                );
            }
            Ok(DiscordCommand::UpdateSettings(new_settings)) => {
                let prev_cid = connected_client_id.clone();
                let new_cid = new_settings.effective_client_id().to_string();
                settings = new_settings;
                last_dedup_key = None;

                if !settings.enabled {
                    disconnect_client(&mut client, true);
                    connected_client_id = None;
                    next_reconnect_at = None;
                    set_status(&status_lock, &on_status_change, DiscordRpcStatus::Disabled);
                } else {
                    if client.is_some() && prev_cid.as_deref() != Some(new_cid.as_str()) {
                        disconnect_client(&mut client, true);
                        connected_client_id = None;
                    }
                    if client.is_none() {
                        set_status(
                            &status_lock,
                            &on_status_change,
                            DiscordRpcStatus::Disconnected,
                        );
                        reconnect_delay = INITIAL_RECONNECT_DELAY;
                        next_reconnect_at = Some(Instant::now());
                    } else if let Some(ref playback) = last_playback {
                        apply_playback(
                            &mut client,
                            &settings,
                            playback,
                            true,
                            &mut last_dedup_key,
                            &status_lock,
                            &on_status_change,
                            &mut next_reconnect_at,
                            reconnect_delay,
                        );
                    }
                }
            }
            Ok(DiscordCommand::Clear) => {
                last_playback = None;
                last_dedup_key = None;
                if let Some(c) = client.as_mut() {
                    if let Err(err) = c.clear_activity() {
                        tracing::debug!(%err, "Discord IPC clear_activity failed");
                        disconnect_client(&mut client, false);
                        set_status(
                            &status_lock,
                            &on_status_change,
                            DiscordRpcStatus::Disconnected,
                        );
                        next_reconnect_at = Some(Instant::now() + reconnect_delay);
                    }
                }
            }
            Ok(DiscordCommand::Shutdown(ack)) => {
                disconnect_client(&mut client, true);
                if settings.enabled {
                    set_status(
                        &status_lock,
                        &on_status_change,
                        DiscordRpcStatus::Disconnected,
                    );
                }
                if let Some(ack_tx) = ack {
                    let _ = ack_tx.send(());
                }
                break;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                disconnect_client(&mut client, true);
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::QueueTier;

    fn sample_track() -> Track {
        Track {
            video_id: "dQw4w9WgXcQ".to_string(),
            title: "Bohemian Rhapsody".to_string(),
            artist: "Queen".to_string(),
            artists: vec![],
            album_id: Some("MPREb_test".to_string()),
            album_name: Some("A Night at the Opera".to_string()),
            duration_ms: Some(354_000),
            thumbnail_url: Some("https://lh3.googleusercontent.com/cover=w512-h512".to_string()),
            is_video: false,
            is_explicit: Some(false),
            queue_tier: QueueTier::Context,
            queue_entry_id: None,
            playback_source: None,
        }
    }

    fn lossless_format() -> AudioFormatInfo {
        AudioFormatInfo {
            codec: "FLAC".to_string(),
            sample_rate_hz: Some(96_000),
            bit_depth: Some(24),
            bitrate_kbps: Some(4608),
            channels: Some(2),
            source_name: "Tidal Add-on".to_string(),
            is_lossless: true,
            is_hi_res: true,
        }
    }

    fn lossy_format() -> AudioFormatInfo {
        AudioFormatInfo {
            codec: "OPUS".to_string(),
            sample_rate_hz: Some(48_000),
            bit_depth: None,
            bitrate_kbps: Some(128),
            channels: Some(2),
            source_name: "YouTube Music".to_string(),
            is_lossless: false,
            is_hi_res: false,
        }
    }

    fn playback(
        status: PlaybackStatus,
        position_ms: u64,
        duration_ms: u64,
        format: Option<AudioFormatInfo>,
    ) -> PlaybackState {
        PlaybackState {
            status,
            current_track: Some(sample_track()),
            position_ms,
            duration_ms,
            volume: 1.0,
            muted: false,
            crossfade_seconds: 0.0,
            audio_format: format,
        }
    }

    #[test]
    fn test_playing_lossless_snapshot_timestamps_and_badge() {
        let settings = DiscordRpcSettings::default();
        let state = playback(PlaybackStatus::Playing, 65_000, 354_000, Some(lossless_format()));
        let now = 1_700_000_100;

        let snap = build_presence_snapshot(&state, &settings, now).expect("expected snapshot");
        assert_eq!(snap.details, "Bohemian Rhapsody");
        assert_eq!(snap.state, "Queen");
        assert_eq!(
            snap.large_image.as_deref(),
            Some("https://lh3.googleusercontent.com/cover=w512-h512")
        );
        assert_eq!(
            snap.large_text.as_deref(),
            Some("FLAC 24-bit/96kHz • BitChord")
        );
        assert_eq!(snap.small_text, "Playing on BitChord");
        assert_eq!(snap.start_timestamp, Some(now - 65));
        assert_eq!(snap.end_timestamp, Some((now - 65) + 354));
    }

    #[test]
    fn test_playing_lossy_uses_album_name_for_large_text() {
        let settings = DiscordRpcSettings::default();
        let state = playback(PlaybackStatus::Playing, 10_000, 354_000, Some(lossy_format()));
        let snap = build_presence_snapshot(&state, &settings, 1_700_000_000).unwrap();
        assert_eq!(snap.large_text.as_deref(), Some("A Night at the Opera"));
    }

    #[test]
    fn test_single_with_same_album_and_title_omits_large_text() {
        let settings = DiscordRpcSettings::default();
        let mut state = playback(PlaybackStatus::Playing, 33_000, 312_000, Some(lossy_format()));
        if let Some(ref mut track) = state.current_track {
            track.title = "Negoro Angin".to_string();
            track.artist = "Denny Caknan".to_string();
            track.album_name = Some("Negoro Angin".to_string());
        }
        let snap = build_presence_snapshot(&state, &settings, 1_700_000_000).unwrap();
        assert_eq!(snap.details, "Negoro Angin");
        assert_eq!(snap.state, "Denny Caknan");
        assert_eq!(snap.large_text, None);

        let payload = build_set_activity_payload(&snap);
        assert!(payload["args"]["activity"]["assets"]
            .get("large_text")
            .is_none());
    }

    #[test]
    fn test_paused_respects_clear_on_pause_setting() {
        let state = playback(PlaybackStatus::Paused, 42_000, 354_000, Some(lossless_format()));

        assert!(
            build_presence_snapshot(&state, &DiscordRpcSettings::default(), 1_700_000_000)
                .is_none()
        );

        let keep_paused = DiscordRpcSettings {
            clear_on_pause: false,
            ..Default::default()
        };
        let snap = build_presence_snapshot(&state, &keep_paused, 1_700_000_000).unwrap();
        assert_eq!(snap.small_text, "Paused");
        assert_eq!(snap.state, "Queen • Paused");
        assert_eq!(snap.start_timestamp, None);
        assert_eq!(snap.end_timestamp, None);

        let clear_paused = DiscordRpcSettings {
            clear_on_pause: true,
            ..Default::default()
        };
        assert!(build_presence_snapshot(&state, &clear_paused, 1_700_000_000).is_none());
    }

    #[test]
    fn test_stopped_and_disabled_return_none() {
        let stopped = playback(PlaybackStatus::Stopped, 0, 0, None);
        assert!(build_presence_snapshot(&stopped, &DiscordRpcSettings::default(), 1_700_000_000)
            .is_none());

        let playing = playback(PlaybackStatus::Playing, 10_000, 200_000, None);
        let disabled = DiscordRpcSettings {
            enabled: false,
            ..Default::default()
        };
        assert!(build_presence_snapshot(&playing, &disabled, 1_700_000_000).is_none());
    }

    #[test]
    fn test_normalize_discord_field_bounds() {
        assert_eq!(normalize_discord_field("A", "Fallback"), "A ");
        assert_eq!(normalize_discord_field("   ", "Fallback"), "Fallback");
        let long = "x".repeat(200);
        let norm = normalize_discord_field(&long, "Fallback");
        assert_eq!(norm.chars().count(), MAX_DISCORD_FIELD_LEN);
        assert!(norm.ends_with('…'));
    }

    #[test]
    fn test_set_activity_payload_uses_details_status_display_type() {
        let settings = DiscordRpcSettings::default();
        let state = playback(PlaybackStatus::Playing, 15_000, 354_000, Some(lossless_format()));
        let snap = build_presence_snapshot(&state, &settings, 1_700_000_000).unwrap();
        let payload = build_set_activity_payload(&snap);

        assert_eq!(payload["cmd"], "SET_ACTIVITY");
        assert_eq!(payload["args"]["activity"]["type"], 2);
        assert_eq!(payload["args"]["activity"]["status_display_type"], 2);
        assert_eq!(payload["args"]["activity"]["details"], "Bohemian Rhapsody");
        assert_eq!(payload["args"]["activity"]["state"], "Queen");
    }
}
