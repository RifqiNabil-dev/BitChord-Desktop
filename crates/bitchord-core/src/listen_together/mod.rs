//! Built-in "Listen Together": a lightweight WebSocket client that synchronizes playback
//! between a host and guests through a relay server (see `relay-server/`).
//!
//! State machine: `Disconnected -> Connecting -> Hosting | Joined`, with light auto-reconnect.
//! Guests only issue a corrective `seek_to` when drift exceeds [`DRIFT_THRESHOLD_MS`].

use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use futures_util::{Sink, SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{mpsc, Notify};
use tokio_tungstenite::tungstenite::Message;

/// Origin header sent on relay handshakes (matches relay-server ALLOWED_ORIGINS).
const LISTEN_TOGETHER_ORIGIN: &str = "https://desktop.bitchord.app";

use crate::engine::{EngineEvent, PlayerEngine};
use crate::error::{CoreError, CoreResult};
use crate::models::{PlaybackState, PlaybackStatus, Track};

/// Default relay used when the user has not configured a custom URL.
/// Replace with your own host (see `relay-server/README.md`).
pub const DEFAULT_LISTEN_TOGETHER_RELAY_URL: &str = match option_env!("BITCHORD_DEFAULT_RELAY_URL") {
    Some(url) if !url.is_empty() => url,
    _ => "wss://listen.example.com/ws",
};
/// Guests only correct playback position when drift exceeds this many milliseconds.
pub const DRIFT_THRESHOLD_MS: u64 = 1200;
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(5);
const RETRY_COOLDOWN: Duration = Duration::from_secs(3);
const MAX_RECONNECT_ATTEMPTS: u32 = 6;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(12);
const MAX_SYNC_QUEUE: usize = 30;
/// Maximum permitted length of a custom Listen Together relay URL.
pub const MAX_RELAY_URL_LEN: usize = 512;

/// Observable Listen Together connection state (emitted via `EngineEvent::ListenTogetherChanged`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "status",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ListenTogetherState {
    Disconnected { error: Option<String> },
    Connecting,
    Hosting { room_code: String, participants: u32 },
    Joined { room_code: String, host_name: String, participants: u32 },
}

impl Default for ListenTogetherState {
    fn default() -> Self {
        Self::Disconnected { error: None }
    }
}

/// Playback sync events relayed from host to guests.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SyncEvent {
    TrackChanged { track: Track, position_ms: u64, playing: bool },
    Play { position_ms: u64 },
    Pause { position_ms: u64 },
    Seek { position_ms: u64, playing: bool },
    Heartbeat {
        position_ms: u64,
        playing: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        track: Option<Track>,
    },
    QueueChanged { tracks: Vec<Track> },
}

/// Validates a Listen Together relay WebSocket URL.
///
/// Enforces:
/// - Maximum length of [`MAX_RELAY_URL_LEN`] (512) characters.
/// - Valid URL syntax with a non-empty host.
/// - No embedded userinfo (`username`/`password`).
/// - `wss://` scheme for all public/non-loopback hosts.
/// - `ws://` scheme permitted ONLY for local loopback hosts (`localhost`, `127.0.0.1`, `[::1]`).
pub fn validate_relay_url(raw: &str) -> CoreResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CoreError::InvalidInput(
            "Relay URL cannot be empty".to_string(),
        ));
    }
    if trimmed.len() > MAX_RELAY_URL_LEN {
        return Err(CoreError::InvalidInput(format!(
            "Relay URL exceeds maximum length of {MAX_RELAY_URL_LEN} characters"
        )));
    }

    let parsed = url::Url::parse(trimmed)
        .map_err(|e| CoreError::InvalidInput(format!("Invalid relay URL: {e}")))?;

    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(CoreError::InvalidInput(
            "Relay URL must not contain embedded credentials".to_string(),
        ));
    }

    let host = parsed.host().ok_or_else(|| {
        CoreError::InvalidInput("Relay URL must include a valid host".to_string())
    })?;
    if parsed.host_str().is_none_or(|h| h.is_empty()) {
        return Err(CoreError::InvalidInput(
            "Relay URL must include a valid host".to_string(),
        ));
    }

    match parsed.scheme() {
        "wss" => Ok(trimmed.to_string()),
        "ws" => {
            let is_loopback = match host {
                url::Host::Domain(d) => d.eq_ignore_ascii_case("localhost"),
                url::Host::Ipv4(ip) => ip.is_loopback(),
                url::Host::Ipv6(ip) => ip.is_loopback(),
            };
            if is_loopback {
                Ok(trimmed.to_string())
            } else {
                Err(CoreError::InvalidInput(
                    "Insecure ws:// relay URL is only allowed for loopback hosts (localhost, 127.0.0.1, [::1]); use wss:// for public relays".to_string(),
                ))
            }
        }
        _ => Err(CoreError::InvalidInput(
            "Relay URL must use wss:// (or ws:// for localhost only)".to_string(),
        )),
    }
}

/// Normalizes user input (`bc-ab12`, `BCAB12`, `BC-AB12`) to `BC-XXXX`.
pub fn normalize_room_code(input: &str) -> Option<String> {
    let cleaned: String = input
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let rest = cleaned.strip_prefix("BC").unwrap_or(&cleaned);
    if rest.len() == 4 {
        Some(format!("BC-{rest}"))
    } else {
        None
    }
}

/// Returns `true` if `current_ms` deviates from `target_ms` beyond the drift threshold.
pub fn needs_seek_correction(current_ms: u64, target_ms: u64) -> bool {
    current_ms.abs_diff(target_ms) > DRIFT_THRESHOLD_MS
}

fn is_playing(state: &PlaybackState) -> bool {
    matches!(
        state.status,
        PlaybackStatus::Playing | PlaybackStatus::Buffering
    )
}

fn upcoming_queue(engine: &PlayerEngine) -> Vec<Track> {
    let q = engine.queue_snapshot();
    let start = q.current_index.map(|i| i + 1).unwrap_or(0);
    q.tracks
        .into_iter()
        .skip(start)
        .take(MAX_SYNC_QUEUE)
        .collect()
}

fn queue_key(tracks: &[Track]) -> Vec<String> {
    tracks.iter().map(|t| t.video_id.clone()).collect()
}

struct Ctx {
    engine: Arc<PlayerEngine>,
    state: Arc<RwLock<ListenTogetherState>>,
}

impl Ctx {
    fn set_state(&self, next: ListenTogetherState) {
        {
            let mut guard = self.state.write().unwrap_or_else(|e| e.into_inner());
            if *guard == next {
                return;
            }
            *guard = next.clone();
        }
        self.engine
            .publish_event(EngineEvent::ListenTogetherChanged(next));
    }

    fn update_participants(&self, count: u32) {
        let current = self.state.read().unwrap_or_else(|e| e.into_inner()).clone();
        let next = match current {
            ListenTogetherState::Hosting { room_code, .. } => {
                ListenTogetherState::Hosting { room_code, participants: count }
            }
            ListenTogetherState::Joined { room_code, host_name, .. } => {
                ListenTogetherState::Joined { room_code, host_name, participants: count }
            }
            _ => return,
        };
        self.set_state(next);
    }
}

#[derive(Clone)]
enum Role {
    Host,
    Guest { code: String },
}

enum ConnEnd {
    Dropped,
    Ended,
    Fatal(String),
}

type ApplyItem = (SyncEvent, u64, Instant);

struct Session {
    handle: tokio::task::JoinHandle<()>,
    leave: Arc<Notify>,
}

/// Owns the Listen Together session lifecycle on top of a `PlayerEngine`.
pub struct ListenTogetherManager {
    ctx: Arc<Ctx>,
    session: Mutex<Option<Session>>,
}

impl ListenTogetherManager {
    pub fn new(engine: Arc<PlayerEngine>) -> Self {
        Self {
            ctx: Arc::new(Ctx {
                engine,
                state: Arc::new(RwLock::new(ListenTogetherState::default())),
            }),
            session: Mutex::new(None),
        }
    }

    pub fn state(&self) -> ListenTogetherState {
        self.ctx
            .state
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Custom relay URL override (`None` = use the built-in default).
    pub fn custom_relay_url(&self) -> CoreResult<Option<String>> {
        self.ctx.engine.db.get_listen_together_relay_url()
    }

    /// Effective relay URL (custom override or [`DEFAULT_LISTEN_TOGETHER_RELAY_URL`]).
    pub fn effective_relay_url(&self) -> CoreResult<String> {
        Ok(self
            .custom_relay_url()?
            .unwrap_or_else(|| DEFAULT_LISTEN_TOGETHER_RELAY_URL.to_string()))
    }

    /// Saves (or clears with `None`/blank) the custom relay URL after validating its scheme and host.
    pub fn update_relay_url(&self, url: Option<String>) -> CoreResult<Option<String>> {
        let cleaned = match url.map(|u| u.trim().to_string()).filter(|u| !u.is_empty()) {
            Some(u) => Some(validate_relay_url(&u)?),
            None => None,
        };
        self.ctx
            .engine
            .db
            .set_listen_together_relay_url(cleaned.as_deref())?;
        Ok(cleaned)
    }

    /// Creates a room as host and waits until the relay confirms the room code.
    pub async fn create_room(&self, display_name: Option<String>) -> CoreResult<ListenTogetherState> {
        self.start(Role::Host, display_name).await
    }

    /// Joins an existing room by code (`BC-XXXX`).
    pub async fn join_room(
        &self,
        code: &str,
        display_name: Option<String>,
    ) -> CoreResult<ListenTogetherState> {
        let code = normalize_room_code(code).ok_or_else(|| {
            CoreError::InvalidInput("Room code must look like BC-XXXX".to_string())
        })?;
        self.start(Role::Guest { code }, display_name).await
    }

    /// Leaves the current room / stops hosting.
    pub fn leave_room(&self) -> ListenTogetherState {
        self.stop_session();
        self.ctx.set_state(ListenTogetherState::default());
        self.state()
    }

    fn stop_session(&self) {
        let prev = self.session.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(sess) = prev {
            sess.leave.notify_one();
            // Give the task a moment to say goodbye, then hard-abort.
            let handle = sess.handle;
            match tokio::runtime::Handle::try_current() {
                Ok(rt) => {
                    rt.spawn(async move {
                        tokio::time::sleep(Duration::from_millis(500)).await;
                        handle.abort();
                    });
                }
                Err(_) => {
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(500));
                        handle.abort();
                    });
                }
            }
        }
    }

    async fn start(&self, role: Role, name: Option<String>) -> CoreResult<ListenTogetherState> {
        let url = validate_relay_url(&self.effective_relay_url()?)?;
        self.stop_session();
        let name = name
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "BitChord".to_string());
        self.ctx.set_state(ListenTogetherState::Connecting);

        let leave = Arc::new(Notify::new());
        let ctx = Arc::clone(&self.ctx);
        let leave_task = Arc::clone(&leave);
        let handle = tokio::spawn(async move {
            session_main(ctx, role, url, name, leave_task).await;
        });
        *self.session.lock().unwrap_or_else(|e| e.into_inner()) = Some(Session { handle, leave });

        let deadline = Instant::now() + CONNECT_TIMEOUT + Duration::from_secs(3);
        loop {
            match self.state() {
                ListenTogetherState::Connecting => {}
                ListenTogetherState::Disconnected { error } => {
                    return Err(CoreError::InvalidInput(
                        error.unwrap_or_else(|| "Listen Together connection closed".to_string()),
                    ));
                }
                s => return Ok(s),
            }
            if Instant::now() > deadline {
                self.leave_room();
                return Err(CoreError::InvalidInput(
                    "Timed out connecting to the Listen Together relay".to_string(),
                ));
            }
            tokio::time::sleep(Duration::from_millis(80)).await;
        }
    }
}

async fn send_json<S>(sink: &mut S, value: Value) -> bool
where
    S: Sink<Message> + Unpin,
{
    sink.send(Message::Text(value.to_string())).await.is_ok()
}

async fn session_main(
    ctx: Arc<Ctx>,
    role: Role,
    url: String,
    name: String,
    leave: Arc<Notify>,
) {
    let (apply_tx, apply_rx) = mpsc::unbounded_channel::<ApplyItem>();
    let worker = if matches!(role, Role::Guest { .. }) {
        Some(tokio::spawn(apply_worker(Arc::clone(&ctx.engine), apply_rx)))
    } else {
        None
    };

    let mut room_code: Option<String> = match &role {
        Role::Guest { code } => Some(code.clone()),
        Role::Host => None,
    };
    let mut host_token: Option<String> = None;
    let mut attempt: u32 = 0;
    let mut ever_registered = false;

    let final_state = loop {
        let connect = tokio::time::timeout(
            CONNECT_TIMEOUT,
            async {
                use tokio_tungstenite::tungstenite::client::IntoClientRequest;
                let mut request = url
                    .as_str()
                    .into_client_request()
                    .map_err(|e| tokio_tungstenite::tungstenite::Error::Url(
                        tokio_tungstenite::tungstenite::error::UrlError::UnableToConnect(e.to_string()),
                    ))?;
                request.headers_mut().insert(
                    "Origin",
                    tokio_tungstenite::tungstenite::http::HeaderValue::from_static(LISTEN_TOGETHER_ORIGIN),
                );
                tokio_tungstenite::connect_async(request).await
            },
        )
        .await;
        let mut failure: Option<String> = None;
        match connect {
            Ok(Ok((ws, _))) => {
                match run_connection(
                    &ctx,
                    &role,
                    &mut room_code,
                    &mut host_token,
                    &name,
                    ws,
                    &apply_tx,
                    &leave,
                    &mut ever_registered,
                )
                .await
                {
                    ConnEnd::Ended => break ListenTogetherState::default(),
                    ConnEnd::Fatal(msg) => {
                        break ListenTogetherState::Disconnected { error: Some(msg) }
                    }
                    ConnEnd::Dropped => {
                        if ever_registered {
                            attempt = 0;
                        }
                    }
                }
            }
            Ok(Err(err)) => failure = Some(err.to_string()),
            Err(_) => failure = Some("connection timed out".to_string()),
        }
        if let Some(msg) = failure {
            if !ever_registered {
                break ListenTogetherState::Disconnected {
                    error: Some(format!("Could not reach relay server: {msg}")),
                };
            }
        }
        attempt += 1;
        if attempt > MAX_RECONNECT_ATTEMPTS {
            break ListenTogetherState::Disconnected {
                error: Some("Connection to relay lost".to_string()),
            };
        }
        ctx.set_state(ListenTogetherState::Connecting);
        let backoff = Duration::from_secs((1u64 << attempt.min(4)).min(10));
        tokio::select! {
            _ = tokio::time::sleep(backoff) => {}
            _ = leave.notified() => break ListenTogetherState::default(),
        }
    };

    if let Some(w) = worker {
        w.abort();
    }
    ctx.set_state(final_state);
}

#[allow(clippy::too_many_arguments)]
async fn run_connection(
    ctx: &Arc<Ctx>,
    role: &Role,
    room_code: &mut Option<String>,
    host_token: &mut Option<String>,
    name: &str,
    ws: tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    apply_tx: &mpsc::UnboundedSender<ApplyItem>,
    leave: &Arc<Notify>,
    ever_registered: &mut bool,
) -> ConnEnd {
    let (mut sink, mut stream) = ws.split();
    let is_host = matches!(role, Role::Host);

    let hello = if is_host {
        build_create_payload(name, room_code.as_deref(), host_token.as_deref())
    } else {
        json!({"type": "join", "name": name, "room": room_code})
    };
    if !send_json(&mut sink, hello).await {
        return ConnEnd::Dropped;
    }

    let mut events = ctx.engine.subscribe();
    let mut ticker = tokio::time::interval(HEARTBEAT_INTERVAL);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut registered = false;
    // Host bookkeeping for status/seek detection.
    let mut last_status_playing: Option<bool> = None;
    let mut last_pos: Option<(u64, Instant, bool)> = None;
    let mut last_queue_key: Vec<String> = Vec::new();

    loop {
        tokio::select! {
            _ = leave.notified() => {
                let _ = send_json(&mut sink, json!({"type": "leave"})).await;
                let _ = sink.close().await;
                return ConnEnd::Ended;
            }
            _ = ticker.tick() => {
                let ok = if is_host && registered {
                    let st = ctx.engine.playback_state();
                    if let Some(track) = st.current_track.clone() {
                        let playing = is_playing(&st);
                        last_pos = Some((st.position_ms, Instant::now(), playing));
                        send_sync(&mut sink, &SyncEvent::Heartbeat {
                            position_ms: st.position_ms,
                            playing,
                            track: Some(track),
                        }).await
                    } else {
                        send_json(&mut sink, json!({"type": "ping"})).await
                    }
                } else {
                    send_json(&mut sink, json!({"type": "ping"})).await
                };
                if !ok {
                    return ConnEnd::Dropped;
                }
            }
            ev = events.recv(), if is_host && registered => {
                let outgoing = match ev {
                    Ok(EngineEvent::TrackChanged(Some(track))) => {
                        let st = ctx.engine.playback_state();
                        let playing = is_playing(&st);
                        last_status_playing = Some(playing);
                        last_pos = Some((st.position_ms, Instant::now(), playing));
                        vec![SyncEvent::TrackChanged { track, position_ms: st.position_ms, playing }]
                    }
                    Ok(EngineEvent::StateChanged(st)) if st.current_track.is_some() => {
                        let playing = matches!(st.status, PlaybackStatus::Playing);
                        let paused = matches!(st.status, PlaybackStatus::Paused);
                        let mut out = Vec::new();
                        if (playing || paused) && last_status_playing != Some(playing) {
                            last_status_playing = Some(playing);
                            out.push(if playing {
                                SyncEvent::Play { position_ms: st.position_ms }
                            } else {
                                SyncEvent::Pause { position_ms: st.position_ms }
                            });
                        } else if let Some((pos, at, was_playing)) = last_pos {
                            let expected = pos + if was_playing { at.elapsed().as_millis() as u64 } else { 0 };
                            if needs_seek_correction(st.position_ms, expected) {
                                out.push(SyncEvent::Seek {
                                    position_ms: st.position_ms,
                                    playing: is_playing(&st),
                                });
                            }
                        }
                        if !out.is_empty() {
                            last_pos = Some((st.position_ms, Instant::now(), is_playing(&st)));
                        }
                        out
                    }
                    Ok(EngineEvent::QueueChanged(q)) => {
                        let start = q.current_index.map(|i| i + 1).unwrap_or(0);
                        let tracks: Vec<Track> =
                            q.tracks.into_iter().skip(start).take(MAX_SYNC_QUEUE).collect();
                        let key = queue_key(&tracks);
                        if key == last_queue_key {
                            Vec::new()
                        } else {
                            last_queue_key = key;
                            vec![SyncEvent::QueueChanged { tracks }]
                        }
                    }
                    Ok(_) => Vec::new(),
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => Vec::new(),
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                        return ConnEnd::Ended;
                    }
                };
                for e in outgoing {
                    if !send_sync(&mut sink, &e).await {
                        return ConnEnd::Dropped;
                    }
                }
            }
            msg = stream.next() => {
                let Some(Ok(msg)) = msg else { return ConnEnd::Dropped; };
                let text = match msg {
                    Message::Text(t) => t,
                    Message::Close(_) => return ConnEnd::Dropped,
                    _ => continue,
                };
                let Ok(v) = serde_json::from_str::<Value>(&text) else { continue; };
                let participants = v.get("participants").and_then(Value::as_u64).map(|n| n as u32);
                match v.get("type").and_then(Value::as_str).unwrap_or("") {
                    "created" => {
                        let code = v.get("room").and_then(Value::as_str).unwrap_or_default().to_string();
                        *room_code = Some(code.clone());
                        if let Some(token) = v
                            .get("hostToken")
                            .and_then(Value::as_str)
                            .filter(|t| !t.is_empty())
                        {
                            *host_token = Some(token.to_string());
                        }
                        registered = true;
                        *ever_registered = true;
                        ctx.set_state(ListenTogetherState::Hosting {
                            room_code: code,
                            participants: participants.unwrap_or(1),
                        });
                        // Push a full snapshot so (re)joining guests are immediately in sync.
                        let st = ctx.engine.playback_state();
                        if let Some(track) = st.current_track.clone() {
                            let playing = is_playing(&st);
                            last_status_playing = Some(playing);
                            last_pos = Some((st.position_ms, Instant::now(), playing));
                            if !send_sync(&mut sink, &SyncEvent::TrackChanged {
                                track, position_ms: st.position_ms, playing,
                            }).await {
                                return ConnEnd::Dropped;
                            }
                        }
                        let tracks = upcoming_queue(&ctx.engine);
                        last_queue_key = queue_key(&tracks);
                        if !tracks.is_empty()
                            && !send_sync(&mut sink, &SyncEvent::QueueChanged { tracks }).await
                        {
                            return ConnEnd::Dropped;
                        }
                    }
                    "joined" => {
                        let code = v.get("room").and_then(Value::as_str).unwrap_or_default().to_string();
                        let host_name = v.get("hostName").and_then(Value::as_str).unwrap_or("Host").to_string();
                        *room_code = Some(code.clone());
                        registered = true;
                        *ever_registered = true;
                        ctx.set_state(ListenTogetherState::Joined {
                            room_code: code,
                            host_name,
                            participants: participants.unwrap_or(2),
                        });
                        if let Some(list) = v.get("snapshot").and_then(Value::as_array) {
                            for item in list {
                                queue_apply(apply_tx, item);
                            }
                        }
                    }
                    "event" => {
                        if !is_host {
                            if let Some(item) = v.get("event") {
                                queue_apply(apply_tx, item);
                            }
                        }
                    }
                    "participants" => {
                        if let Some(n) = participants {
                            ctx.update_participants(n);
                        }
                    }
                    "closed" => return ConnEnd::Fatal(if is_host {
                        "Room closed".to_string()
                    } else {
                        "The host ended the session".to_string()
                    }),
                    "error" => {
                        let message = v.get("message").and_then(Value::as_str).unwrap_or("Relay error").to_string();
                        return ConnEnd::Fatal(message);
                    }
                    _ => {}
                }
            }
        }
    }
}

fn build_create_payload(
    name: &str,
    room_code: Option<&str>,
    host_token: Option<&str>,
) -> Value {
    let mut payload = json!({"type": "create", "name": name, "room": room_code});
    if let Some(token) = host_token {
        payload["hostToken"] = json!(token);
    }
    payload
}

async fn send_sync<S>(sink: &mut S, event: &SyncEvent) -> bool
where
    S: Sink<Message> + Unpin,
{
    match serde_json::to_value(event) {
        Ok(v) => send_json(sink, json!({"type": "sync", "event": v})).await,
        Err(_) => true,
    }
}

fn queue_apply(tx: &mpsc::UnboundedSender<ApplyItem>, item: &Value) {
    let age = item.get("ageMs").and_then(Value::as_u64).unwrap_or(0);
    if let Ok(ev) = serde_json::from_value::<SyncEvent>(item.clone()) {
        let _ = tx.send((ev, age, Instant::now()));
    }
}

fn is_track_synced(
    current_video_id: Option<&str>,
    host_video_id: &str,
    synced_pair: Option<&(String, String)>,
) -> bool {
    let Some(cur) = current_video_id else {
        return false;
    };
    if cur == host_video_id {
        return true;
    }
    synced_pair.is_some_and(|(host_id, actual_id)| host_id == host_video_id && actual_id == cur)
}

async fn ensure_track_loaded(
    engine: &PlayerEngine,
    track: &Track,
    last_queue: &[Track],
    applied_queue_key: &mut Vec<String>,
    synced_pair: &mut Option<(String, String)>,
    last_retry_at: &mut Option<Instant>,
    enforce_cooldown: bool,
) -> bool {
    let current_id = engine
        .playback_state()
        .current_track
        .map(|t| t.video_id);
    if is_track_synced(current_id.as_deref(), &track.video_id, synced_pair.as_ref()) {
        return true;
    }
    if enforce_cooldown && last_retry_at.is_some_and(|at| at.elapsed() < RETRY_COOLDOWN) {
        return false;
    }
    *last_retry_at = Some(Instant::now());
    match engine.play_track(track.clone(), true).await {
        Ok(_) => {
            let actual_id = engine
                .playback_state()
                .current_track
                .map(|t| t.video_id)
                .unwrap_or_else(|| track.video_id.clone());
            *synced_pair = Some((track.video_id.clone(), actual_id));
            applied_queue_key.clear();
            apply_queue(engine, last_queue, applied_queue_key);
            true
        }
        Err(err) => {
            tracing::warn!(%err, video_id = %track.video_id, "Listen Together: failed to load host track");
            let mut state = engine.playback_state();
            if state.current_track.is_none() {
                state.current_track = Some(track.clone());
                if state.duration_ms == 0 {
                    state.duration_ms = track.duration_ms.unwrap_or(0);
                }
            }
            engine.publish_event(EngineEvent::PlaybackError {
                message: format!("Listen Together: failed to load host track: {err}"),
                state,
            });
            false
        }
    }
}

async fn apply_worker(engine: Arc<PlayerEngine>, mut rx: mpsc::UnboundedReceiver<ApplyItem>) {
    let mut last_queue: Vec<Track> = Vec::new();
    let mut applied_queue_key: Vec<String> = Vec::new();
    let mut pending_track: Option<(Track, u64, bool)> = None;
    let mut synced_pair: Option<(String, String)> = None;
    let mut last_retry_at: Option<Instant> = None;

    while let Some((event, age_ms, received)) = rx.recv().await {
        match event {
            SyncEvent::TrackChanged { track, position_ms, playing } => {
                let is_new = pending_track
                    .as_ref()
                    .map(|(t, _, _)| t.video_id.as_str())
                    != Some(track.video_id.as_str());
                if is_new {
                    last_retry_at = None;
                }
                pending_track = Some((track.clone(), position_ms, playing));
                if !ensure_track_loaded(
                    &engine,
                    &track,
                    &last_queue,
                    &mut applied_queue_key,
                    &mut synced_pair,
                    &mut last_retry_at,
                    false,
                )
                .await
                {
                    continue;
                }
                apply_queue(&engine, &last_queue, &mut applied_queue_key);
                sync_playback(&engine, position_ms, playing, age_ms, received);
            }
            SyncEvent::Play { position_ms } => {
                if let Some((_, pos, is_playing)) = pending_track.as_mut() {
                    *pos = position_ms;
                    *is_playing = true;
                }
                if let Some((ref track, _, _)) = pending_track {
                    if !ensure_track_loaded(
                        &engine,
                        track,
                        &last_queue,
                        &mut applied_queue_key,
                        &mut synced_pair,
                        &mut last_retry_at,
                        true,
                    )
                    .await
                    {
                        continue;
                    }
                }
                sync_playback(&engine, position_ms, true, age_ms, received);
            }
            SyncEvent::Pause { position_ms } => {
                if let Some((_, pos, is_playing)) = pending_track.as_mut() {
                    *pos = position_ms;
                    *is_playing = false;
                }
                sync_playback(&engine, position_ms, false, age_ms, received);
            }
            SyncEvent::Seek { position_ms, playing } => {
                if let Some((_, pos, is_playing)) = pending_track.as_mut() {
                    *pos = position_ms;
                    *is_playing = playing;
                }
                if let Some((ref track, _, _)) = pending_track {
                    if !ensure_track_loaded(
                        &engine,
                        track,
                        &last_queue,
                        &mut applied_queue_key,
                        &mut synced_pair,
                        &mut last_retry_at,
                        true,
                    )
                    .await
                    {
                        continue;
                    }
                }
                sync_playback(&engine, position_ms, playing, age_ms, received);
            }
            SyncEvent::Heartbeat { position_ms, playing, track } => {
                let mut enforce_cooldown = true;
                if let Some(host_track) = track {
                    let is_new = pending_track
                        .as_ref()
                        .map(|(t, _, _)| t.video_id.as_str())
                        != Some(host_track.video_id.as_str());
                    if is_new {
                        last_retry_at = None;
                        enforce_cooldown = false;
                    }
                    pending_track = Some((host_track, position_ms, playing));
                } else if let Some((_, pos, is_playing)) = pending_track.as_mut() {
                    *pos = position_ms;
                    *is_playing = playing;
                }
                if let Some((ref track, _, _)) = pending_track {
                    if !ensure_track_loaded(
                        &engine,
                        track,
                        &last_queue,
                        &mut applied_queue_key,
                        &mut synced_pair,
                        &mut last_retry_at,
                        enforce_cooldown,
                    )
                    .await
                    {
                        continue;
                    }
                }
                sync_playback(&engine, position_ms, playing, age_ms, received);
            }
            SyncEvent::QueueChanged { tracks } => {
                last_queue = tracks;
                apply_queue(&engine, &last_queue, &mut applied_queue_key);
            }
        }
    }
}

fn apply_queue(engine: &PlayerEngine, tracks: &[Track], applied_key: &mut Vec<String>) {
    let key = queue_key(tracks);
    if key == *applied_key {
        return;
    }
    engine.clear_user_queue();
    for t in tracks {
        engine.add_to_queue(t.clone());
    }
    *applied_key = key;
}

/// Aligns play/pause and corrects position only when drift exceeds the threshold.
fn sync_playback(
    engine: &PlayerEngine,
    host_position_ms: u64,
    host_playing: bool,
    age_ms: u64,
    received: Instant,
) {
    let state = engine.playback_state();
    if state.current_track.is_none() {
        return;
    }
    let target = host_position_ms
        + if host_playing {
            age_ms + received.elapsed().as_millis() as u64
        } else {
            0
        };
    if needs_seek_correction(state.position_ms, target) {
        let target = if state.duration_ms > 0 {
            target.min(state.duration_ms.saturating_sub(250))
        } else {
            target
        };
        if let Err(err) = engine.seek_to(target) {
            tracing::debug!(%err, "Listen Together drift seek failed");
        }
    }
    let currently_playing = matches!(state.status, PlaybackStatus::Playing);
    if host_playing && matches!(state.status, PlaybackStatus::Paused) {
        engine.play();
    } else if !host_playing && currently_playing {
        engine.pause();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_room_code_normalization() {
        assert_eq!(normalize_room_code("bc-ab12").as_deref(), Some("BC-AB12"));
        assert_eq!(normalize_room_code(" BCAB12 ").as_deref(), Some("BC-AB12"));
        assert_eq!(normalize_room_code("ab12").as_deref(), Some("BC-AB12"));
        assert!(normalize_room_code("BC-12").is_none());
        assert!(normalize_room_code("").is_none());
    }

    #[test]
    fn test_drift_threshold() {
        assert!(!needs_seek_correction(10_000, 10_000));
        assert!(!needs_seek_correction(10_000, 11_200));
        assert!(!needs_seek_correction(11_200, 10_000));
        assert!(needs_seek_correction(10_000, 11_201));
        assert!(needs_seek_correction(12_000, 10_000));
        assert!(!needs_seek_correction(0, DRIFT_THRESHOLD_MS));
        assert!(needs_seek_correction(0, DRIFT_THRESHOLD_MS + 1));
    }

    #[test]
    fn test_heartbeat_serialization_with_and_without_track() {
        let sample_track = Track {
            video_id: "dQw4w9WgXcQ".into(),
            title: "Never Gonna Give You Up".into(),
            artist: "Rick Astley".into(),
            artists: Vec::new(),
            album_id: None,
            album_name: Some("Whenever You Need Somebody".into()),
            duration_ms: Some(213_000),
            thumbnail_url: None,
            is_video: false,
            is_explicit: None,
            queue_tier: crate::models::QueueTier::Context,
            queue_entry_id: None,
            playback_source: None,
        };

        // Heartbeat with track: Some(...)
        let with_track = SyncEvent::Heartbeat {
            position_ms: 42_500,
            playing: true,
            track: Some(sample_track.clone()),
        };
        let v_with = serde_json::to_value(&with_track).unwrap();
        assert_eq!(v_with["kind"], "heartbeat");
        assert_eq!(v_with["positionMs"], 42_500);
        assert_eq!(v_with["playing"], true);
        assert_eq!(v_with["track"]["videoId"], "dQw4w9WgXcQ");
        let back_with: SyncEvent = serde_json::from_value(v_with).unwrap();
        assert_eq!(back_with, with_track);

        // Heartbeat with track: None omits the `track` field in JSON
        let without_track = SyncEvent::Heartbeat {
            position_ms: 15_000,
            playing: false,
            track: None,
        };
        let v_without = serde_json::to_value(&without_track).unwrap();
        assert_eq!(v_without["kind"], "heartbeat");
        assert_eq!(v_without["positionMs"], 15_000);
        assert_eq!(v_without["playing"], false);
        assert!(v_without.get("track").is_none());
        let back_without: SyncEvent = serde_json::from_value(v_without).unwrap();
        assert_eq!(back_without, without_track);

        // Backward compatibility: legacy Heartbeat payload without `track` field
        let legacy_json = json!({
            "kind": "heartbeat",
            "positionMs": 9_000,
            "playing": true
        });
        let parsed_legacy: SyncEvent = serde_json::from_value(legacy_json).unwrap();
        assert_eq!(
            parsed_legacy,
            SyncEvent::Heartbeat {
                position_ms: 9_000,
                playing: true,
                track: None,
            }
        );
    }

    #[test]
    fn test_state_and_event_serialization() {
        let s = ListenTogetherState::Hosting { room_code: "BC-ABCD".into(), participants: 2 };
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["status"], "hosting");
        assert_eq!(v["roomCode"], "BC-ABCD");
        let ev = SyncEvent::Seek { position_ms: 5, playing: true };
        let v = serde_json::to_value(&ev).unwrap();
        assert_eq!(v["kind"], "seek");
        assert_eq!(v["positionMs"], 5);
        let back: SyncEvent = serde_json::from_value(v).unwrap();
        assert_eq!(back, ev);
    }

    #[test]
    fn test_relay_url_default_and_override() {
        let engine = Arc::new(PlayerEngine::new_in_memory().unwrap());
        let mgr = ListenTogetherManager::new(engine);
        assert_eq!(mgr.effective_relay_url().unwrap(), DEFAULT_LISTEN_TOGETHER_RELAY_URL);
        assert!(mgr.update_relay_url(Some("http://bad".into())).is_err());
        assert!(mgr.update_relay_url(Some("ws://".into())).is_err());
        assert!(mgr.update_relay_url(Some("wss://:8080/ws".into())).is_err());
        assert!(mgr.update_relay_url(Some("ws://not a host/ws".into())).is_err());
        mgr.update_relay_url(Some(" wss://my.host/ws ".into())).unwrap();
        assert_eq!(mgr.effective_relay_url().unwrap(), "wss://my.host/ws");
        mgr.update_relay_url(None).unwrap();
        assert_eq!(mgr.effective_relay_url().unwrap(), DEFAULT_LISTEN_TOGETHER_RELAY_URL);
    }

    #[test]
    fn test_leave_room_without_tokio_runtime_does_not_panic() {
        let engine = Arc::new(PlayerEngine::new_in_memory().unwrap());
        let mgr = Arc::new(ListenTogetherManager::new(engine));

        let rt = tokio::runtime::Runtime::new().unwrap();
        let leave = Arc::new(Notify::new());
        let leave_task = Arc::clone(&leave);
        let handle = rt.spawn(async move {
            leave_task.notified().await;
            tokio::time::sleep(Duration::from_secs(10)).await;
        });
        *mgr.session.lock().unwrap() = Some(Session { handle, leave });

        let mgr_clone = Arc::clone(&mgr);
        let state = std::thread::spawn(move || mgr_clone.leave_room())
            .join()
            .expect("leave_room should not panic outside a Tokio runtime");

        assert_eq!(state, ListenTogetherState::default());
        assert!(mgr.session.lock().unwrap().is_none());
        rt.shutdown_background();
    }

    #[test]
    fn test_build_create_payload_includes_host_token_on_reconnect() {
        let initial = build_create_payload("Alice", None, None);
        assert_eq!(initial["type"], "create");
        assert_eq!(initial["name"], "Alice");
        assert!(initial["room"].is_null());
        assert!(initial.get("hostToken").is_none());

        let reconnect = build_create_payload("Alice", Some("BC-ABCD"), Some("0123456789abcdef0123456789abcdef"));
        assert_eq!(reconnect["type"], "create");
        assert_eq!(reconnect["room"], "BC-ABCD");
        assert_eq!(reconnect["hostToken"], "0123456789abcdef0123456789abcdef");
    }

    #[test]
    fn test_validate_relay_url_enforces_wss_for_public_and_allows_loopback_ws() {
        // Public wss:// relay accepted
        assert_eq!(
            validate_relay_url("wss://relay.alfath.work/ws").unwrap(),
            "wss://relay.alfath.work/ws"
        );
        // Loopback ws:// relays accepted for local testing
        assert_eq!(
            validate_relay_url("ws://localhost:8787/ws").unwrap(),
            "ws://localhost:8787/ws"
        );
        assert_eq!(
            validate_relay_url("ws://127.0.0.1:8787/ws").unwrap(),
            "ws://127.0.0.1:8787/ws"
        );
        assert_eq!(
            validate_relay_url("ws://[::1]:8787/ws").unwrap(),
            "ws://[::1]:8787/ws"
        );

        // Public/non-loopback ws:// relay rejected
        assert!(validate_relay_url("ws://relay.alfath.work/ws").is_err());
        assert!(validate_relay_url("ws://192.168.1.50:8787/ws").is_err());

        // Embedded userinfo credentials rejected
        assert!(validate_relay_url("wss://user:secret@relay.alfath.work/ws").is_err());
        assert!(validate_relay_url("wss://user@relay.alfath.work/ws").is_err());

        // Overlong URL (> 512 chars) rejected
        let long_path = "a".repeat(MAX_RELAY_URL_LEN);
        let overlong = format!("wss://relay.alfath.work/{long_path}");
        assert!(overlong.len() > MAX_RELAY_URL_LEN);
        assert!(validate_relay_url(&overlong).is_err());
    }
}