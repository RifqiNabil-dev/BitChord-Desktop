This file is a merged representation of a subset of the codebase, containing specifically included files and files not matching ignore patterns, combined into a single document by Repomix.

<file_summary>
This section contains a summary of this file.

<purpose>
This file contains a packed representation of a subset of the repository's contents that is considered the most important context.
It is designed to be easily consumable by AI systems for analysis, code review,
or other automated processes.
</purpose>

<file_format>
The content is organized as follows:
1. This summary section
2. Repository information
3. Directory structure
4. Repository files (if enabled)
5. Multiple file entries, each consisting of:
  - File path as an attribute
  - Full contents of the file
</file_format>

<usage_guidelines>
- This file should be treated as read-only. Any changes should be made to the
  original repository files, not this packed version.
- When processing this file, use the file path to distinguish
  between different files in the repository.
- Be aware that this file may contain sensitive information. Handle it with
  the same level of security as you would the original repository.
</usage_guidelines>

<notes>
- Some files may have been excluded based on .gitignore rules and Repomix's configuration
- Binary files are not included in this packed representation. Please refer to the Repository Structure section for a complete list of file paths, including binary files
- Only files matching these patterns are included: src-tauri/**, relay-server/**
- Files matching these patterns are excluded: .env, .env.*, **/.env, **/.env.*, target/**, **/target/**, reference/**, Cargo.lock, **/Cargo.lock, LICENSE, *.db, *.db-wal, *.db-shm, bitchord-snapshot.md, snapshot-*.md, src-tauri/gen/**, src-tauri/icons/**, src-tauri/target/**, relay-server/target/**
- Files matching default ignore patterns are excluded
- Files are sorted by Git change count (files with more changes are at the bottom)
</notes>

</file_summary>

<directory_structure>
relay-server/
  src/
    main.rs
  .dockerignore
  Cargo.toml
  docker-compose.yml
  Dockerfile
  README.md
src-tauri/
  capabilities/
    default.json
  src/
    commands.rs
    lib.rs
    main.rs
    smtc.rs
    state.rs
    updater.rs
    webview_solver.rs
  build.rs
  Cargo.toml
  nsis-hooks.nsh
  tauri.conf.json
</directory_structure>

<files>
This section contains the contents of the repository's files.

<file path="relay-server/src/main.rs">
//! BitChord Listen Together relay: in-memory rooms (`BC-XXXX`) over WebSocket.
//!
//! Endpoints: `GET /ws` (WebSocket), `GET /health`.
//! The relay never interprets playback semantics: it validates incoming payloads, stores the
//! latest track / queue / playback snapshot per room so late joiners synchronize immediately,
//! and fans events out with strict bounds on payload size, concurrency, rate, and idle lifetime.

use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::Router;
use futures_util::{SinkExt, StreamExt};
use rand::rngs::OsRng;
use rand::{Rng, RngCore};
use serde_json::{json, Value};
use tokio::sync::mpsc::{self, Sender};

const ROOM_ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";

/// Grace period for a disconnected host to reattach before the room closes.
const HOST_GRACE: Duration = Duration::from_secs(60);
/// Maximum idle time (no create/join/sync activity) before a room is reaped.
const ROOM_IDLE_TIMEOUT: Duration = Duration::from_secs(2 * 60 * 60);
const JANITOR_INTERVAL: Duration = Duration::from_secs(15);

/// Strict incoming WebSocket frame and message size limit (32 KB).
const MAX_WS_PAYLOAD_BYTES: usize = 32 * 1024;
/// Bounded outbound queue per client to prevent slow-consumer OOM.
const CLIENT_OUTBOUND_CAPACITY: usize = 64;

/// Capacity limits.
const MAX_PARTICIPANTS_PER_ROOM: usize = 32;
const MAX_ACTIVE_ROOMS: usize = 500;
const MAX_CONNS_PER_IP: usize = 16;
const MAX_TOTAL_CONNS: usize = 2048;

/// Rate limits.
const MAX_ROOMS_CREATED_PER_MIN_PER_IP: usize = 10;
const ROOM_CREATE_WINDOW: Duration = Duration::from_secs(60);
const MAX_MESSAGES_PER_WINDOW: usize = 60;
const MESSAGE_RATE_WINDOW: Duration = Duration::from_secs(10);

/// WebSocket heartbeat and timeout configuration.
const WS_PING_INTERVAL: Duration = Duration::from_secs(30);
const WS_READ_TIMEOUT: Duration = Duration::from_secs(90);
const WS_WRITE_TIMEOUT: Duration = Duration::from_secs(10);

/// Input validation limits.
const MAX_DISPLAY_NAME_CHARS: usize = 40;
const MAX_DISPLAY_NAME_RAW_BYTES: usize = 160;
const MAX_ROOM_CODE_INPUT_LEN: usize = 16;
const MAX_VIDEO_ID_LEN: usize = 64;
const MAX_TRACK_TEXT_LEN: usize = 256;
const MAX_TRACK_ID_FIELD_LEN: usize = 128;
const MAX_TRACK_URL_LEN: usize = 2048;
const MAX_TRACK_ARTISTS: usize = 32;
const MAX_QUEUE_TRACKS: usize = 50;
/// Maximum reasonable playback position or track duration (24 hours in ms).
const MAX_POSITION_MS: u64 = 24 * 60 * 60 * 1000;

const ALLOWED_TRACK_FIELDS: &[&str] = &[
    "videoId",
    "title",
    "artist",
    "artists",
    "albumId",
    "albumName",
    "durationMs",
    "thumbnailUrl",
    "artworkUrl",
    "isVideo",
    "isExplicit",
    "queueTier",
    "queueEntryId",
    "playbackSource",
];

enum Outbound {
    Text(String),
    Ping,
    Pong(Vec<u8>),
}

type Tx = Sender<Outbound>;

fn try_send_text(tx: &Tx, text: String) {
    let _ = tx.try_send(Outbound::Text(text));
}

struct Stamped {
    value: Value,
    at: Instant,
}

#[derive(Default)]
struct Snapshot {
    track: Option<Stamped>,
    queue: Option<Stamped>,
    playback: Option<Stamped>,
}

struct Room {
    host_id: Option<u64>,
    host_ip: IpAddr,
    host_token: String,
    host_name: String,
    host_tx: Option<Tx>,
    host_gone_at: Option<Instant>,
    last_activity: Instant,
    guests: HashMap<u64, (String, Tx)>,
    snapshot: Snapshot,
}

impl Room {
    fn participants(&self) -> usize {
        self.guests.len() + usize::from(self.host_tx.is_some())
    }

    fn is_empty(&self) -> bool {
        self.host_tx.is_none() && self.guests.is_empty()
    }

    fn broadcast(&self, msg: &Value, include_host: bool) {
        let text = msg.to_string();
        if include_host {
            if let Some(tx) = &self.host_tx {
                try_send_text(tx, text.clone());
            }
        }
        for (_, tx) in self.guests.values() {
            try_send_text(tx, text.clone());
        }
    }

    fn announce_participants(&self) {
        self.broadcast(
            &json!({"type": "participants", "participants": self.participants()}),
            true,
        );
    }
}

#[derive(Default)]
struct Rooms {
    map: HashMap<String, Room>,
}

#[derive(Default)]
struct ConnectionTracker {
    total: usize,
    per_ip: HashMap<IpAddr, usize>,
}

struct ConnectionGuard {
    tracker: Arc<Mutex<ConnectionTracker>>,
    ip: IpAddr,
}

impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        let mut guard = self.tracker.lock().unwrap_or_else(|e| e.into_inner());
        guard.total = guard.total.saturating_sub(1);
        if let Some(count) = guard.per_ip.get_mut(&self.ip) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                guard.per_ip.remove(&self.ip);
            }
        }
    }
}

#[derive(Default)]
struct RoomRateLimiter {
    per_ip: HashMap<IpAddr, VecDeque<Instant>>,
}

impl RoomRateLimiter {
    fn check_and_record(&mut self, ip: IpAddr, now: Instant) -> bool {
        let entries = self.per_ip.entry(ip).or_default();
        while let Some(&front) = entries.front() {
            if now.duration_since(front) >= ROOM_CREATE_WINDOW {
                entries.pop_front();
            } else {
                break;
            }
        }
        if entries.len() >= MAX_ROOMS_CREATED_PER_MIN_PER_IP {
            return false;
        }
        entries.push_back(now);
        true
    }

    fn prune(&mut self, now: Instant) {
        self.per_ip.retain(|_, entries| {
            while let Some(&front) = entries.front() {
                if now.duration_since(front) >= ROOM_CREATE_WINDOW {
                    entries.pop_front();
                } else {
                    break;
                }
            }
            !entries.is_empty()
        });
    }
}

/// Which TCP peers may supply `CF-Connecting-IP` / `True-Client-IP`.
#[derive(Clone, Debug, Default)]
struct ProxyTrust {
    /// Trust RFC1918 / IPv6 ULA peers (e.g. Docker bridge gateway). Loopback is always trusted.
    trust_private: bool,
    /// Explicit trusted proxy IPs.
    trusted_ips: Vec<IpAddr>,
}

fn is_private_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private(),
        IpAddr::V6(v6) => (v6.segments()[0] & 0xfe00) == 0xfc00,
    }
}

impl ProxyTrust {
    fn from_env() -> Self {
        let trust_private = std::env::var("TRUST_PRIVATE_PROXY")
            .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true"))
            .unwrap_or(false);
        let trusted_ips = std::env::var("TRUSTED_PROXY_IPS")
            .map(|raw| parse_trusted_proxy_ips(&raw))
            .unwrap_or_default();
        Self {
            trust_private,
            trusted_ips,
        }
    }

    fn is_trusted_peer(&self, ip: IpAddr) -> bool {
        ip.is_loopback()
            || self.trusted_ips.contains(&ip)
            || (self.trust_private && is_private_ip(ip))
    }
}

fn parse_trusted_proxy_ips(raw: &str) -> Vec<IpAddr> {
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter_map(|s| match s.parse::<IpAddr>() {
            Ok(ip) => Some(ip),
            Err(_) => {
                tracing::warn!(entry = s, "ignoring invalid TRUSTED_PROXY_IPS entry");
                None
            }
        })
        .collect()
}

#[derive(Clone)]
struct AppState {
    rooms: Arc<Mutex<Rooms>>,
    connections: Arc<Mutex<ConnectionTracker>>,
    room_rate_limiter: Arc<Mutex<RoomRateLimiter>>,
    next_id: Arc<AtomicU64>,
    allowed_origins: Arc<Vec<String>>,
    proxy_trust: Arc<ProxyTrust>,
}

impl AppState {
    #[cfg(test)]
    fn new() -> Self {
        Self::with_allowed_origins(Vec::new())
    }

    fn with_allowed_origins(allowed_origins: Vec<String>) -> Self {
        Self {
            rooms: Arc::new(Mutex::new(Rooms::default())),
            connections: Arc::new(Mutex::new(ConnectionTracker::default())),
            room_rate_limiter: Arc::new(Mutex::new(RoomRateLimiter::default())),
            next_id: Arc::new(AtomicU64::new(1)),
            allowed_origins: Arc::new(allowed_origins),
            proxy_trust: Arc::new(ProxyTrust::default()),
        }
    }

    fn with_proxy_trust(mut self, proxy_trust: ProxyTrust) -> Self {
        self.proxy_trust = Arc::new(proxy_trust);
        self
    }

    fn is_origin_allowed(&self, headers: &HeaderMap) -> bool {
        is_origin_allowed_for_list(&self.allowed_origins, headers)
    }

    fn try_acquire_connection(&self, ip: IpAddr) -> Option<ConnectionGuard> {
        let mut tracker = self.connections.lock().unwrap_or_else(|e| e.into_inner());
        if tracker.total >= MAX_TOTAL_CONNS {
            return None;
        }
        let current = tracker.per_ip.get(&ip).copied().unwrap_or(0);
        if current >= MAX_CONNS_PER_IP {
            return None;
        }
        tracker.total += 1;
        tracker.per_ip.insert(ip, current + 1);
        Some(ConnectionGuard {
            tracker: Arc::clone(&self.connections),
            ip,
        })
    }
}

/// Resolves the real client IP behind Cloudflare Tunnel (`CF-Connecting-IP`),
/// falling back to the TCP peer address if absent or invalid.
fn extract_client_ip(headers: &HeaderMap, peer: SocketAddr, trust: &ProxyTrust) -> IpAddr {
    // Only trust proxy headers when the TCP peer is a trusted proxy (loopback, listed IP,
    // or private network when `TRUST_PRIVATE_PROXY` is enabled).
    if !trust.is_trusted_peer(peer.ip()) {
        return peer.ip();
    }
    for name in ["cf-connecting-ip", "true-client-ip"] {
        if let Some(raw) = headers.get(name).and_then(|value| value.to_str().ok()) {
            if let Ok(ip) = raw.trim().parse::<IpAddr>() {
                return ip;
            }
        }
    }
    peer.ip()
}

fn parse_allowed_origins(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(|s| s.trim().trim_end_matches('/').to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

fn is_origin_allowed_for_list(allowed: &[String], headers: &HeaderMap) -> bool {
    if allowed.is_empty() {
        return true;
    }
    let Some(origin) = headers
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().trim_end_matches('/').to_ascii_lowercase())
        .filter(|s| !s.is_empty())
    else {
        return false;
    };

    let authority = origin.split_once("://").map(|(_, rest)| rest);
    let host_only = authority.map(|auth| {
        if auth.starts_with('[') {
            auth.split_once(']')
                .map(|(ipv6, _)| format!("{ipv6}]"))
                .unwrap_or_else(|| auth.to_string())
        } else {
            auth.split(':').next().unwrap_or(auth).to_string()
        }
    });

    allowed.iter().any(|entry| {
        if entry.contains("://") {
            entry == &origin
        } else {
            authority.is_some_and(|auth| auth == entry)
                || host_only.as_deref().is_some_and(|host| host == entry)
        }
    })
}

fn generate_host_token() -> String {
    use std::fmt::Write;
    let mut bytes = [0u8; 16];
    OsRng.fill_bytes(&mut bytes);
    let mut out = String::with_capacity(32);
    for b in bytes {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn generate_code(rooms: &Rooms) -> Option<String> {
    let mut rng = rand::thread_rng();
    for _ in 0..64 {
        let suffix: String = (0..4)
            .map(|_| ROOM_ALPHABET[rng.gen_range(0..ROOM_ALPHABET.len())] as char)
            .collect();
        let code = format!("BC-{suffix}");
        if !rooms.map.contains_key(&code) {
            return Some(code);
        }
    }
    None
}

fn normalize_code(input: &str) -> Option<String> {
    if input.len() > MAX_ROOM_CODE_INPUT_LEN {
        return None;
    }
    if !input
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c.is_ascii_whitespace())
    {
        return None;
    }
    let cleaned: String = input
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let rest = cleaned.strip_prefix("BC").unwrap_or(&cleaned);
    (rest.len() == 4).then(|| format!("BC-{rest}"))
}

fn validate_display_name(v: Option<&Value>) -> Result<String, &'static str> {
    let Some(val) = v else {
        return Ok("BitChord".to_string());
    };
    if val.is_null() {
        return Ok("BitChord".to_string());
    }
    let Some(raw) = val.as_str() else {
        return Err("Invalid display name");
    };
    if raw.len() > MAX_DISPLAY_NAME_RAW_BYTES {
        return Err("Display name too long");
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok("BitChord".to_string());
    }
    if trimmed.chars().any(char::is_control) {
        return Err("Invalid display name");
    }
    if trimmed.chars().count() > MAX_DISPLAY_NAME_CHARS {
        return Err("Display name too long");
    }
    Ok(trimmed.to_string())
}

fn validate_video_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_VIDEO_ID_LEN
        && id.bytes().all(|b| b.is_ascii_graphic())
}

fn validate_optional_track_text(track: &serde_json::Map<String, Value>, field: &str) -> bool {
    match track.get(field) {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => {
            s.chars().count() <= MAX_TRACK_TEXT_LEN && !s.chars().any(char::is_control)
        }
        Some(_) => false,
    }
}

fn validate_optional_id_text(track: &serde_json::Map<String, Value>, field: &str) -> bool {
    match track.get(field) {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => {
            s.chars().count() <= MAX_TRACK_ID_FIELD_LEN && !s.chars().any(char::is_control)
        }
        Some(_) => false,
    }
}

fn validate_optional_url(track: &serde_json::Map<String, Value>, field: &str) -> bool {
    match track.get(field) {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => {
            if s.is_empty() {
                return true;
            }
            if s.len() > MAX_TRACK_URL_LEN || s.chars().any(char::is_control) {
                return false;
            }
            let lower = s.to_ascii_lowercase();
            lower.starts_with("https://") || lower.starts_with("http://")
        }
        Some(_) => false,
    }
}

fn validate_optional_bool(obj: &serde_json::Map<String, Value>, field: &str) -> bool {
    match obj.get(field) {
        None | Some(Value::Null) | Some(Value::Bool(_)) => true,
        Some(_) => false,
    }
}

fn validate_optional_artists(track: &serde_json::Map<String, Value>) -> bool {
    match track.get("artists") {
        None | Some(Value::Null) => true,
        Some(Value::Array(list)) => {
            if list.len() > MAX_TRACK_ARTISTS {
                return false;
            }
            list.iter().all(|item| {
                let Some(obj) = item.as_object() else {
                    return false;
                };
                if !obj.keys().all(|k| matches!(k.as_str(), "name" | "browseId")) {
                    return false;
                }
                let Some(name) = obj.get("name").and_then(Value::as_str) else {
                    return false;
                };
                if name.chars().count() > MAX_TRACK_TEXT_LEN || name.chars().any(char::is_control) {
                    return false;
                }
                validate_optional_id_text(obj, "browseId")
            })
        }
        Some(_) => false,
    }
}

fn validate_position_ms(obj: &serde_json::Map<String, Value>) -> bool {
    obj.get("positionMs")
        .and_then(Value::as_u64)
        .is_some_and(|pos| pos <= MAX_POSITION_MS)
}

fn has_only_keys(obj: &serde_json::Map<String, Value>, allowed: &[&str]) -> bool {
    obj.keys().all(|k| allowed.contains(&k.as_str()))
}

fn validate_track(track: &Value) -> bool {
    let Some(obj) = track.as_object() else {
        return false;
    };
    if !has_only_keys(obj, ALLOWED_TRACK_FIELDS) {
        return false;
    }
    let Some(video_id) = obj.get("videoId").and_then(Value::as_str) else {
        return false;
    };
    if !validate_video_id(video_id) {
        return false;
    }
    let valid_duration = match obj.get("durationMs") {
        None | Some(Value::Null) => true,
        Some(val) => val.as_u64().is_some_and(|d| d <= MAX_POSITION_MS),
    };
    valid_duration
        && validate_optional_track_text(obj, "title")
        && validate_optional_track_text(obj, "artist")
        && validate_optional_track_text(obj, "albumName")
        && validate_optional_track_text(obj, "playbackSource")
        && validate_optional_id_text(obj, "albumId")
        && validate_optional_id_text(obj, "queueTier")
        && validate_optional_id_text(obj, "queueEntryId")
        && validate_optional_url(obj, "thumbnailUrl")
        && validate_optional_url(obj, "artworkUrl")
        && validate_optional_bool(obj, "isVideo")
        && validate_optional_bool(obj, "isExplicit")
        && validate_optional_artists(obj)
}

fn validate_sync_event(event: &Value) -> Option<&'static str> {
    let obj = event.as_object()?;
    match obj.get("kind").and_then(Value::as_str)? {
        "trackChanged" => {
            if !has_only_keys(obj, &["kind", "track", "positionMs", "playing"]) {
                return None;
            }
            let track = obj.get("track")?;
            let _playing = obj.get("playing").and_then(Value::as_bool)?;
            (validate_position_ms(obj) && validate_track(track)).then_some("trackChanged")
        }
        "queueChanged" => {
            if !has_only_keys(obj, &["kind", "tracks"]) {
                return None;
            }
            let tracks = obj.get("tracks").and_then(Value::as_array)?;
            if tracks.len() > MAX_QUEUE_TRACKS {
                return None;
            }
            tracks.iter().all(validate_track).then_some("queueChanged")
        }
        "play" => {
            if !has_only_keys(obj, &["kind", "positionMs"]) {
                return None;
            }
            validate_position_ms(obj).then_some("play")
        }
        "pause" => {
            if !has_only_keys(obj, &["kind", "positionMs"]) {
                return None;
            }
            validate_position_ms(obj).then_some("pause")
        }
        "seek" => {
            if !has_only_keys(obj, &["kind", "positionMs", "playing"]) {
                return None;
            }
            let _playing = obj.get("playing").and_then(Value::as_bool)?;
            validate_position_ms(obj).then_some("seek")
        }
        "heartbeat" => {
            if !has_only_keys(obj, &["kind", "positionMs", "playing", "track"]) {
                return None;
            }
            let _playing = obj.get("playing").and_then(Value::as_bool)?;
            if !validate_position_ms(obj) {
                return None;
            }
            if let Some(track) = obj.get("track").filter(|v| !v.is_null()) {
                if !validate_track(track) {
                    return None;
                }
            }
            Some("heartbeat")
        }
        _ => None,
    }
}

fn allow_client_message(window: &mut VecDeque<Instant>, now: Instant) -> bool {
    while let Some(&front) = window.front() {
        if now.duration_since(front) >= MESSAGE_RATE_WINDOW {
            window.pop_front();
        } else {
            break;
        }
    }
    if window.len() >= MAX_MESSAGES_PER_WINDOW {
        return false;
    }
    window.push_back(now);
    true
}

fn with_age(s: &Stamped) -> Value {
    let mut v = s.value.clone();
    if let Some(obj) = v.as_object_mut() {
        obj.insert("ageMs".into(), json!(s.at.elapsed().as_millis() as u64));
    }
    v
}

/// Removes empty rooms, rooms whose host stayed offline past `HOST_GRACE`,
/// and rooms idle for longer than `ROOM_IDLE_TIMEOUT`. Also prunes stale rate-limit records.
fn cleanup_stale_state(state: &AppState, now: Instant) -> usize {
    let mut removed_count = 0;
    {
        let mut rooms = state.rooms.lock().unwrap_or_else(|e| e.into_inner());
        let expired: Vec<(String, &'static str)> = rooms
            .map
            .iter()
            .filter_map(|(code, room)| {
                if room.is_empty() {
                    Some((code.clone(), "empty"))
                } else if room.host_tx.is_none()
                    && room
                        .host_gone_at
                        .is_some_and(|gone| now.duration_since(gone) > HOST_GRACE)
                {
                    Some((code.clone(), "host_grace_expired"))
                } else if now.duration_since(room.last_activity) > ROOM_IDLE_TIMEOUT {
                    Some((code.clone(), "idle_timeout"))
                } else {
                    None
                }
            })
            .collect();

        for (code, reason) in expired {
            if let Some(room) = rooms.map.remove(&code) {
                room.broadcast(&json!({"type": "closed"}), true);
                tracing::info!(%code, reason, "room cleaned up");
                removed_count += 1;
            }
        }
    }
    state
        .room_rate_limiter
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .prune(now);
    removed_count
}

/// Minimal container health probe (`bitchord-relay --healthcheck`) without extra tooling.
async fn healthcheck() -> bool {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let port = std::env::var("PORT").unwrap_or_else(|_| "8787".into());
    let probe = async move {
        let mut s = tokio::net::TcpStream::connect(format!("127.0.0.1:{port}"))
            .await
            .ok()?;
        s.write_all(b"GET /health HTTP/1.0\r\n\r\n").await.ok()?;
        let mut buf = [0u8; 64];
        let n = s.read(&mut buf).await.ok()?;
        let head = std::str::from_utf8(&buf[..n]).ok()?;
        Some(head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200"))
    };
    tokio::time::timeout(Duration::from_secs(2), probe)
        .await
        .ok()
        .flatten()
        .unwrap_or(false)
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {}
        _ = terminate => {}
    }
}

#[tokio::main]
async fn main() {
    if std::env::args().any(|a| a == "--healthcheck") {
        std::process::exit(if healthcheck().await { 0 } else { 1 });
    }
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "bitchord_relay=info".into()),
        )
        .init();

    let allowed_origins = std::env::var("ALLOWED_ORIGINS")
        .ok()
        .map(|raw| parse_allowed_origins(&raw))
        .unwrap_or_default();
    if allowed_origins.is_empty() {
        tracing::warn!(
            "ALLOWED_ORIGINS is not set: running in PERMISSIVE mode, any Origin may connect to /ws. \
             Set ALLOWED_ORIGINS (comma-separated) for production deployments"
        );
    } else {
        tracing::info!(?allowed_origins, "Origin restriction enabled for /ws");
    }
    let proxy_trust = ProxyTrust::from_env();
    if proxy_trust.trust_private || !proxy_trust.trusted_ips.is_empty() {
        tracing::info!(?proxy_trust, "proxy client-IP headers trusted for configured peers");
    }
    let state = AppState::with_allowed_origins(allowed_origins).with_proxy_trust(proxy_trust);

    // Background janitor: drop empty, host-expired, or idle (> 2h) rooms and prune IP rate state.
    let janitor = state.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(JANITOR_INTERVAL);
        loop {
            tick.tick().await;
            cleanup_stale_state(&janitor, Instant::now());
        }
    });

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8787);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    let app = Router::new()
        .route("/ws", get(ws_handler))
        .route("/health", get(|| async { "ok" }))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("failed to bind port");
    tracing::info!(%addr, "BitChord relay listening");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await
    .expect("server error");
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    headers: HeaderMap,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    State(state): State<AppState>,
) -> impl IntoResponse {
    if !state.is_origin_allowed(&headers) {
        tracing::warn!(origin = ?headers.get(header::ORIGIN), "connection rejected: forbidden origin");
        return (StatusCode::FORBIDDEN, "Forbidden origin").into_response();
    }

    let client_ip = extract_client_ip(&headers, peer, &state.proxy_trust);
    let Some(conn_guard) = state.try_acquire_connection(client_ip) else {
        tracing::warn!(%client_ip, "connection rejected: active connection limit exceeded");
        return (StatusCode::TOO_MANY_REQUESTS, "Too many active connections").into_response();
    };

    ws.max_message_size(MAX_WS_PAYLOAD_BYTES)
        .max_frame_size(MAX_WS_PAYLOAD_BYTES)
        .on_upgrade(move |socket| handle_socket(socket, state, client_ip, conn_guard))
        .into_response()
}

async fn handle_socket(
    socket: WebSocket,
    state: AppState,
    client_ip: IpAddr,
    _conn_guard: ConnectionGuard,
) {
    let id = state.next_id.fetch_add(1, Ordering::Relaxed);
    let (mut sink, mut stream) = socket.split();
    let (tx, mut rx) = mpsc::channel::<Outbound>(CLIENT_OUTBOUND_CAPACITY);

    let writer = tokio::spawn(async move {
        while let Some(item) = rx.recv().await {
            let msg = match item {
                Outbound::Text(text) => Message::Text(text),
                Outbound::Ping => Message::Ping(Vec::new()),
                Outbound::Pong(payload) => Message::Pong(payload),
            };
            match tokio::time::timeout(WS_WRITE_TIMEOUT, sink.send(msg)).await {
                Ok(Ok(())) => {}
                _ => break,
            }
        }
        let _ = tokio::time::timeout(Duration::from_secs(2), sink.close()).await;
    });

    let mut ping_interval = tokio::time::interval(WS_PING_INTERVAL);
    ping_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    ping_interval.tick().await; // consume initial immediate tick

    let mut last_seen = Instant::now();
    let mut msg_window: VecDeque<Instant> = VecDeque::new();
    let mut my_room: Option<String> = None;

    loop {
        tokio::select! {
            _ = ping_interval.tick() => {
                if last_seen.elapsed() >= WS_READ_TIMEOUT {
                    tracing::debug!(%client_ip, id, "WebSocket read timeout reached; closing");
                    break;
                }
                if tx.try_send(Outbound::Ping).is_err() {
                    tracing::debug!(%client_ip, id, "WebSocket writer stalled/closed; closing");
                    break;
                }
            }
            next = stream.next() => {
                let Some(Ok(msg)) = next else {
                    break;
                };
                last_seen = Instant::now();
                let text = match msg {
                    Message::Text(t) => t,
                    Message::Ping(payload) => {
                        let _ = tx.try_send(Outbound::Pong(payload));
                        continue;
                    }
                    Message::Pong(_) => continue,
                    Message::Close(_) => break,
                    Message::Binary(_) => continue,
                };
                if text.len() > MAX_WS_PAYLOAD_BYTES {
                    try_send_text(
                        &tx,
                        json!({"type": "error", "message": "Payload too large"}).to_string(),
                    );
                    break;
                }
                if !allow_client_message(&mut msg_window, Instant::now()) {
                    try_send_text(
                        &tx,
                        json!({"type": "error", "message": "Rate limit exceeded"}).to_string(),
                    );
                    continue;
                }
                let Ok(v) = serde_json::from_str::<Value>(&text) else {
                    continue;
                };
                match v.get("type").and_then(Value::as_str).unwrap_or("") {
                    "ping" => {
                        try_send_text(&tx, json!({"type": "pong"}).to_string());
                    }
                    "create" => {
                        handle_create_message(&state, id, client_ip, &tx, &mut my_room, &v);
                    }
                    "join" => {
                        leave(&state, id, &mut my_room, false);
                        let name = match validate_display_name(v.get("name")) {
                            Ok(n) => n,
                            Err(msg) => {
                                try_send_text(
                                    &tx,
                                    json!({"type": "error", "message": msg}).to_string(),
                                );
                                continue;
                            }
                        };
                        let Some(code) = v
                            .get("room")
                            .and_then(Value::as_str)
                            .and_then(normalize_code)
                        else {
                            try_send_text(
                                &tx,
                                json!({"type": "error", "message": "Invalid room code"}).to_string(),
                            );
                            continue;
                        };
                        let mut rooms = state.rooms.lock().unwrap_or_else(|e| e.into_inner());
                        let Some(room) = rooms.map.get_mut(&code) else {
                            try_send_text(
                                &tx,
                                json!({"type": "error", "message": "Room not found"}).to_string(),
                            );
                            continue;
                        };
                        if room.participants() >= MAX_PARTICIPANTS_PER_ROOM {
                            try_send_text(
                                &tx,
                                json!({"type": "error", "message": "Room is full"}).to_string(),
                            );
                            continue;
                        }
                        room.guests.insert(id, (name, tx.clone()));
                        room.last_activity = Instant::now();
                        let snapshot: Vec<Value> = [
                            &room.snapshot.track,
                            &room.snapshot.queue,
                            &room.snapshot.playback,
                        ]
                        .into_iter()
                        .flatten()
                        .map(with_age)
                        .collect();
                        try_send_text(
                            &tx,
                            json!({
                                "type": "joined",
                                "room": code,
                                "hostName": room.host_name,
                                "hostOnline": room.host_tx.is_some(),
                                "participants": room.participants(),
                                "snapshot": snapshot,
                            })
                            .to_string(),
                        );
                        room.announce_participants();
                        my_room = Some(code);
                    }
                    "sync" => {
                        let (Some(code), Some(event)) = (my_room.as_ref(), v.get("event")) else {
                            continue;
                        };
                        let Some(kind) = validate_sync_event(event) else {
                            try_send_text(
                                &tx,
                                json!({"type": "error", "message": "Invalid sync event"}).to_string(),
                            );
                            continue;
                        };
                        let now = Instant::now();
                        let mut rooms = state.rooms.lock().unwrap_or_else(|e| e.into_inner());
                        let Some(room) = rooms.map.get_mut(code) else {
                            continue;
                        };
                        if room.host_id != Some(id) {
                            continue;
                        }
                        room.last_activity = now;
                        let stamped = || Stamped {
                            value: event.clone(),
                            at: now,
                        };
                        match kind {
                            "trackChanged" => {
                                room.snapshot.track = Some(stamped());
                                room.snapshot.playback = None;
                            }
                            "queueChanged" => room.snapshot.queue = Some(stamped()),
                            "play" | "pause" | "seek" | "heartbeat" => {
                                room.snapshot.playback = Some(stamped());
                            }
                            _ => continue,
                        }
                        let mut out = event.clone();
                        if let Some(obj) = out.as_object_mut() {
                            obj.insert("ageMs".into(), json!(0));
                        }
                        room.broadcast(&json!({"type": "event", "event": out}), false);
                    }
                    "leave" => leave(&state, id, &mut my_room, true),
                    _ => {}
                }
            }
        }
    }

    leave(&state, id, &mut my_room, false);
    drop(tx);
    writer.abort();
}

fn handle_create_message(
    state: &AppState,
    id: u64,
    client_ip: IpAddr,
    tx: &Tx,
    my_room: &mut Option<String>,
    v: &Value,
) {
    leave(state, id, my_room, false);
    let name = match validate_display_name(v.get("name")) {
        Ok(n) => n,
        Err(msg) => {
            try_send_text(tx, json!({"type": "error", "message": msg}).to_string());
            return;
        }
    };
    let requested = match v.get("room") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => match normalize_code(s) {
            Some(code) => Some(code),
            None => {
                try_send_text(
                    tx,
                    json!({"type": "error", "message": "Invalid room code"}).to_string(),
                );
                return;
            }
        },
        Some(_) => {
            try_send_text(
                tx,
                json!({"type": "error", "message": "Invalid room code"}).to_string(),
            );
            return;
        }
    };
    let provided_token = v.get("hostToken").and_then(Value::as_str);

    let now = Instant::now();
    let mut rooms = state.rooms.lock().unwrap_or_else(|e| e.into_inner());
    let reattach = requested.filter(|c| {
        provided_token.is_some_and(|token| {
            rooms.map.get(c).is_some_and(|r| {
                r.host_tx.is_none()
                    && constant_time_eq(r.host_token.as_bytes(), token.as_bytes())
            })
        })
    });
    let code = match reattach {
        Some(c) => c,
        None => {
            if rooms.map.len() >= MAX_ACTIVE_ROOMS {
                try_send_text(
                    tx,
                    json!({"type": "error", "message": "Server room capacity reached"}).to_string(),
                );
                return;
            }
            let allowed = state
                .room_rate_limiter
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .check_and_record(client_ip, now);
            if !allowed {
                tracing::warn!(%client_ip, "room creation rate limit exceeded");
                try_send_text(
                    tx,
                    json!({"type": "error", "message": "Too many rooms created; try again later"})
                        .to_string(),
                );
                return;
            }
            let Some(new_code) = generate_code(&rooms) else {
                try_send_text(
                    tx,
                    json!({"type": "error", "message": "Unable to allocate room code"}).to_string(),
                );
                return;
            };
            new_code
        }
    };

    let room = rooms.map.entry(code.clone()).or_insert_with(|| Room {
        host_id: None,
        host_ip: client_ip,
        host_token: generate_host_token(),
        host_name: name.clone(),
        host_tx: None,
        host_gone_at: None,
        last_activity: now,
        guests: HashMap::new(),
        snapshot: Snapshot::default(),
    });
    room.host_id = Some(id);
    room.host_ip = client_ip;
    room.host_name = name;
    room.host_tx = Some(tx.clone());
    room.host_gone_at = None;
    room.last_activity = now;
    try_send_text(
        tx,
        json!({
            "type": "created",
            "room": code,
            "hostToken": room.host_token,
            "participants": room.participants(),
        })
        .to_string(),
    );
    room.announce_participants();
    tracing::info!(%code, %client_ip, "room hosted");
    *my_room = Some(code);
}

/// Removes connection `id` from its room. `explicit` = user pressed leave (host leaving closes the
/// room immediately); otherwise a dropped host is kept for [`HOST_GRACE`] so it can reconnect.
fn leave(state: &AppState, id: u64, my_room: &mut Option<String>, explicit: bool) {
    let Some(code) = my_room.take() else { return };
    let mut rooms = state.rooms.lock().unwrap_or_else(|e| e.into_inner());
    let Some(room) = rooms.map.get_mut(&code) else {
        return;
    };
    if room.host_id == Some(id) {
        if explicit {
            if let Some(room) = rooms.map.remove(&code) {
                room.broadcast(&json!({"type": "closed"}), false);
                tracing::info!(%code, "room closed by host");
            }
        } else {
            room.host_id = None;
            room.host_tx = None;
            room.host_gone_at = Some(Instant::now());
            room.broadcast(&json!({"type": "hostOffline"}), false);
            room.announce_participants();
            if room.is_empty() {
                rooms.map.remove(&code);
            }
        }
        return;
    }
    room.guests.remove(&id);
    room.announce_participants();
    if room.is_empty() {
        rooms.map.remove(&code);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;
    use std::net::{Ipv4Addr, Ipv6Addr};

    fn test_ip(last: u8) -> IpAddr {
        IpAddr::V4(Ipv4Addr::new(203, 0, 113, last))
    }

    #[test]
    fn extract_ip_prefers_cf_connecting_ip_with_peer_fallback() {
        let peer = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 54321);
        let mut headers = HeaderMap::new();
        assert_eq!(extract_client_ip(&headers, peer, &ProxyTrust::default()), IpAddr::V4(Ipv4Addr::LOCALHOST));

        headers.insert("cf-connecting-ip", HeaderValue::from_static("198.51.100.7"));
        assert_eq!(
            extract_client_ip(&headers, peer, &ProxyTrust::default()),
            IpAddr::V4(Ipv4Addr::new(198, 51, 100, 7))
        );

        headers.insert(
            "cf-connecting-ip",
            HeaderValue::from_static(" 2001:db8::42 "),
        );
        assert_eq!(
            extract_client_ip(&headers, peer, &ProxyTrust::default()),
            IpAddr::V6("2001:db8::42".parse::<Ipv6Addr>().unwrap())
        );

        // Malformed header falls back safely to peer IP.
        headers.insert(
            "cf-connecting-ip",
            HeaderValue::from_static("1.2.3.4, 5.6.7.8"),
        );
        assert_eq!(extract_client_ip(&headers, peer, &ProxyTrust::default()), IpAddr::V4(Ipv4Addr::LOCALHOST));
    }

    #[test]
    fn extract_ip_ignores_proxy_headers_from_non_loopback_peer() {
        let mut headers = HeaderMap::new();
        headers.insert("cf-connecting-ip", HeaderValue::from_static("198.51.100.7"));
        headers.insert("true-client-ip", HeaderValue::from_static("198.51.100.8"));
        let public_peer = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(203, 0, 113, 9)), 4000);
        assert_eq!(extract_client_ip(&headers, public_peer, &ProxyTrust::default()), public_peer.ip());

        let v6_loopback = SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), 4000);
        assert_eq!(
            extract_client_ip(&headers, v6_loopback, &ProxyTrust::default()),
            IpAddr::V4(Ipv4Addr::new(198, 51, 100, 7))
        );
        let loopback = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 4000);
        assert_eq!(
            extract_client_ip(&headers, loopback, &ProxyTrust::default()),
            IpAddr::V4(Ipv4Addr::new(198, 51, 100, 7))
        );
    }

#[test]
    fn extract_ip_docker_bridge_respects_trust_private_proxy() {
        let bridge = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(172, 17, 0, 1)), 4000);
        let mut headers = HeaderMap::new();
        headers.insert("cf-connecting-ip", HeaderValue::from_static("198.51.100.7"));
        let on = ProxyTrust { trust_private: true, trusted_ips: Vec::new() };
        let off = ProxyTrust::default();
        assert_eq!(
            extract_client_ip(&headers, bridge, &on),
            IpAddr::V4(Ipv4Addr::new(198, 51, 100, 7))
        );
        assert_eq!(extract_client_ip(&headers, bridge, &off), bridge.ip());
    }

    #[test]
    fn extract_ip_public_peer_ignores_headers_even_with_trust_private() {
        let public = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(203, 0, 113, 9)), 4000);
        let mut headers = HeaderMap::new();
        headers.insert("cf-connecting-ip", HeaderValue::from_static("198.51.100.7"));
        let on = ProxyTrust { trust_private: true, trusted_ips: Vec::new() };
        assert_eq!(extract_client_ip(&headers, public, &on), public.ip());
    }

    #[test]
    fn extract_ip_trusted_list_and_ula() {
        let mut headers = HeaderMap::new();
        headers.insert("cf-connecting-ip", HeaderValue::from_static("198.51.100.7"));
        let listed = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(203, 0, 113, 50)), 4000);
        let trust = ProxyTrust {
            trust_private: false,
            trusted_ips: parse_trusted_proxy_ips("203.0.113.50, bogus"),
        };
        assert_eq!(
            extract_client_ip(&headers, listed, &trust),
            IpAddr::V4(Ipv4Addr::new(198, 51, 100, 7))
        );
        let ula = SocketAddr::new(IpAddr::V6("fd00::1".parse().unwrap()), 4000);
        assert_eq!(extract_client_ip(&headers, ula, &ProxyTrust::default()), ula.ip());
        let on = ProxyTrust { trust_private: true, trusted_ips: Vec::new() };
        assert_eq!(
            extract_client_ip(&headers, ula, &on),
            IpAddr::V4(Ipv4Addr::new(198, 51, 100, 7))
        );
    }

    #[test]
    fn connection_limit_enforced_per_ip_and_released_on_drop() {
        let state = AppState::new();
        let ip = test_ip(10);
        let mut guards = Vec::new();
        for _ in 0..MAX_CONNS_PER_IP {
            guards.push(
                state
                    .try_acquire_connection(ip)
                    .expect("should allow up to MAX_CONNS_PER_IP"),
            );
        }
        assert!(state.try_acquire_connection(ip).is_none());
        // Different IP is unaffected.
        let other = state.try_acquire_connection(test_ip(11));
        assert!(other.is_some());

        guards.pop();
        assert!(state.try_acquire_connection(ip).is_some());
    }

    #[test]
    fn room_creation_rate_limit_and_window_expiry() {
        let mut limiter = RoomRateLimiter::default();
        let ip = test_ip(20);
        let start = Instant::now();
        for _ in 0..MAX_ROOMS_CREATED_PER_MIN_PER_IP {
            assert!(limiter.check_and_record(ip, start));
        }
        assert!(!limiter.check_and_record(ip, start));
        // After window passes, requests succeed again.
        let after_window = start + ROOM_CREATE_WINDOW + Duration::from_secs(1);
        assert!(limiter.check_and_record(ip, after_window));

        limiter.prune(after_window + ROOM_CREATE_WINDOW + Duration::from_secs(1));
        assert!(limiter.per_ip.is_empty());
    }

    #[test]
    fn input_validation_checks_code_name_and_track_ids() {
        assert_eq!(normalize_code("bc-ab12").as_deref(), Some("BC-AB12"));
        assert_eq!(normalize_code(" BCAB12 ").as_deref(), Some("BC-AB12"));
        assert_eq!(normalize_code("ab12").as_deref(), Some("BC-AB12"));
        assert!(normalize_code("--------------------BC-AB12").is_none());
        assert!(normalize_code("BC-AB12!").is_none());
        assert!(normalize_code("BC-12").is_none());

        assert_eq!(validate_display_name(None).unwrap(), "BitChord");
        assert_eq!(
            validate_display_name(Some(&json!("  Alice  "))).unwrap(),
            "Alice"
        );
        assert!(validate_display_name(Some(&json!("a".repeat(MAX_DISPLAY_NAME_CHARS + 1)))).is_err());
        assert!(validate_display_name(Some(&json!("bad\nname"))).is_err());

        assert!(validate_video_id("dQw4w9WgXcQ"));
        assert!(!validate_video_id(""));
        assert!(!validate_video_id(&"x".repeat(MAX_VIDEO_ID_LEN + 1)));
        assert!(!validate_video_id("bad id with space"));
        assert!(!validate_video_id("bad\nid"));

        let good_track = json!({
            "kind": "trackChanged",
            "track": { "videoId": "dQw4w9WgXcQ", "title": "Song", "artist": "Artist" },
            "positionMs": 0,
            "playing": true
        });
        assert_eq!(validate_sync_event(&good_track), Some("trackChanged"));

        let bad_track = json!({
            "kind": "trackChanged",
            "track": { "videoId": "x".repeat(MAX_VIDEO_ID_LEN + 1) },
            "positionMs": 0,
            "playing": true
        });
        assert_eq!(validate_sync_event(&bad_track), None);

        let oversized_queue = json!({
            "kind": "queueChanged",
            "tracks": vec![json!({"videoId": "abc12345678"}); MAX_QUEUE_TRACKS + 1]
        });
        assert_eq!(validate_sync_event(&oversized_queue), None);

        // Position bounds check (> 24h rejected)
        assert_eq!(
            validate_sync_event(&json!({"kind": "play", "positionMs": MAX_POSITION_MS})),
            Some("play")
        );
        assert_eq!(
            validate_sync_event(&json!({"kind": "play", "positionMs": MAX_POSITION_MS + 1})),
            None
        );

        // Malformed / unexpected fields rejected
        assert_eq!(
            validate_sync_event(&json!({"kind": "play", "positionMs": 1000, "extra": "nope"})),
            None
        );
        assert_eq!(
            validate_sync_event(&json!({"kind": "seek", "positionMs": 1000})),
            None
        );
        assert_eq!(
            validate_sync_event(&json!({
                "kind": "heartbeat",
                "positionMs": 1000,
                "playing": true,
                "track": { "videoId": "dQw4w9WgXcQ", "artworkUrl": "javascript:alert(1)" }
            })),
            None
        );
        assert_eq!(
            validate_sync_event(&json!({
                "kind": "heartbeat",
                "positionMs": 1000,
                "playing": true,
                "track": {
                    "videoId": "dQw4w9WgXcQ",
                    "artworkUrl": format!("https://img.example.com/{}", "a".repeat(MAX_TRACK_URL_LEN))
                }
            })),
            None
        );
        assert_eq!(
            validate_sync_event(&json!({
                "kind": "heartbeat",
                "positionMs": 1000,
                "playing": true,
                "track": {
                    "videoId": "dQw4w9WgXcQ",
                    "artworkUrl": "https://img.example.com/cover.jpg",
                    "title": "Song",
                    "artist": "Artist"
                }
            })),
            Some("heartbeat")
        );
        assert_eq!(
            validate_sync_event(&json!({
                "kind": "trackChanged",
                "track": { "videoId": "dQw4w9WgXcQ", "unknownField": 123 },
                "positionMs": 0,
                "playing": true
            })),
            None
        );
    }

    #[test]
    fn cleanup_reaps_empty_and_idle_rooms() {
        let state = AppState::new();
        let now = Instant::now();
        let (host_tx, mut host_rx) = mpsc::channel(4);
        let (guest_tx, mut guest_rx) = mpsc::channel(4);

        {
            let mut rooms = state.rooms.lock().unwrap();
            rooms.map.insert(
                "BC-IDLE".into(),
                Room {
                    host_id: Some(1),
                    host_ip: test_ip(1),
                    host_token: generate_host_token(),
                    host_name: "Host".into(),
                    host_tx: Some(host_tx),
                    host_gone_at: None,
                    last_activity: now,
                    guests: HashMap::from([(2, ("Guest".into(), guest_tx))]),
                    snapshot: Snapshot::default(),
                },
            );
            rooms.map.insert(
                "BC-EMPT".into(),
                Room {
                    host_id: None,
                    host_ip: test_ip(2),
                    host_token: generate_host_token(),
                    host_name: "Ghost".into(),
                    host_tx: None,
                    host_gone_at: Some(now),
                    last_activity: now,
                    guests: HashMap::new(),
                    snapshot: Snapshot::default(),
                },
            );
        }

        // Empty room is cleaned up immediately; active room stays.
        let removed_first = cleanup_stale_state(&state, now + Duration::from_secs(5));
        assert_eq!(removed_first, 1);
        assert!(state.rooms.lock().unwrap().map.contains_key("BC-IDLE"));

        // After > 2 hours idle, BC-IDLE is cleaned up and participants receive "closed".
        let removed_second =
            cleanup_stale_state(&state, now + ROOM_IDLE_TIMEOUT + Duration::from_secs(1));
        assert_eq!(removed_second, 1);
        assert!(state.rooms.lock().unwrap().map.is_empty());
        assert!(matches!(host_rx.try_recv(), Ok(Outbound::Text(s)) if s.contains("\"closed\"")));
        assert!(matches!(guest_rx.try_recv(), Ok(Outbound::Text(s)) if s.contains("\"closed\"")));
    }

    fn recv_json(rx: &mut mpsc::Receiver<Outbound>) -> Value {
        match rx.try_recv().expect("expected outbound message") {
            Outbound::Text(s) => serde_json::from_str(&s).expect("valid json"),
            _ => panic!("expected text message"),
        }
    }

    #[test]
    fn room_creation_returns_128bit_hex_host_token() {
        let state = AppState::new();
        let (tx, mut rx) = mpsc::channel(8);
        let mut my_room = None;

        handle_create_message(
            &state,
            1,
            test_ip(30),
            &tx,
            &mut my_room,
            &json!({"type": "create", "name": "Host"}),
        );

        let created = recv_json(&mut rx);
        assert_eq!(created["type"], "created");
        let code = created["room"].as_str().expect("room code");
        let token = created["hostToken"].as_str().expect("hostToken");
        assert_eq!(token.len(), 32);
        assert!(token.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(my_room.as_deref(), Some(code));

        let rooms = state.rooms.lock().unwrap();
        let room = rooms.map.get(code).expect("room stored");
        assert_eq!(room.host_token, token);
    }

    #[test]
    fn host_reattach_succeeds_with_valid_token_and_rejects_hijack() {
        let state = AppState::new();
        let (host_tx, mut host_rx) = mpsc::channel(8);
        let (guest_tx, _guest_rx) = mpsc::channel(8);
        let mut host_room = None;

        // 1. Host creates a room.
        handle_create_message(
            &state,
            1,
            test_ip(40),
            &host_tx,
            &mut host_room,
            &json!({"type": "create", "name": "OriginalHost"}),
        );
        let created = recv_json(&mut host_rx);
        let room_code = created["room"].as_str().unwrap().to_string();
        let host_token = created["hostToken"].as_str().unwrap().to_string();

        // Add a guest so the room remains alive during host grace period.
        {
            let mut rooms = state.rooms.lock().unwrap();
            let room = rooms.map.get_mut(&room_code).unwrap();
            room.guests.insert(2, ("Guest".into(), guest_tx));
        }

        // 2. Host disconnects unexpectedly (non-explicit leave).
        leave(&state, 1, &mut host_room, false);
        {
            let rooms = state.rooms.lock().unwrap();
            let room = rooms.map.get(&room_code).unwrap();
            assert!(room.host_tx.is_none());
            assert!(room.host_gone_at.is_some());
        }

        // 3. Attacker tries to hijack the room without hostToken (even from same IP).
        let (attacker_tx1, mut attacker_rx1) = mpsc::channel(8);
        let mut attacker_room1 = None;
        handle_create_message(
            &state,
            3,
            test_ip(40),
            &attacker_tx1,
            &mut attacker_room1,
            &json!({"type": "create", "name": "Attacker", "room": room_code}),
        );
        let attacker_created1 = recv_json(&mut attacker_rx1);
        assert_ne!(attacker_created1["room"].as_str().unwrap(), room_code);
        assert_ne!(attacker_created1["hostToken"].as_str().unwrap(), host_token);

        // 4. Attacker tries to hijack the room with a wrong hostToken.
        let (attacker_tx2, mut attacker_rx2) = mpsc::channel(8);
        let mut attacker_room2 = None;
        handle_create_message(
            &state,
            4,
            test_ip(40),
            &attacker_tx2,
            &mut attacker_room2,
            &json!({
                "type": "create",
                "name": "Attacker2",
                "room": room_code,
                "hostToken": "00000000000000000000000000000000"
            }),
        );
        let attacker_created2 = recv_json(&mut attacker_rx2);
        assert_ne!(attacker_created2["room"].as_str().unwrap(), room_code);
        assert_ne!(attacker_created2["hostToken"].as_str().unwrap(), host_token);

        // Original room is still waiting for the legitimate host.
        {
            let rooms = state.rooms.lock().unwrap();
            let room = rooms.map.get(&room_code).unwrap();
            assert!(room.host_tx.is_none());
        }

        // 5. Legitimate host reattaches with valid hostToken (even if IP changed).
        let (reattach_tx, mut reattach_rx) = mpsc::channel(8);
        let mut reattach_room = None;
        handle_create_message(
            &state,
            5,
            test_ip(41),
            &reattach_tx,
            &mut reattach_room,
            &json!({
                "type": "create",
                "name": "OriginalHost",
                "room": room_code,
                "hostToken": host_token
            }),
        );
        let reattached = recv_json(&mut reattach_rx);
        assert_eq!(reattached["room"].as_str().unwrap(), room_code);
        assert_eq!(reattached["hostToken"].as_str().unwrap(), host_token);
        assert_eq!(reattached["participants"], 2);
        assert_eq!(reattach_room.as_deref(), Some(room_code.as_str()));
    }

    #[test]
    fn allowed_origins_validation() {
        // When unset/empty, all requests (including missing Origin) are allowed.
        let empty = parse_allowed_origins(" , ");
        assert!(empty.is_empty());
        assert!(is_origin_allowed_for_list(&empty, &HeaderMap::new()));

        // When configured, only matching origins or domains are allowed.
        let allowed = parse_allowed_origins("https://app.bitchord.com/, tauri.localhost, http://localhost:1420");
        let mut headers = HeaderMap::new();

        // Missing Origin header is rejected.
        assert!(!is_origin_allowed_for_list(&allowed, &headers));

        // Exact origin match (case-insensitive, trailing slash stripped).
        headers.insert(header::ORIGIN, HeaderValue::from_static("HTTPS://App.BitChord.com/"));
        assert!(is_origin_allowed_for_list(&allowed, &headers));

        // Domain match against Origin with scheme.
        headers.insert(header::ORIGIN, HeaderValue::from_static("http://tauri.localhost"));
        assert!(is_origin_allowed_for_list(&allowed, &headers));

        // Exact origin with port match.
        headers.insert(header::ORIGIN, HeaderValue::from_static("http://localhost:1420"));
        assert!(is_origin_allowed_for_list(&allowed, &headers));

        // Unlisted origin / lookalike domain is rejected.
        headers.insert(header::ORIGIN, HeaderValue::from_static("https://evil.com"));
        assert!(!is_origin_allowed_for_list(&allowed, &headers));

        headers.insert(header::ORIGIN, HeaderValue::from_static("https://app.bitchord.com.evil.com"));
        assert!(!is_origin_allowed_for_list(&allowed, &headers));

        headers.insert(header::ORIGIN, HeaderValue::from_static("http://localhost:9999"));
        assert!(!is_origin_allowed_for_list(&allowed, &headers));
    }

    #[tokio::test]
    async fn ws_endpoint_returns_403_for_disallowed_origin() {
        let allowed = parse_allowed_origins("https://app.bitchord.com");
        let state = AppState::with_allowed_origins(allowed);
        let app = Router::new()
            .route("/ws", get(ws_handler))
            .with_state(state);

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let _ = axum::serve(
                listener,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await;
        });

        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
        let req = concat!(
            "GET /ws HTTP/1.1\r\n",
            "Host: 127.0.0.1\r\n",
            "Connection: Upgrade\r\n",
            "Upgrade: websocket\r\n",
            "Sec-WebSocket-Version: 13\r\n",
            "Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n",
            "Origin: https://evil.example\r\n",
            "\r\n"
        );
        stream.write_all(req.as_bytes()).await.unwrap();
        let mut buf = [0u8; 256];
        let n = stream.read(&mut buf).await.unwrap();
        let resp = std::str::from_utf8(&buf[..n]).unwrap();
        assert!(
            resp.starts_with("HTTP/1.1 403"),
            "expected 403 Forbidden, got: {resp}"
        );

        server.abort();
    }
}
</file>

<file path="relay-server/.dockerignore">
target
.git
</file>

<file path="relay-server/Cargo.toml">
[package]
name = "bitchord-relay"
version = "0.1.0"
edition = "2021"
rust-version = "1.83"
license = "GPL-3.0-only"
description = "Ultra-light WebSocket relay for BitChord Listen Together"

# Standalone project: intentionally NOT part of the desktop Cargo workspace.
[workspace]

[dependencies]
axum = { version = "0.7", default-features = false, features = ["ws", "http1", "tokio"] }
tokio = { version = "1", features = ["rt-multi-thread", "macros", "net", "time", "signal", "sync"] }
futures-util = { version = "0.3", default-features = false, features = ["sink", "std"] }
serde_json = "1"
rand = "0.8"
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter"] }

[profile.release]
opt-level = "s"
lto = true
codegen-units = 1
panic = "abort"
strip = true
</file>

<file path="relay-server/docker-compose.yml">
services:
  bitchord-relay:
    build: .
    image: bitchord-relay:latest
    container_name: bitchord-relay
    ports:
      - "127.0.0.1:8787:8787"
    environment:
      PORT: "8787"
      RUST_LOG: "bitchord_relay=info"
      # Only accept WebSocket upgrades from the BitChord desktop client's Origin.
      ALLOWED_ORIGINS: "https://desktop.bitchord.app"
      # cloudflared reaches the container via the Docker bridge gateway (e.g. 172.17.0.1);
      # trust CF-Connecting-IP from private peers. Safe: the port is bound to 127.0.0.1 only.
      TRUST_PRIVATE_PROXY: "true"
    read_only: true
    security_opt:
      - "no-new-privileges:true"
    cap_drop:
      - "ALL"
    mem_limit: 512m
    pids_limit: 128
    restart: unless-stopped
</file>

<file path="relay-server/Dockerfile">
# syntax=docker/dockerfile:1
FROM rust:1-bookworm AS builder
WORKDIR /app
COPY Cargo.toml Cargo.lock* ./
COPY src ./src
RUN cargo build --release

FROM debian:bookworm-slim
RUN groupadd --gid 10001 --system appuser \
    && useradd --uid 10001 --gid 10001 --system --no-create-home --shell /usr/sbin/nologin appuser
COPY --from=builder --chmod=555 /app/target/release/bitchord-relay /usr/local/bin/bitchord-relay
USER 10001:10001
ENV PORT=8787 RUST_LOG=bitchord_relay=info
EXPOSE 8787
HEALTHCHECK --interval=30s --timeout=3s --start-period=5s CMD ["/usr/local/bin/bitchord-relay", "--healthcheck"]
ENTRYPOINT ["/usr/local/bin/bitchord-relay"]
</file>

<file path="relay-server/README.md">
# BitChord Relay (Listen Together)

Ultra-light WebSocket relay (Rust, `axum` + `tokio`) used by BitChord Desktop's **Listen Together**.
Rooms (`BC-XXXX`) live only in memory; the relay keeps the latest track/queue/playback snapshot per
room so new guests are synchronized instantly, and removes empty rooms automatically.

| Endpoint      | Purpose                    |
|---------------|----------------------------|
| `GET /ws`     | WebSocket (host + guests)  |
| `GET /health` | Liveness probe (`ok`)      |

## Run on your home server

```bash
cd relay-server
docker compose up -d --build
curl http://localhost:8787/health   # -> ok
```

Image: multi-stage `rust:1.83-slim` -> `debian:bookworm-slim` (no OpenSSL needed; TLS is terminated by
your tunnel / reverse proxy). Logs: `docker compose logs -f`.

## Expose it as `wss://`

**Cloudflare Tunnel** (no open ports):

```bash
cloudflared tunnel create bitchord
cloudflared tunnel route dns bitchord listen.yourdomain.com
# ~/.cloudflared/config.yml
#   ingress:
#     - hostname: listen.yourdomain.com
#       service: http://localhost:8787
#     - service: http_status:404
cloudflared tunnel run bitchord
```

**Reverse proxy** (Caddy example; WebSocket upgrade works out of the box):

```
listen.yourdomain.com {
    reverse_proxy localhost:8787
}
```

For nginx add `proxy_http_version 1.1; proxy_set_header Upgrade $http_upgrade; proxy_set_header Connection "upgrade"; proxy_read_timeout 120s;`.

## Security configuration (environment variables)

| Variable | Default | Purpose |
|----------|---------|---------|
| `ALLOWED_ORIGINS` | empty | Comma-separated allowed `Origin`s for `/ws` (e.g. `https://desktop.bitchord.app`). **If empty, the relay is permissive (any Origin) and logs a startup warning** — always set it in production. |
| `TRUST_PRIVATE_PROXY` | `false` | `1`/`true`: trust `CF-Connecting-IP` / `True-Client-IP` from private peers (RFC1918, IPv6 ULA), needed behind the Docker bridge (`172.17.0.1`). Only enable when the port is not publicly reachable (compose binds `127.0.0.1`). |
| `TRUSTED_PROXY_IPS` | empty | Comma-separated exact proxy IPs trusted for the same headers. |

Loopback peers are always trusted; headers from any other (public) peer are ignored.

## Point the desktop app at your relay

1. Edit `DEFAULT_LISTEN_TOGETHER_RELAY_URL` in
   `crates/bitchord-core/src/listen_together/mod.rs` to `wss://listen.yourdomain.com/ws` and rebuild;
   end users then never have to type a URL.
2. Or, without rebuilding: **Settings → Listen Together → Advanced → Custom Relay URL**.

## Protocol (JSON text frames)

Client → relay: `create {name, room?}`, `join {room, name}`, `sync {event}` (host only), `leave`, `ping`.
Relay → client: `created`, `joined {hostName, snapshot[]}`, `event {event}`, `participants`, `hostOffline`,
`closed`, `error {message}`, `pong`.
A dropped host may reconnect with `create {room}` within 60 s to keep its room.

## Local development

```bash
cargo run --manifest-path relay-server/Cargo.toml   # listens on :8787 (override with PORT)
```
</file>

<file path="src-tauri/src/main.rs">
// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    bitchord_desktop_lib::run();
}
</file>

<file path="src-tauri/build.rs">
fn main() {
    tauri_build::build()
}
</file>

<file path="src-tauri/nsis-hooks.nsh">
!define MUI_WELCOMEFINISHPAGE_BITMAP_STRETCH AspectFitHeight
!define MUI_UNWELCOMEFINISHPAGE_BITMAP_STRETCH AspectFitHeight
</file>

<file path="src-tauri/src/smtc.rs">
#![cfg(target_os = "windows")]

use std::sync::Arc;

use bitchord_core::models::{PlaybackStatus, Track};
use bitchord_core::PlayerEngine;
use windows::core::{factory, HSTRING};
use windows::Foundation::{TypedEventHandler, Uri};
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls,
    SystemMediaTransportControlsButton, SystemMediaTransportControlsButtonPressedEventArgs,
};
use windows::Storage::Streams::RandomAccessStreamReference;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;

/// Maps core `PlaybackStatus` into Windows SMTC `MediaPlaybackStatus`.
pub fn to_smtc_status(status: PlaybackStatus) -> MediaPlaybackStatus {
    match status {
        PlaybackStatus::Playing => MediaPlaybackStatus::Playing,
        PlaybackStatus::Paused => MediaPlaybackStatus::Paused,
        PlaybackStatus::Buffering => MediaPlaybackStatus::Changing,
        PlaybackStatus::Stopped => MediaPlaybackStatus::Stopped,
    }
}

/// Thin Windows SMTC adapter attached to the main Tauri window HWND.
pub struct SmtcController {
    controls: SystemMediaTransportControls,
}

impl SmtcController {
    /// Initializes Windows `SystemMediaTransportControls` for the given raw HWND and wires
    /// hardware media keys (Play, Pause, Next, Previous) directly to `PlayerEngine`.
    pub fn attach(hwnd_raw: isize, engine: Arc<PlayerEngine>) -> windows::core::Result<Self> {
        let interop: ISystemMediaTransportControlsInterop =
            factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
        let controls: SystemMediaTransportControls = unsafe { interop.GetForWindow(hwnd)? };

        controls.SetIsEnabled(true)?;
        controls.SetIsPlayEnabled(true)?;
        controls.SetIsPauseEnabled(true)?;
        controls.SetIsNextEnabled(true)?;
        controls.SetIsPreviousEnabled(true)?;
        controls.SetPlaybackStatus(MediaPlaybackStatus::Closed)?;

        let engine_for_keys = Arc::clone(&engine);
        let handler = TypedEventHandler::<
            SystemMediaTransportControls,
            SystemMediaTransportControlsButtonPressedEventArgs,
        >::new(move |_sender, args| {
            let Some(args) = args.as_ref() else {
                return Ok(());
            };
            let Ok(button) = args.Button() else {
                return Ok(());
            };
            match button {
                SystemMediaTransportControlsButton::Play => {
                    let _ = engine_for_keys.play();
                }
                SystemMediaTransportControlsButton::Pause => {
                    let _ = engine_for_keys.pause();
                }
                SystemMediaTransportControlsButton::Next => {
                    let eng = Arc::clone(&engine_for_keys);
                    tauri::async_runtime::spawn(async move {
                        if let Err(err) = eng.play_next_in_queue(true).await {
                            tracing::warn!(%err, "SMTC Next track failed");
                        }
                    });
                }
                SystemMediaTransportControlsButton::Previous => {
                    let eng = Arc::clone(&engine_for_keys);
                    tauri::async_runtime::spawn(async move {
                        if let Err(err) = eng.play_previous_in_queue(true).await {
                            tracing::warn!(%err, "SMTC Previous track failed");
                        }
                    });
                }
                _ => {}
            }
            Ok(())
        });

        let _token = controls.ButtonPressed(&handler)?;
        tracing::info!("Windows SMTC initialized and bound to main HWND");
        Ok(Self { controls })
    }

    pub fn update_status(&self, status: PlaybackStatus) {
        let _ = self.controls.SetPlaybackStatus(to_smtc_status(status));
    }

    pub fn update_track(&self, track: Option<&Track>) {
        let Ok(updater) = self.controls.DisplayUpdater() else {
            return;
        };
        match track {
            Some(t) => {
                let _ = updater.SetType(MediaPlaybackType::Music);
                if let Ok(music) = updater.MusicProperties() {
                    let _ = music.SetTitle(&HSTRING::from(t.title.as_str()));
                    let _ = music.SetArtist(&HSTRING::from(t.artist.as_str()));
                    if let Some(album) = &t.album_name {
                        let _ = music.SetAlbumTitle(&HSTRING::from(album.as_str()));
                    } else {
                        let _ = music.SetAlbumTitle(&HSTRING::new());
                    }
                }
                if let Some(url) = t.thumbnail_url.as_deref() {
                    if let Ok(uri) = Uri::CreateUri(&HSTRING::from(url)) {
                        if let Ok(stream_ref) = RandomAccessStreamReference::CreateFromUri(&uri) {
                            let _ = updater.SetThumbnail(&stream_ref);
                        }
                    }
                }
                let _ = updater.Update();
            }
            None => {
                let _ = updater.ClearAll();
                let _ = updater.Update();
            }
        }
    }
}
</file>

<file path="src-tauri/src/updater.rs">
//! Auto-updater: GitHub Releases check -> download -> SHA-256 verify -> silent Inno Setup install.
//!
//! Intentionally lives in the Tauri adapter (never in `bitchord-core`).
//!
//! Security model:
//! * Asset URLs are accepted only from the official repository's `releases/download/` path.
//! * `check_for_update` caches the verified result in Rust; the IPC install command takes **no**
//!   URL/name parameters, so a compromised WebView cannot choose what gets downloaded.
//! * SHA-256 verification is mandatory (fail-closed): the installer is deleted on any failure.
//! * Downloads are size-capped and the installer file name is strictly validated.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::AsyncWriteExt;

use bitchord_core::CORE_VERSION;

use crate::state::{AppState, IpcError};

const REPO_OWNER: &str = "RifqiNabil-dev";
const REPO_NAME: &str = "BitChord-Desktop";
const CHECKSUM_ASSET_NAME: &str = "SHA256SUMS.txt";
const INSTALLER_PREFIX: &str = "BitChord_";
const INSTALLER_SUFFIX: &str = "_x64-setup.exe";
/// Hard cap for the installer download (250 MB).
const MAX_DOWNLOAD_BYTES: u64 = 250 * 1024 * 1024;
/// Hard cap for `SHA256SUMS.txt` (64 KB).
const MAX_CHECKSUM_BYTES: usize = 64 * 1024;
/// Hosts GitHub redirects release assets to.
const REDIRECT_CDN_HOSTS: [&str; 2] = [
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];
pub const PROGRESS_EVENT: &str = "updater://progress";

static DOWNLOAD_IN_PROGRESS: AtomicBool = AtomicBool::new(false);
/// Last verified result of `check_for_update()`; the only source of truth for installs.
static LAST_CHECK: Mutex<Option<UpdateCheckResult>> = Mutex::new(None);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_notes: Option<String>,
    pub release_url: String,
    pub installer_url: Option<String>,
    pub installer_name: Option<String>,
    pub checksum_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgressPayload {
    /// "downloading" | "verifying" | "installing"
    pub phase: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: Option<f32>,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    html_url: String,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

fn err(code: &str, message: impl Into<String>) -> IpcError {
    let message = message.into();
    tracing::warn!(code, %message, "updater error");
    IpcError {
        code: code.to_string(),
        message,
    }
}

fn user_agent() -> String {
    format!("BitChord-Desktop/{CORE_VERSION}")
}

/// Parses `major.minor.patch` (ignores leading `v`/`V`, pre-release/build suffixes).
fn parse_version(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().map_or(Some(0), |p| p.parse().ok())?;
    let patch = parts.next().map_or(Some(0), |p| p.parse().ok())?;
    Some((major, minor, patch))
}

fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// Strict installer file name check: `BitChord_<ver>_x64-setup.exe`, no path components.
fn is_valid_installer_name(name: &str) -> bool {
    name.len() > INSTALLER_PREFIX.len() + INSTALLER_SUFFIX.len()
        && name.len() <= 128
        && name.starts_with(INSTALLER_PREFIX)
        && name.ends_with(INSTALLER_SUFFIX)
        && !name.contains("..")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '+'))
}

fn is_installer_asset(name: &str) -> bool {
    is_valid_installer_name(name)
}

/// Finds the hex digest for `file_name` in `SHA256SUMS.txt` content (`<hash>  <name>` per line).
fn find_checksum(sums: &str, file_name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let mut it = line.split_whitespace();
        let hash = it.next()?;
        let name = it.next()?.trim_start_matches('*');
        let valid = hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit());
        (valid && name.eq_ignore_ascii_case(file_name)).then(|| hash.to_ascii_lowercase())
    })
}

/// Fail-closed digest check against `SHA256SUMS.txt` content.
fn verify_digest(sums: &str, installer_name: &str, actual_hex: &str) -> Result<(), IpcError> {
    let expected = find_checksum(sums, installer_name)
        .ok_or_else(|| err("UPDATER_CHECKSUM", "Installer not listed in SHA256SUMS.txt."))?;
    if !actual_hex.eq_ignore_ascii_case(&expected) {
        return Err(err(
            "UPDATER_CHECKSUM",
            "Checksum mismatch: the downloaded installer was rejected.",
        ));
    }
    Ok(())
}

/// Only `https://github.com/<owner>/<repo>/releases/download/...` of the official repository.
fn is_official_release_url(raw: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(raw) else {
        return false;
    };
    let prefix = format!("/{REPO_OWNER}/{REPO_NAME}/releases/download/");
    url.scheme() == "https"
        && url.host_str() == Some("github.com")
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.path().starts_with(&prefix)
        && !url.path().contains("..")
}

/// Redirect targets: the official release path on github.com, or GitHub's asset CDN hosts.
fn is_allowed_redirect_url(raw: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(raw) else {
        return false;
    };
    if url.scheme() != "https" || !url.username().is_empty() || url.port().is_some() {
        return false;
    }
    match url.host_str().map(str::to_ascii_lowercase).as_deref() {
        Some("github.com") => is_official_release_url(raw),
        Some(h) => REDIRECT_CDN_HOSTS.contains(&h),
        None => false,
    }
}

fn build_client(timeout: Option<Duration>) -> Result<reqwest::Client, IpcError> {
    let policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            attempt.error("too many redirects")
        } else if is_allowed_redirect_url(attempt.url().as_str()) {
            attempt.follow()
        } else {
            attempt.error("redirect to disallowed host")
        }
    });
    let mut builder = reqwest::Client::builder()
        .user_agent(user_agent())
        .redirect(policy);
    if let Some(t) = timeout {
        builder = builder.timeout(t);
    }
    builder
        .build()
        .map_err(|e| err("UPDATER_ERROR", format!("HTTP client error: {e}")))
}

pub async fn check_for_update() -> Result<UpdateCheckResult, IpcError> {
    let url = format!("https://api.github.com/repos/{REPO_OWNER}/{REPO_NAME}/releases/latest");
    let client = build_client(Some(Duration::from_secs(10)))?;
    let resp = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| err("UPDATER_NETWORK", format!("Could not reach GitHub: {e}")))?;
    if !resp.status().is_success() {
        return Err(err(
            "UPDATER_NETWORK",
            format!("GitHub returned HTTP {}", resp.status()),
        ));
    }
    let release: GithubRelease = resp
        .json()
        .await
        .map_err(|e| err("UPDATER_PARSE", format!("Invalid release response: {e}")))?;

    let result = build_result(release);
    *LAST_CHECK.lock().unwrap_or_else(|p| p.into_inner()) = Some(result.clone());
    Ok(result)
}

fn build_result(release: GithubRelease) -> UpdateCheckResult {
    let latest_version = release.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
    let update_available = is_newer(&latest_version, CORE_VERSION);

    // Only assets whose URL points at the official repository are ever exposed/cached.
    let installer = release
        .assets
        .iter()
        .find(|a| is_installer_asset(&a.name) && is_official_release_url(&a.browser_download_url));
    let checksum = release.assets.iter().find(|a| {
        a.name.eq_ignore_ascii_case(CHECKSUM_ASSET_NAME)
            && is_official_release_url(&a.browser_download_url)
    });
    let release_url = if release
        .html_url
        .starts_with(&format!("https://github.com/{REPO_OWNER}/{REPO_NAME}/"))
    {
        release.html_url
    } else {
        format!("https://github.com/{REPO_OWNER}/{REPO_NAME}/releases")
    };

    UpdateCheckResult {
        current_version: CORE_VERSION.to_string(),
        latest_version,
        update_available,
        release_notes: release.body.filter(|b| !b.trim().is_empty()),
        release_url,
        installer_url: installer.map(|a| a.browser_download_url.clone()),
        installer_name: installer.map(|a| a.name.clone()),
        checksum_url: checksum.map(|a| a.browser_download_url.clone()),
    }
}

/// Validated, install-ready request derived from a cached check result. Fail-closed.
#[derive(Debug, PartialEq, Eq)]
struct InstallRequest {
    installer_url: String,
    installer_name: String,
    checksum_url: String,
}

fn resolve_install_request(cached: Option<&UpdateCheckResult>) -> Result<InstallRequest, IpcError> {
    let c = cached.ok_or_else(|| {
        err("UPDATER_NO_CHECK", "Check for updates before installing.")
    })?;
    if !c.update_available {
        return Err(err("UPDATER_NO_UPDATE", "No newer version is available."));
    }
    let installer_url = c
        .installer_url
        .clone()
        .ok_or_else(|| err("UPDATER_INVALID_URL", "No installer in the release."))?;
    let installer_name = c
        .installer_name
        .clone()
        .ok_or_else(|| err("UPDATER_INVALID_NAME", "No installer in the release."))?;
    let checksum_url = c.checksum_url.clone().ok_or_else(|| {
        err(
            "UPDATER_CHECKSUM",
            "Release has no SHA256SUMS.txt; refusing to install an unverified update.",
        )
    })?;
    if !is_official_release_url(&installer_url) {
        return Err(err("UPDATER_INVALID_URL", "Installer URL is not from the official repository."));
    }
    if !is_official_release_url(&checksum_url) {
        return Err(err("UPDATER_INVALID_URL", "Checksum URL is not from the official repository."));
    }
    if !is_valid_installer_name(&installer_name) {
        return Err(err("UPDATER_INVALID_NAME", "Unexpected installer file name."));
    }
    Ok(InstallRequest {
        installer_url,
        installer_name,
        checksum_url,
    })
}

/// Returns an error if `downloaded` bytes exceed the cap.
fn enforce_size_cap(downloaded: u64, max: u64) -> Result<(), IpcError> {
    if downloaded > max {
        Err(err(
            "UPDATER_TOO_LARGE",
            format!("Download exceeds the maximum allowed size ({max} bytes)."),
        ))
    } else {
        Ok(())
    }
}

struct DownloadGuard;
impl Drop for DownloadGuard {
    fn drop(&mut self) {
        DOWNLOAD_IN_PROGRESS.store(false, Ordering::SeqCst);
    }
}

fn emit_progress(app: &AppHandle, phase: &str, downloaded: u64, total: Option<u64>) {
    let percent = total
        .filter(|t| *t > 0)
        .map(|t| ((downloaded as f64 / t as f64) * 100.0).min(100.0) as f32);
    let _ = app.emit(
        PROGRESS_EVENT,
        UpdateProgressPayload {
            phase: phase.to_string(),
            downloaded_bytes: downloaded,
            total_bytes: total,
            percent,
        },
    );
}

async fn download_file(
    app: &AppHandle,
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
) -> Result<(), IpcError> {
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| err("UPDATER_NETWORK", format!("Download failed: {e}")))?;
    if !resp.status().is_success() {
        return Err(err(
            "UPDATER_NETWORK",
            format!("Download returned HTTP {}", resp.status()),
        ));
    }
    let total = resp.content_length();
    if let Some(t) = total {
        enforce_size_cap(t, MAX_DOWNLOAD_BYTES)?;
    }
    let mut file = tokio::fs::File::create(dest)
        .await
        .map_err(|e| err("UPDATER_IO", format!("Cannot create temp file: {e}")))?;
    let mut stream = resp.bytes_stream();
    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut last_percent: i32 = -1;
    emit_progress(app, "downloading", 0, total);
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| err("UPDATER_NETWORK", format!("Download interrupted: {e}")))?;
        downloaded += chunk.len() as u64;
        enforce_size_cap(downloaded, MAX_DOWNLOAD_BYTES)?;
        file.write_all(&chunk)
            .await
            .map_err(|e| err("UPDATER_IO", format!("Write failed: {e}")))?;
        let pct = total
            .filter(|t| *t > 0)
            .map_or(-1, |t| (downloaded * 100 / t) as i32);
        if last_emit.elapsed() >= Duration::from_millis(100) || pct > last_percent {
            emit_progress(app, "downloading", downloaded, total);
            last_emit = Instant::now();
            last_percent = pct;
        }
    }
    file.flush()
        .await
        .map_err(|e| err("UPDATER_IO", format!("Flush failed: {e}")))?;
    emit_progress(app, "downloading", downloaded, total.or(Some(downloaded)));
    Ok(())
}

async fn sha256_of_file(path: &Path) -> Result<String, IpcError> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || -> std::io::Result<String> {
        use std::io::Read;
        let mut f = std::fs::File::open(path)?;
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        Ok(hex::encode(hasher.finalize()))
    })
    .await
    .map_err(|e| err("UPDATER_IO", format!("Hash task failed: {e}")))?
    .map_err(|e| err("UPDATER_IO", format!("Cannot hash installer: {e}")))
}

/// Removes any stale `.exe` files left in the update directory.
async fn clean_stale_installers(dir: &Path) {
    if let Ok(mut rd) = tokio::fs::read_dir(dir).await {
        while let Ok(Some(entry)) = rd.next_entry().await {
            let p = entry.path();
            let is_exe = p
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
            if is_exe {
                let _ = tokio::fs::remove_file(&p).await;
            }
        }
    }
}

async fn fetch_checksums(client: &reqwest::Client, url: &str) -> Result<String, IpcError> {
    let resp = client
        .get(url)
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| err("UPDATER_NETWORK", format!("Checksum download failed: {e}")))?;
    if resp
        .content_length()
        .is_some_and(|l| l > MAX_CHECKSUM_BYTES as u64)
    {
        return Err(err("UPDATER_CHECKSUM", "SHA256SUMS.txt is unexpectedly large."));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| err("UPDATER_NETWORK", format!("Checksum read failed: {e}")))?;
    if bytes.len() > MAX_CHECKSUM_BYTES {
        return Err(err("UPDATER_CHECKSUM", "SHA256SUMS.txt is unexpectedly large."));
    }
    String::from_utf8(bytes.to_vec())
        .map_err(|_| err("UPDATER_CHECKSUM", "SHA256SUMS.txt is not valid UTF-8."))
}

/// Installs the update last returned by [`check_for_update`]. Takes no caller-supplied URLs.
pub async fn download_and_install_update(app: AppHandle) -> Result<(), IpcError> {
    let req = {
        let guard = LAST_CHECK.lock().unwrap_or_else(|p| p.into_inner());
        resolve_install_request(guard.as_ref())?
    };
    if DOWNLOAD_IN_PROGRESS
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err(err("UPDATER_BUSY", "An update download is already in progress."));
    }
    let _guard = DownloadGuard;

    let dir = std::env::temp_dir().join("BitChord-Update");
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| err("UPDATER_IO", format!("Cannot create temp dir: {e}")))?;
    clean_stale_installers(&dir).await;
    let installer_path = dir.join(&req.installer_name);
    let client = build_client(None)?;

    // Fetch the expected digest first: fail-closed before downloading anything large.
    emit_progress(&app, "verifying", 0, None);
    let sums = fetch_checksums(&client, &req.checksum_url).await?;
    if find_checksum(&sums, &req.installer_name).is_none() {
        return Err(err("UPDATER_CHECKSUM", "Installer not listed in SHA256SUMS.txt."));
    }

    if let Err(e) = download_file(&app, &client, &req.installer_url, &installer_path).await {
        let _ = tokio::fs::remove_file(&installer_path).await;
        return Err(e);
    }

    emit_progress(&app, "verifying", 0, None);
    let verify = async {
        let actual = sha256_of_file(&installer_path).await?;
        verify_digest(&sums, &req.installer_name, &actual)
    };
    if let Err(e) = verify.await {
        let _ = tokio::fs::remove_file(&installer_path).await;
        return Err(e);
    }

    emit_progress(&app, "installing", 0, None);
    let mut cmd = std::process::Command::new(&installer_path);
    cmd.args(["/SILENT", "/SP-", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP so the installer outlives this process.
        cmd.creation_flags(0x0000_0008 | 0x0000_0200);
    }
    if let Err(e) = cmd.spawn() {
        let _ = tokio::fs::remove_file(&installer_path).await;
        return Err(err("UPDATER_LAUNCH", format!("Could not launch installer: {e}")));
    }

    if let Some(state) = app.try_state::<AppState>() {
        state.engine.shutdown_discord_rpc();
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    app.exit(0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD_URL: &str =
        "https://github.com/RifqiNabil-dev/BitChord-Desktop/releases/download/v9.0.0/BitChord_9.0.0_x64-setup.exe";
    const GOOD_SUMS: &str =
        "https://github.com/RifqiNabil-dev/BitChord-Desktop/releases/download/v9.0.0/SHA256SUMS.txt";

    fn cached(installer: Option<&str>, checksum: Option<&str>) -> UpdateCheckResult {
        UpdateCheckResult {
            current_version: "0.1.0".into(),
            latest_version: "9.0.0".into(),
            update_available: true,
            release_notes: None,
            release_url: String::new(),
            installer_url: installer.map(String::from),
            installer_name: Some("BitChord_9.0.0_x64-setup.exe".into()),
            checksum_url: checksum.map(String::from),
        }
    }

    #[test]
    fn semver_numeric_comparison() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("v0.10.0", "0.9.9"));
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.1.1"));
        assert!(!is_newer("0.9.0", "0.10.0"));
        assert!(!is_newer("garbage", "0.1.0"));
        assert_eq!(parse_version("V1.2.3-beta.1"), Some((1, 2, 3)));
    }

    #[test]
    fn installer_asset_matching() {
        assert!(is_installer_asset("BitChord_0.2.0_x64-setup.exe"));
        assert!(!is_installer_asset("BitChord_0.2.0_x64.msi"));
        assert!(!is_installer_asset("SHA256SUMS.txt"));
    }

    #[test]
    fn parses_sha256sums() {
        let h = "a".repeat(64);
        let h2 = "B".repeat(64);
        let sums = format!("{h}  BitChord_0.1.0_x64-setup.exe\n{h2} *BitChord_0.2.0_x64-setup.exe\n");
        assert_eq!(find_checksum(&sums, "BitChord_0.1.0_x64-setup.exe"), Some(h));
        assert_eq!(
            find_checksum(&sums, "bitchord_0.2.0_x64-setup.exe"),
            Some("b".repeat(64))
        );
        assert_eq!(find_checksum(&sums, "missing.exe"), None);
        assert_eq!(find_checksum("short  x_x64-setup.exe", "x_x64-setup.exe"), None);
    }

    #[test]
    fn official_url_only() {
        assert!(is_official_release_url(GOOD_URL));
        // Other GitHub repository.
        assert!(!is_official_release_url(
            "https://github.com/evil/repo/releases/download/v1.0.0/BitChord_1.0.0_x64-setup.exe"
        ));
        // Same repo, but not a release download.
        assert!(!is_official_release_url(
            "https://github.com/RifqiNabil-dev/BitChord-Desktop/raw/main/x.exe"
        ));
        // Repo-prefix lookalike, http, userinfo, port, lookalike hosts, traversal.
        assert!(!is_official_release_url(
            "https://github.com/RifqiNabil-dev/BitChord-Desktop-evil/releases/download/v1/x.exe"
        ));
        assert!(!is_official_release_url(&GOOD_URL.replace("https", "http")));
        assert!(!is_official_release_url(&GOOD_URL.replace("github.com", "evil@github.com")));
        assert!(!is_official_release_url(&GOOD_URL.replace("github.com", "github.com:444")));
        assert!(!is_official_release_url("https://github.com.evil.com/RifqiNabil-dev/BitChord-Desktop/releases/download/a"));
        assert!(!is_official_release_url("https://objects.githubusercontent.com/x"));
        assert!(!is_official_release_url(
            "https://github.com/RifqiNabil-dev/BitChord-Desktop/releases/download/../../../evil/x.exe"
        ));
    }

    #[test]
    fn redirect_allow_list() {
        assert!(is_allowed_redirect_url(GOOD_URL));
        assert!(is_allowed_redirect_url("https://objects.githubusercontent.com/x"));
        assert!(is_allowed_redirect_url("https://release-assets.githubusercontent.com/x"));
        assert!(!is_allowed_redirect_url("http://objects.githubusercontent.com/x"));
        assert!(!is_allowed_redirect_url("https://github.com/evil/repo/releases/download/v1/x.exe"));
        assert!(!is_allowed_redirect_url("https://evil.com/github.com"));
        assert!(!is_allowed_redirect_url("https://githubusercontent.com.evil.com/x"));
    }

    #[test]
    fn installer_name_validation() {
        assert!(is_valid_installer_name("BitChord_1.2.3_x64-setup.exe"));
        assert!(is_valid_installer_name("BitChord_1.2.3-beta.1_x64-setup.exe"));
        for bad in [
            "../BitChord_1.0.0_x64-setup.exe",
            "BitChord_1.0.0/../x_x64-setup.exe",
            "dir/BitChord_1.0.0_x64-setup.exe",
            "dir\\BitChord_1.0.0_x64-setup.exe",
            "BitChord_..1_x64-setup.exe",
            "BitChord_1.0.0_x64-setup.exe\0.txt",
            "BitChord_1.0.0\0_x64-setup.exe",
            "Other_1.0.0_x64-setup.exe",
            "BitChord_1.0.0_x64-setup.msi",
            "BitChord__x64-setup.exe",
            "C:BitChord_1.0.0_x64-setup.exe",
            "",
        ] {
            assert!(!is_valid_installer_name(bad), "should reject {bad:?}");
        }
    }

    #[test]
    fn rejects_foreign_repo_assets_in_release() {
        let release = GithubRelease {
            tag_name: "v9.0.0".into(),
            body: None,
            html_url: "https://evil.example/x".into(),
            assets: vec![
                GithubAsset {
                    name: "BitChord_9.0.0_x64-setup.exe".into(),
                    browser_download_url:
                        "https://github.com/evil/repo/releases/download/v1.0.0/BitChord_1.0.0_x64-setup.exe"
                            .into(),
                },
                GithubAsset {
                    name: "SHA256SUMS.txt".into(),
                    browser_download_url: GOOD_SUMS.into(),
                },
            ],
        };
        let r = build_result(release);
        assert!(r.installer_url.is_none());
        assert!(r.release_url.starts_with("https://github.com/RifqiNabil-dev/BitChord-Desktop/"));
        assert!(resolve_install_request(Some(&r)).is_err());
    }

    #[test]
    fn install_request_fail_closed() {
        // Happy path.
        let ok = cached(Some(GOOD_URL), Some(GOOD_SUMS));
        assert!(resolve_install_request(Some(&ok)).is_ok());
        // No prior check.
        assert!(resolve_install_request(None).is_err());
        // Missing checksum URL => refuse.
        let no_sum = cached(Some(GOOD_URL), None);
        assert_eq!(resolve_install_request(Some(&no_sum)).unwrap_err().code, "UPDATER_CHECKSUM");
        // Foreign installer / checksum URL.
        let evil = "https://github.com/evil/repo/releases/download/v1.0.0/BitChord_1.0.0_x64-setup.exe";
        assert!(resolve_install_request(Some(&cached(Some(evil), Some(GOOD_SUMS)))).is_err());
        assert!(resolve_install_request(Some(&cached(Some(GOOD_URL), Some(evil)))).is_err());
        // Bad name.
        let mut bad = cached(Some(GOOD_URL), Some(GOOD_SUMS));
        bad.installer_name = Some("..\\evil.exe".into());
        assert!(resolve_install_request(Some(&bad)).is_err());
        // No update available.
        let mut none = cached(Some(GOOD_URL), Some(GOOD_SUMS));
        none.update_available = false;
        assert!(resolve_install_request(Some(&none)).is_err());
    }

    #[test]
    fn digest_verification_fail_closed() {
        let name = "BitChord_9.0.0_x64-setup.exe";
        let h = "ab".repeat(32);
        let sums = format!("{h}  {name}\n");
        assert!(verify_digest(&sums, name, &h).is_ok());
        assert!(verify_digest(&sums, name, &h.to_uppercase()).is_ok());
        // Mismatch.
        let other = "cd".repeat(32);
        assert_eq!(verify_digest(&sums, name, &other).unwrap_err().code, "UPDATER_CHECKSUM");
        // Name missing from SHA256SUMS.txt.
        assert!(verify_digest(&sums, "BitChord_8.0.0_x64-setup.exe", &h).is_err());
        assert!(verify_digest("", name, &h).is_err());
    }

    #[test]
    fn size_cap_enforced() {
        assert!(enforce_size_cap(MAX_DOWNLOAD_BYTES, MAX_DOWNLOAD_BYTES).is_ok());
        let e = enforce_size_cap(MAX_DOWNLOAD_BYTES + 1, MAX_DOWNLOAD_BYTES).unwrap_err();
        assert_eq!(e.code, "UPDATER_TOO_LARGE");
        assert_eq!(MAX_DOWNLOAD_BYTES, 250 * 1024 * 1024);
    }
}
</file>

<file path="src-tauri/capabilities/default.json">
{
  "$schema": "../gen/schemas/desktop-schema.json",
  "identifier": "default",
  "description": "Default capabilities for BitChord Desktop main window",
  "windows": ["main"],
  "permissions": [
    "core:default",
    "core:window:allow-show",
    "core:window:allow-set-focus",
    "core:window:allow-minimize",
    "core:window:allow-maximize",
    "core:window:allow-is-maximized",
    "core:window:allow-toggle-maximize",
    "core:window:allow-close",
    "core:window:allow-start-dragging",
    "core:event:default"
  ]
}
</file>

<file path="src-tauri/src/state.rs">
use std::sync::Arc;

use serde::Serialize;

use bitchord_core::addons::redact_sensitive_urls;
use bitchord_core::apple_music::AppleMusicClient;
use bitchord_core::listen_together::ListenTogetherManager;
use bitchord_core::{CoreError, PlayerEngine};

/// Shared application state managed by Tauri.
pub struct AppState {
    pub engine: Arc<PlayerEngine>,
    pub listen_together: Arc<ListenTogetherManager>,
    pub apple_music: AppleMusicClient,
}

/// Serializable IPC error boundary mapped from `bitchord_core::CoreError`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IpcError {
    pub code: String,
    pub message: String,
}

impl From<CoreError> for IpcError {
    fn from(err: CoreError) -> Self {
        let code = err.code().to_string();
        let redacted_raw = redact_sensitive_urls(&err.to_string());
        tracing::error!(code = %code, error = %redacted_raw, "IPC command failed");

        let message = match err {
            CoreError::Storage(_) => "Local database operation failed.".to_string(),
            CoreError::Network(_) => {
                "Network request failed. Check your connection or endpoint URL.".to_string()
            }
            CoreError::InvalidInput(_) | CoreError::LosslessUnavailable(_) => err.to_string(),
            _ => redacted_raw,
        };

        Self { code, message }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_error_sanitizes_storage_and_redacts_addon_urls() {
        let dir_path = std::env::temp_dir();
        let storage_err = match bitchord_core::storage::Database::open(&dir_path) {
            Err(err) => err,
            Ok(_) => panic!("opening a directory as SQLite file should fail with storage error"),
        };
        let ipc_storage = IpcError::from(storage_err);
        assert_eq!(ipc_storage.code, "STORAGE_ERROR");
        assert_eq!(ipc_storage.message, "Local database operation failed.");
        assert!(!ipc_storage.message.contains(&dir_path.to_string_lossy().to_string()));

        let addon_err = CoreError::Addon(
            "Upstream failed at https://addon.example.com/private-token-99/stream/123?api_key=secret".to_string(),
        );
        let ipc_addon = IpcError::from(addon_err);
        assert_eq!(ipc_addon.code, "ADDON_ERROR");
        assert!(!ipc_addon.message.contains("private-token-99"));
        assert!(!ipc_addon.message.contains("api_key=secret"));
        assert!(ipc_addon.message.contains("https://addon.example.com/<redacted>"));

        let invalid_input = IpcError::from(CoreError::InvalidInput("Room code must look like BC-XXXX".to_string()));
        assert_eq!(invalid_input.code, "INVALID_INPUT");
        assert_eq!(invalid_input.message, "Invalid input: Room code must look like BC-XXXX");

        let lossless = IpcError::from(CoreError::LosslessUnavailable("No lossless match".to_string()));
        assert_eq!(lossless.code, "LOSSLESS_UNAVAILABLE");
        assert_eq!(lossless.message, "No lossless match");
    }
}
</file>

<file path="src-tauri/src/webview_solver.rs">
use std::borrow::Cow;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tokio::sync::oneshot;
use uuid::Uuid;

use bitchord_core::innertube::cipher::{
    is_allowed_player_js_url, patch_player_js_exports_detailed, redact_sensitive_log_str,
};
use bitchord_core::innertube::{
    WebRemixSolveRequest, WebRemixSolveResult, WebRemixSolver, WEB_USER_AGENT,
};
use bitchord_core::{CoreError, CoreResult};

const SOLVER_WINDOW_LABEL: &str = "ytm-web-remix-solver";
const SOLVER_BOOTSTRAP_URL: &str = "https://www.youtube.com/robots.txt";
const SOLVER_RESULT_HOST: &str = "bitchord-solver.invalid";
const SOLVER_ALLOWED_HOSTS: &[&str] = &[
    "www.youtube.com",
    "music.youtube.com",
    "youtube.com",
    "www.gstatic.com",
    "www.google.com",
    "jnn-pa.googleapis.com",
];
const MAX_RESULT_URL_LEN: usize = 256 * 1024;
const PAGE_LOAD_TIMEOUT: Duration = Duration::from_secs(10);
const EVAL_TIMEOUT: Duration = Duration::from_secs(12);
const IDLE_CLOSE_TIMEOUT: Duration = Duration::from_secs(90);

const BOTGUARD_CREATE_URL: &str = "https://www.youtube.com/api/jnn/v1/Create";
const BOTGUARD_GENERATE_IT_URL: &str = "https://www.youtube.com/api/jnn/v1/GenerateIT";
const BOTGUARD_API_KEY: &str = "AIzaSyDyT5W0Jh49F30Pqqtyfdf7pDLFKLJoAnw";
const BOTGUARD_REQUEST_KEY: &str = "O43z0dpjhgX20SCx4KAo";
const INTEGRITY_MARGIN: Duration = Duration::from_secs(600);
const MAX_SOLVER_REDIRECTS: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SolverNavAction {
    ResultPayload,
    Allow,
    Block,
}

fn classify_solver_navigation(url: &Url) -> SolverNavAction {
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return SolverNavAction::Block;
    }
    let Some(host) = url.host_str() else {
        return SolverNavAction::Block;
    };
    let normalized = host.trim_end_matches('.').to_ascii_lowercase();
    if normalized == SOLVER_RESULT_HOST {
        return SolverNavAction::ResultPayload;
    }
    if SOLVER_ALLOWED_HOSTS
        .iter()
        .any(|allowed| normalized == *allowed)
    {
        SolverNavAction::Allow
    } else {
        SolverNavAction::Block
    }
}

fn is_allowed_solver_redirect_target(url: &Url) -> bool {
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return false;
    }
    url.host_str()
        .is_some_and(|host| SOLVER_ALLOWED_HOSTS.contains(&host))
}

fn solver_redirect_policy() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() > MAX_SOLVER_REDIRECTS {
            return attempt.error("too many redirects");
        }
        if is_allowed_solver_redirect_target(attempt.url()) {
            attempt.follow()
        } else {
            attempt.error("disallowed solver redirect target")
        }
    })
}

fn parse_result_url(url: &Url) -> Option<(u64, Cow<'_, str>, Cow<'_, str>)> {
    let mut id: Option<u64> = None;
    let mut nonce: Option<Cow<'_, str>> = None;
    let mut payload: Option<Cow<'_, str>> = None;
    for (k, v) in url.query_pairs() {
        match k.as_ref() {
            "id" => id = v.parse::<u64>().ok(),
            "nonce" => {
                if !v.is_empty() {
                    nonce = Some(v);
                }
            }
            "payload" => {
                if !v.is_empty() {
                    payload = Some(v);
                }
            }
            _ => {}
        }
    }
    Some((id?, nonce?, payload?))
}

fn handle_solver_result_navigation(state: &Mutex<InnerState>, url: &Url) {
    if url.as_str().len() > MAX_RESULT_URL_LEN {
        tracing::warn!("Dropped oversized WebView2 solver result payload");
        return;
    }
    let Some((id, nonce, payload_b64)) = parse_result_url(url) else {
        return;
    };

    // Validate (id, nonce) BEFORE removing the pending entry and BEFORE decoding Base64/JSON.
    let call = {
        let mut st = state.lock().expect("solver state lock poisoned");
        let Some(existing) = st.pending.get(&id) else {
            return;
        };
        if existing.nonce != nonce.as_ref() {
            tracing::warn!(id, "Dropped WebView2 solver payload with mismatched nonce");
            return;
        }
        st.pending.remove(&id)
    };

    let Some(call) = call else {
        return;
    };

    let decoded = base64_decode_lenient(payload_b64.as_ref()).and_then(|bytes| {
        serde_json::from_slice::<Value>(&bytes).map_err(|e| format!("payload json: {e}"))
    });
    let res = match decoded {
        Ok(val) => {
            if val.get("ok").and_then(Value::as_bool) == Some(true) {
                Ok(val.get("value").cloned().unwrap_or(Value::Null))
            } else {
                let raw_err = val
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("solver JS error");
                Err(sanitize_log_str(raw_err, 120))
            }
        }
        Err(e) => Err(e),
    };
    let _ = call.tx.send(res);
}

fn sanitize_log_str(raw: &str, max_chars: usize) -> String {
    redact_sensitive_log_str(raw, max_chars)
}

fn sanitize_log_error(err: &CoreError) -> String {
    sanitize_log_str(&err.to_string(), 200)
}

fn base64_decode_lenient(input: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u8 = 0;
    for b in input.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'=' || b == b'.' {
            break;
        }
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return Err("invalid base64 character".to_string()),
        };
        buf = (buf << 6) | u32::from(val);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

#[cfg(test)]
fn base64url_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity((bytes.len() * 4).div_ceil(3));
    let mut i = 0;
    while i < bytes.len() {
        let b0 = bytes[i];
        let b1 = if i + 1 < bytes.len() { bytes[i + 1] } else { 0 };
        let b2 = if i + 2 < bytes.len() { bytes[i + 2] } else { 0 };
        let triple = (u32::from(b0) << 16) | (u32::from(b1) << 8) | u32::from(b2);
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if i + 1 < bytes.len() {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        }
        if i + 2 < bytes.len() {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        }
        i += 3;
    }
    out
}

fn descramble_challenge(scrambled: &str) -> Result<String, String> {
    let bytes = base64_decode_lenient(scrambled)?;
    let unshifted: Vec<u8> = bytes.into_iter().map(|b| b.wrapping_add(97)).collect();
    String::from_utf8(unshifted).map_err(|_| "invalid utf-8 in challenge".to_string())
}

fn first_string_in_array(val: Option<&Value>) -> Value {
    val.and_then(Value::as_array)
        .and_then(|arr| arr.iter().find_map(Value::as_str))
        .map(|s| Value::String(s.to_string()))
        .unwrap_or(Value::Null)
}

fn parse_challenge_data(raw: &str) -> Result<Value, String> {
    let scrambled: Value =
        serde_json::from_str(raw).map_err(|e| format!("challenge json: {e}"))?;
    let arr = scrambled
        .as_array()
        .ok_or_else(|| "challenge root is not array".to_string())?;

    let decoded_storage: Value;
    let challenge_arr = if let Some(s) = arr.get(1).and_then(Value::as_str) {
        let descrambled = descramble_challenge(s)?;
        decoded_storage = serde_json::from_str(&descrambled)
            .map_err(|e| format!("descrambled challenge json: {e}"))?;
        decoded_storage
            .as_array()
            .ok_or_else(|| "descrambled challenge is not array".to_string())?
    } else {
        arr.first()
            .and_then(Value::as_array)
            .ok_or_else(|| "unscrambled challenge is not array".to_string())?
    };

    let message_id = challenge_arr
        .first()
        .and_then(Value::as_str)
        .ok_or_else(|| "missing challenge messageId".to_string())?;
    let interpreter_hash = challenge_arr
        .get(3)
        .and_then(Value::as_str)
        .ok_or_else(|| "missing challenge interpreterHash".to_string())?;
    let program = challenge_arr
        .get(4)
        .and_then(Value::as_str)
        .ok_or_else(|| "missing challenge program".to_string())?;
    let global_name = challenge_arr
        .get(5)
        .and_then(Value::as_str)
        .ok_or_else(|| "missing challenge globalName".to_string())?;
    let client_experiments_state_blob = challenge_arr
        .get(7)
        .and_then(Value::as_str)
        .unwrap_or("");

    Ok(json!({
        "messageId": message_id,
        "interpreterJavascript": {
            "privateDoNotAccessOrElseSafeScriptWrappedValue": first_string_in_array(challenge_arr.get(1)),
            "privateDoNotAccessOrElseTrustedResourceUrlWrappedValue": first_string_in_array(challenge_arr.get(2)),
        },
        "interpreterHash": interpreter_hash,
        "program": program,
        "globalName": global_name,
        "clientExperimentsStateBlob": client_experiments_state_blob,
    }))
}

fn parse_integrity_token_data(raw: &str) -> Result<(Vec<u8>, u64), String> {
    let val: Value =
        serde_json::from_str(raw).map_err(|e| format!("integrity token json: {e}"))?;
    let arr = val
        .as_array()
        .ok_or_else(|| "integrity token root is not array".to_string())?;
    let b64 = arr
        .first()
        .and_then(Value::as_str)
        .ok_or_else(|| "missing integrity token bytes".to_string())?;
    let ttl_secs = arr
        .get(1)
        .and_then(Value::as_u64)
        .ok_or_else(|| "missing integrity token ttl".to_string())?;
    let bytes = base64_decode_lenient(b64)?;
    Ok((bytes, ttl_secs))
}

const PO_TOKEN_AND_BRIDGE_JS: &str = r#"(function () {
  if (window.__bc_harness_ready) { return; }

  window.__bc_webPoSignalOutput = null;
  window.__bc_poTokenMinter = null;
  window.__bc_n = null;
  window.__bc_s = null;
  window.__bc_patch_err = null;

  window.__bc_redact = function (e, tok) {
    var m = String(e && e.message ? e.message : e);
    if (tok) { m = m.split(tok).join("[redacted]"); }
    return m
      .replace(/\b(?:https?|wss?):\/\/[^\s"'<>]+/gi, "[redacted]")
      .replace(/\bSAPISIDHASH\s+\S+/gi, "[redacted]")
      .replace(/["']?\b(?:sig|signature|pot|po_?token|key|n|s|sp|cookies?|sapisid|apisid|hsid|ssid|sid|__secure-[13]p(?:apisid|sid[a-z0-9_-]*)|authorization|sapisidhash|visitordata|visitor_data)\b["']?\s*[:=]\s*(?:"[^"]*"|'[^']*'|[^\s,;'"&}\]]+)/gi, "[redacted]")
      .slice(0, 120);
  };

  window.__bc_send = function (id, nonce, obj) {
    try {
      var bytes = new TextEncoder().encode(JSON.stringify(obj));
      var bin = "";
      for (var i = 0; i < bytes.length; i++) {
        bin += String.fromCharCode(bytes[i]);
      }
      var b64 = btoa(bin).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
      window.location.href = "https://bitchord-solver.invalid/result?id=" + id + "&nonce=" + encodeURIComponent(nonce) + "&payload=" + b64;
    } catch (_) {}
  };

  function loadBotGuard(challengeData) {
    var bgVm = window[challengeData.globalName];
    var bgProgram = challengeData.program;
    var bgVmFunctions = null;

    if (!bgVm) throw new Error("[BotGuardClient]: VM not found in the global object");
    if (!bgVm.a) throw new Error("[BotGuardClient]: Could not load program");

    var vmFunctionsCallback = function (
      asyncSnapshotFunction,
      shutdownFunction,
      passEventFunction,
      checkCameraFunction
    ) {
      bgVmFunctions = {
        asyncSnapshotFunction: asyncSnapshotFunction,
        shutdownFunction: shutdownFunction,
        passEventFunction: passEventFunction,
        checkCameraFunction: checkCameraFunction
      };
    };

    bgVm.a(bgProgram, vmFunctionsCallback, true, undefined, function () {}, [[], []]);

    return new Promise(function (resolve, reject) {
      var attempts = 0;
      var maxAttempts = 10000;
      var timer = setInterval(function () {
        if (bgVmFunctions && bgVmFunctions.asyncSnapshotFunction) {
          clearInterval(timer);
          resolve({ vmFunctions: bgVmFunctions, vm: bgVm, program: bgProgram });
        } else if (attempts >= maxAttempts) {
          clearInterval(timer);
          reject(new Error("[BotGuardClient]: Timeout waiting for asyncSnapshotFunction"));
        }
        attempts++;
      }, 1);
    });
  }

  function snapshot(botguard, args) {
    return new Promise(function (resolve, reject) {
      if (!botguard.vmFunctions || !botguard.vmFunctions.asyncSnapshotFunction) {
        return reject(new Error("[BotGuardClient]: Async snapshot function not found"));
      }
      try {
        botguard.vmFunctions.asyncSnapshotFunction(
          function (response) { resolve(response); },
          [args.contentBinding, args.signedTimestamp, args.webPoSignalOutput, args.skipPrivacyBuffer]
        );
      } catch (e) {
        reject(new Error("[BotGuardClient]: Snapshot failed: " + window.__bc_redact(e)));
      }
    });
  }

  window.__bc_runBotGuard = function (challengeData) {
    var interp = challengeData && challengeData.interpreterJavascript
      ? challengeData.interpreterJavascript.privateDoNotAccessOrElseSafeScriptWrappedValue
      : null;
    if (interp) {
      (new Function(interp))();
    } else {
      throw new Error("[BotGuardClient]: Could not load VM - no interpreter JavaScript");
    }

    var webPoSignalOutput = [];
    return loadBotGuard({
      globalName: challengeData.globalName,
      program: challengeData.program
    }).then(function (botguard) {
      return snapshot(botguard, { webPoSignalOutput: webPoSignalOutput });
    }).then(function (botguardResponse) {
      window.__bc_webPoSignalOutput = webPoSignalOutput;
      return botguardResponse;
    });
  };

  window.__bc_createPoTokenMinter = async function (integrityBytes) {
    var output = window.__bc_webPoSignalOutput;
    var getMinter = output && output[0];
    if (typeof getMinter !== "function") {
      throw new Error("PMD:Invalid - webPoSignalOutput[0] is not a function");
    }
    var minterResult = getMinter(new Uint8Array(integrityBytes));
    var mintCallback = (minterResult && typeof minterResult.then === "function")
      ? await minterResult
      : minterResult;
    if (typeof mintCallback !== "function") {
      throw new Error("APF:Invalid - mintCallback is not a function");
    }
    window.__bc_poTokenMinter = mintCallback;
  };

  window.__bc_obtainPoToken = async function (identifierBytes) {
    if (!window.__bc_poTokenMinter) {
      throw new Error("MNT:NotInit - poTokenMinter was not initialized");
    }
    var mintResult = window.__bc_poTokenMinter(new Uint8Array(identifierBytes));
    var result = (mintResult && typeof mintResult.then === "function")
      ? await mintResult
      : mintResult;
    if (!(result instanceof Uint8Array)) {
      throw new Error("ODM:Invalid - result is not Uint8Array");
    }
    var bin = "";
    for (var i = 0; i < result.length; i++) {
      bin += String.fromCharCode(result[i]);
    }
    return btoa(bin).replace(/\+/g, "-").replace(/\//g, "_");
  };

  window.__bc_harness_ready = true;
})();"#;

struct PendingCall {
    nonce: String,
    tx: oneshot::Sender<Result<Value, String>>,
}

#[derive(Default)]
struct InnerState {
    pending: HashMap<u64, PendingCall>,
    page_loaded_tx: Option<oneshot::Sender<()>>,
    harness_loaded: bool,
    loaded_player_js_url: Option<String>,
    minter_expires_at: Option<Instant>,
    cached_po_token: Option<(String, String, Instant)>,
}

fn commit_loaded_player_js(
    state: &Mutex<InnerState>,
    generation: &AtomicU64,
    expected_gen: u64,
    player_js_url: String,
) -> CoreResult<()> {
    let mut st = state.lock().expect("solver state lock poisoned");
    if generation.load(Ordering::SeqCst) != expected_gen {
        return Err(CoreError::InnerTube(
            "WebView2 solver aborted due to shutdown".to_string(),
        ));
    }
    st.loaded_player_js_url = Some(player_js_url);
    Ok(())
}

fn commit_minter_expiry(
    state: &Mutex<InnerState>,
    generation: &AtomicU64,
    expected_gen: u64,
    expires_at: Instant,
) -> CoreResult<()> {
    let mut st = state.lock().expect("solver state lock poisoned");
    if generation.load(Ordering::SeqCst) != expected_gen {
        return Err(CoreError::InnerTube(
            "WebView2 solver aborted due to shutdown".to_string(),
        ));
    }
    st.minter_expires_at = Some(expires_at);
    Ok(())
}

fn commit_po_token(
    state: &Mutex<InnerState>,
    generation: &AtomicU64,
    expected_gen: u64,
    session_id: String,
    token: String,
    fallback_ttl: Duration,
) -> CoreResult<()> {
    let mut st = state.lock().expect("solver state lock poisoned");
    if generation.load(Ordering::SeqCst) != expected_gen {
        return Err(CoreError::InnerTube(
            "WebView2 solver aborted due to shutdown".to_string(),
        ));
    }
    let expires_at = st
        .minter_expires_at
        .unwrap_or_else(|| Instant::now() + fallback_ttl);
    st.cached_po_token = Some((session_id, token, expires_at));
    Ok(())
}

/// Lazy, auto-closing hidden WebView2 solver for `WEB_REMIX` Premium playback.
///
/// Zero WebView2 instances are created until an authenticated Premium account actually resolves a
/// `WEB_REMIX` stream (`itag 141` / `774`). After solving, an idle timer destroys the hidden window
/// after 90 seconds of inactivity, and `shutdown()` releases it immediately on logout/quit.
pub struct WebView2RemixSolver {
    app: AppHandle,
    http: reqwest::Client,
    solve_lock: Arc<tokio::sync::Mutex<()>>,
    state: Arc<Mutex<InnerState>>,
    next_req_id: AtomicU64,
    generation: Arc<AtomicU64>,
}

impl WebView2RemixSolver {
    pub fn new(app: AppHandle) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .redirect(solver_redirect_policy())
            .build()
            .expect("failed to build WebView2RemixSolver HTTP client");
        Self {
            app,
            http,
            solve_lock: Arc::new(tokio::sync::Mutex::new(())),
            state: Arc::new(Mutex::new(InnerState::default())),
            next_req_id: AtomicU64::new(1),
            generation: Arc::new(AtomicU64::new(0)),
        }
    }

    fn reset_window_state_without_gen_bump(&self) {
        let mut st = self.state.lock().expect("solver state lock poisoned");
        st.harness_loaded = false;
        st.loaded_player_js_url = None;
        st.minter_expires_at = None;
        st.page_loaded_tx = None;
        for (_, call) in st.pending.drain() {
            let _ = call.tx.send(Err("solver window closed".to_string()));
        }
        drop(st);

        if let Some(win) = self.app.get_webview_window(SOLVER_WINDOW_LABEL) {
            let _ = win.destroy();
        }
    }

    fn destroy_window(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.reset_window_state_without_gen_bump();
    }

    fn schedule_idle_close(&self, gen: u64) {
        let app = self.app.clone();
        let solve_lock = Arc::clone(&self.solve_lock);
        let state = Arc::clone(&self.state);
        let generation = Arc::clone(&self.generation);
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(IDLE_CLOSE_TIMEOUT).await;
            let Ok(_solve_guard) = solve_lock.try_lock() else {
                return;
            };
            if generation.load(Ordering::SeqCst) != gen {
                return;
            }
            {
                let mut st = state.lock().expect("solver state lock poisoned");
                if generation.load(Ordering::SeqCst) != gen {
                    return;
                }
                st.harness_loaded = false;
                st.loaded_player_js_url = None;
                st.minter_expires_at = None;
                st.page_loaded_tx = None;
                st.pending.clear();
            }
            if let Some(win) = app.get_webview_window(SOLVER_WINDOW_LABEL) {
                let _ = win.destroy();
                tracing::debug!("Auto-closed idle hidden WebView2 solver");
            }
        });
    }

    async fn ensure_window_and_harness(&self, expected_gen: u64) -> CoreResult<WebviewWindow> {
        if self.generation.load(Ordering::SeqCst) != expected_gen {
            return Err(CoreError::InnerTube(
                "WebView2 solver aborted due to shutdown".to_string(),
            ));
        }
        {
            let st = self.state.lock().expect("solver state lock poisoned");
            if st.harness_loaded {
                if let Some(win) = self.app.get_webview_window(SOLVER_WINDOW_LABEL) {
                    return Ok(win);
                }
            }
        }

        self.reset_window_state_without_gen_bump();
        if self.generation.load(Ordering::SeqCst) != expected_gen {
            return Err(CoreError::InnerTube(
                "WebView2 solver aborted due to shutdown".to_string(),
            ));
        }

        let bootstrap_url = Url::parse(SOLVER_BOOTSTRAP_URL).map_err(|e| {
            CoreError::InnerTube(format!("invalid solver bootstrap url: {e}"))
        })?;

        let (loaded_tx, loaded_rx) = oneshot::channel::<()>();
        {
            let mut st = self.state.lock().expect("solver state lock poisoned");
            st.page_loaded_tx = Some(loaded_tx);
        }

        let state_for_nav = Arc::clone(&self.state);
        let state_for_load = Arc::clone(&self.state);

        let win = WebviewWindowBuilder::new(
            &self.app,
            SOLVER_WINDOW_LABEL,
            WebviewUrl::External(bootstrap_url),
        )
        .title("BitChord Playback Helper")
        .visible(false)
        .closable(false)
        .skip_taskbar(true)
        .decorations(false)
        .resizable(false)
        .focused(false)
        .incognito(true)
        .inner_size(1.0, 1.0)
        .position(-32000.0, -32000.0)
        .user_agent(WEB_USER_AGENT)
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
        .on_navigation(move |url| {
            match classify_solver_navigation(url) {
                SolverNavAction::ResultPayload => {
                    handle_solver_result_navigation(&state_for_nav, url);
                    false
                }
                SolverNavAction::Allow => true,
                SolverNavAction::Block => {
                    tracing::warn!(
                        scheme = %url.scheme(),
                        host = ?url.host_str(),
                        "Blocked external navigation in hidden WebView2 solver"
                    );
                    false
                }
            }
        })
        .on_page_load(move |_window, payload| {
            if payload.event() == tauri::webview::PageLoadEvent::Finished {
                let mut st = state_for_load.lock().expect("solver state lock poisoned");
                if let Some(tx) = st.page_loaded_tx.take() {
                    let _ = tx.send(());
                }
            }
        })
        .build()
        .map_err(|e| CoreError::InnerTube(format!("failed to create hidden WebView2 solver: {e}")))?;

        match tokio::time::timeout(PAGE_LOAD_TIMEOUT, loaded_rx).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) => {
                self.destroy_window();
                return Err(CoreError::InnerTube(
                    "hidden WebView2 solver closed during page load".to_string(),
                ));
            }
            Err(_) => {
                self.destroy_window();
                return Err(CoreError::InnerTube(
                    "hidden WebView2 solver page load timed out".to_string(),
                ));
            }
        }

        if self.generation.load(Ordering::SeqCst) != expected_gen {
            let _ = win.destroy();
            return Err(CoreError::InnerTube(
                "WebView2 solver aborted due to shutdown".to_string(),
            ));
        }

        if let Err(e) = win.eval(PO_TOKEN_AND_BRIDGE_JS) {
            self.destroy_window();
            return Err(CoreError::InnerTube(format!(
                "failed to inject WebView2 solver harness: {e}"
            )));
        }

        {
            let mut st = self.state.lock().expect("solver state lock poisoned");
            if self.generation.load(Ordering::SeqCst) != expected_gen {
                drop(st);
                let _ = win.destroy();
                return Err(CoreError::InnerTube(
                    "WebView2 solver aborted due to shutdown".to_string(),
                ));
            }
            st.harness_loaded = true;
        }
        Ok(win)
    }

    async fn eval_roundtrip(
        &self,
        win: &WebviewWindow,
        build_js: impl FnOnce(u64, &str) -> String,
    ) -> CoreResult<Value> {
        let id = self.next_req_id.fetch_add(1, Ordering::Relaxed);
        let nonce = Uuid::new_v4().simple().to_string();
        let (tx, rx) = oneshot::channel();
        {
            let mut st = self.state.lock().expect("solver state lock poisoned");
            st.pending.insert(id, PendingCall { nonce: nonce.clone(), tx });
        }

        let js = build_js(id, &nonce);
        if let Err(e) = win.eval(&js) {
            let mut st = self.state.lock().expect("solver state lock poisoned");
            st.pending.remove(&id);
            drop(st);
            self.destroy_window();
            return Err(CoreError::InnerTube(format!(
                "WebView2 solver eval failed: {e}"
            )));
        }

        match tokio::time::timeout(EVAL_TIMEOUT, rx).await {
            Ok(Ok(Ok(val))) => Ok(val),
            Ok(Ok(Err(msg))) => Err(CoreError::InnerTube(format!(
                "WebView2 solver script error: {}",
                sanitize_log_str(&msg, 120)
            ))),
            Ok(Err(_)) => {
                self.destroy_window();
                Err(CoreError::InnerTube(
                    "WebView2 solver callback dropped".to_string(),
                ))
            }
            Err(_) => {
                {
                    let mut st = self.state.lock().expect("solver state lock poisoned");
                    st.pending.remove(&id);
                }
                self.destroy_window();
                Err(CoreError::InnerTube(
                    "WebView2 solver eval timed out".to_string(),
                ))
            }
        }
    }

    async fn post_botguard(&self, url: &str, body: String) -> CoreResult<String> {
        let resp = self
            .http
            .post(url)
            .header("User-Agent", WEB_USER_AGENT)
            .header("Accept", "application/json")
            .header("Content-Type", "application/json+protobuf")
            .header("x-goog-api-key", BOTGUARD_API_KEY)
            .header("x-user-agent", "grpc-web-javascript/0.1")
            .body(body)
            .send()
            .await
            .map_err(|e| CoreError::InnerTube(format!("BotGuard HTTP failed: {}", e.without_url())))?;

        let status = resp.status();
        if !status.is_success() {
            return Err(CoreError::InnerTube(format!(
                "BotGuard endpoint returned HTTP {}",
                status.as_u16()
            )));
        }
        resp.text()
            .await
            .map_err(|e| CoreError::InnerTube(format!("BotGuard body failed: {}", e.without_url())))
    }

    async fn ensure_po_token(
        &self,
        win: &WebviewWindow,
        session_id: &str,
        expected_gen: u64,
    ) -> CoreResult<String> {
        if self.generation.load(Ordering::SeqCst) != expected_gen {
            return Err(CoreError::InnerTube(
                "WebView2 solver aborted due to shutdown".to_string(),
            ));
        }
        {
            let st = self.state.lock().expect("solver state lock poisoned");
            if let Some((cached_sid, token, expires_at)) = &st.cached_po_token {
                if cached_sid == session_id && *expires_at > Instant::now() {
                    return Ok(token.clone());
                }
            }
        }

        let need_minter = {
            let st = self.state.lock().expect("solver state lock poisoned");
            st.minter_expires_at
                .is_none_or(|exp| exp <= Instant::now())
        };

        if need_minter {
            let create_raw = self
                .post_botguard(
                    BOTGUARD_CREATE_URL,
                    format!("[ \"{BOTGUARD_REQUEST_KEY}\" ]"),
                )
                .await?;
            let challenge = parse_challenge_data(&create_raw)
                .map_err(|e| CoreError::InnerTube(format!("BotGuard Create parse: {e}")))?;
            let challenge_json = serde_json::to_string(&challenge)
                .map_err(|e| CoreError::InnerTube(format!("BotGuard challenge serialize: {e}")))?;

            let bg_response_val = self
                .eval_roundtrip(win, |id, nonce| {
                    format!(
                        r#"(function(){{
                            var id={id},nonce={nonce_q},data={challenge_json};
                            try{{
                                window.__bc_runBotGuard(data).then(function(r){{
                                    window.__bc_send(id,nonce,{{ok:true,value:r}});
                                }},function(e){{
                                    window.__bc_send(id,nonce,{{ok:false,error:window.__bc_redact(e)}});
                                }});
                            }}catch(e){{
                                window.__bc_send(id,nonce,{{ok:false,error:window.__bc_redact(e)}});
                            }}
                        }})();"#,
                        nonce_q = serde_json::to_string(nonce).unwrap_or_else(|_| "\"\"".into())
                    )
                })
                .await?;

            let bg_response = bg_response_val
                .as_str()
                .ok_or_else(|| {
                    CoreError::InnerTube("BotGuard response was not a string".to_string())
                })?
                .to_string();

            let gen_it_body = serde_json::to_string(&[BOTGUARD_REQUEST_KEY, &bg_response])
                .map_err(|e| CoreError::InnerTube(format!("BotGuard GenerateIT serialize: {e}")))?;
            let gen_it_raw = self
                .post_botguard(BOTGUARD_GENERATE_IT_URL, gen_it_body)
                .await?;

            let (integrity_bytes, ttl_secs) = parse_integrity_token_data(&gen_it_raw)
                .map_err(|e| CoreError::InnerTube(format!("BotGuard GenerateIT parse: {e}")))?;
            let integrity_json = serde_json::to_string(&integrity_bytes)
                .map_err(|e| CoreError::InnerTube(format!("BotGuard integrity serialize: {e}")))?;

            self.eval_roundtrip(win, |id, nonce| {
                format!(
                    r#"(function(){{
                        var id={id},nonce={nonce_q};
                        try{{
                            window.__bc_createPoTokenMinter({integrity_json}).then(function(){{
                                window.__bc_send(id,nonce,{{ok:true,value:true}});
                            }},function(e){{
                                window.__bc_send(id,nonce,{{ok:false,error:window.__bc_redact(e)}});
                            }});
                        }}catch(e){{
                            window.__bc_send(id,nonce,{{ok:false,error:window.__bc_redact(e)}});
                        }}
                    }})();"#,
                    nonce_q = serde_json::to_string(nonce).unwrap_or_else(|_| "\"\"".into())
                )
            })
            .await?;

            let margin = Duration::from_secs(ttl_secs)
                .saturating_sub(INTEGRITY_MARGIN)
                .max(Duration::from_secs(60));
            let expires_at = Instant::now() + margin;
            commit_minter_expiry(&self.state, &self.generation, expected_gen, expires_at)?;
        }

        let ident_bytes = serde_json::to_string(session_id.as_bytes())
            .map_err(|e| CoreError::InnerTube(format!("session_id bytes serialize: {e}")))?;
        let token_val = self
            .eval_roundtrip(win, |id, nonce| {
                format!(
                    r#"(function(){{
                        var id={id},nonce={nonce_q};
                        try{{
                            window.__bc_obtainPoToken({ident_bytes}).then(function(tok){{
                                window.__bc_send(id,nonce,{{ok:true,value:tok}});
                            }},function(e){{
                                window.__bc_send(id,nonce,{{ok:false,error:window.__bc_redact(e)}});
                            }});
                        }}catch(e){{
                            window.__bc_send(id,nonce,{{ok:false,error:window.__bc_redact(e)}});
                        }}
                    }})();"#,
                    nonce_q = serde_json::to_string(nonce).unwrap_or_else(|_| "\"\"".into())
                )
            })
            .await?;

        let token = token_val
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| CoreError::InnerTube("empty poToken returned from WebView2".to_string()))?
            .to_string();

        commit_po_token(
            &self.state,
            &self.generation,
            expected_gen,
            session_id.to_string(),
            token.clone(),
            Duration::from_secs(600),
        )?;
        Ok(token)
    }

    async fn solve_ciphers(
        &self,
        win: &WebviewWindow,
        req: &WebRemixSolveRequest,
        expected_gen: u64,
    ) -> CoreResult<(HashMap<String, String>, HashMap<String, String>)> {
        if req.raw_n_params.is_empty() && req.raw_s_params.is_empty() {
            return Ok((HashMap::new(), HashMap::new()));
        }
        if self.generation.load(Ordering::SeqCst) != expected_gen {
            return Err(CoreError::InnerTube(
                "WebView2 solver aborted due to shutdown".to_string(),
            ));
        }

        let already_loaded = {
            let st = self.state.lock().expect("solver state lock poisoned");
            st.loaded_player_js_url.as_deref() == Some(req.player_js_url.as_str())
        };

        if !already_loaded {
            if !is_allowed_player_js_url(&req.player_js_url) {
                return Err(CoreError::InnerTube(
                    "rejected untrusted player_js_url".to_string(),
                ));
            }
            let Some(patched) = patch_player_js_exports_detailed(&req.player_js_body) else {
                tracing::warn!("Could not patch base.js exports for WebView2 cipher solving");
                return Ok((HashMap::new(), HashMap::new()));
            };
            tracing::debug!(
                video_id = %req.video_id,
                patch_has_n = patched.has_n,
                patch_has_s = patched.has_s,
                "Patched base.js exports for WebView2 cipher solving"
            );
            let wrapped_script = format!(
                r#"window._yt_player=window._yt_player||{{}};window.ytcfg=window.ytcfg||{{d:function(){{return {{}};}},get:function(){{return undefined;}},set:function(){{}}}};window.__bc_n=null;window.__bc_s=null;window.__bc_patch_err=null;try{{
{code}
}}catch(e){{window.__bc_patch_err=window.__bc_redact(e);}}"#,
                code = patched.code
            );
            win.eval(&wrapped_script).map_err(|e| {
                CoreError::InnerTube(format!("failed to evaluate patched player script: {e}"))
            })?;
            commit_loaded_player_js(
                &self.state,
                &self.generation,
                expected_gen,
                req.player_js_url.clone(),
            )?;
        }

        let n_json = serde_json::to_string(&req.raw_n_params)
            .map_err(|e| CoreError::InnerTube(format!("raw_n serialize: {e}")))?;
        let s_json = serde_json::to_string(&req.raw_s_params)
            .map_err(|e| CoreError::InnerTube(format!("raw_s serialize: {e}")))?;

        let result = self
            .eval_roundtrip(win, |id, nonce| {
                format!(
                    r#"(function(){{
                        var id={id},nonce={nonce_q},ns={n_json},ss={s_json};
                        try{{
                            var outN={{}},outS={{}},nErr=null;
                            var hasN=typeof window.__bc_n==="function",hasS=typeof window.__bc_s==="function";
                            if(hasN){{
                                for(var i=0;i<ns.length;i++){{
                                    try{{
                                        var r=window.__bc_n(ns[i]);
                                        if(typeof r==="string"&&r.length>0&&r!==ns[i]&&r.indexOf("enhanced_except_")!==0){{outN[ns[i]]=r;}}
                                    }}catch(ne){{
                                        if(nErr===null){{nErr=window.__bc_redact(ne,ns[i]);}}
                                    }}
                                }}
                            }}
                            if(hasS){{
                                for(var j=0;j<ss.length;j++){{
                                    var sr=window.__bc_s(ss[j]);
                                    if(typeof sr==="string"&&sr.length>0){{outS[ss[j]]=sr;}}
                                }}
                            }}
                            window.__bc_send(id,nonce,{{ok:true,value:{{n:outN,s:outS,hasN:hasN,hasS:hasS,patchErr:window.__bc_patch_err||null,nErr:nErr}}}});
                        }}catch(e){{
                            window.__bc_send(id,nonce,{{ok:false,error:window.__bc_redact(e)}});
                        }}
                    }})();"#,
                    nonce_q = serde_json::to_string(nonce).unwrap_or_else(|_| "\"\"".into())
                )
            })
            .await?;

        let has_n = result.get("hasN").and_then(Value::as_bool).unwrap_or(false);
        let has_s = result.get("hasS").and_then(Value::as_bool).unwrap_or(false);
        let patch_err = result
            .get("patchErr")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(|s| sanitize_log_str(s, 120));
        let n_err = result
            .get("nErr")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(|s| sanitize_log_str(s, 120));

        let mut solved_n = HashMap::new();
        if let Some(obj) = result.get("n").and_then(Value::as_object) {
            for (k, v) in obj {
                if let Some(s) = v.as_str() {
                    if !s.is_empty() && s != k && !s.starts_with("enhanced_except_") {
                        solved_n.insert(k.clone(), s.to_string());
                    }
                }
            }
        }
        let mut solved_s = HashMap::new();
        if let Some(obj) = result.get("s").and_then(Value::as_object) {
            for (k, v) in obj {
                if let Some(s) = v.as_str() {
                    if !s.is_empty() {
                        solved_s.insert(k.clone(), s.to_string());
                    }
                }
            }
        }

        if patch_err.is_some()
            || (!req.raw_n_params.is_empty() && (!has_n || n_err.is_some()))
            || (!req.raw_s_params.is_empty() && !has_s)
        {
            tracing::warn!(
                video_id = %req.video_id,
                has_n,
                has_s,
                patch_err = ?patch_err,
                n_err = ?n_err,
                n_requested = req.raw_n_params.len(),
                s_requested = req.raw_s_params.len(),
                n_solved = solved_n.len(),
                s_solved = solved_s.len(),
                "WebView2 cipher evaluation reported export or runtime diagnostics"
            );
        } else {
            tracing::debug!(
                video_id = %req.video_id,
                has_n,
                has_s,
                patch_err = ?patch_err,
                n_err = ?n_err,
                n_requested = req.raw_n_params.len(),
                s_requested = req.raw_s_params.len(),
                n_solved = solved_n.len(),
                s_solved = solved_s.len(),
                "WebView2 cipher evaluation diagnostics"
            );
        }
        Ok((solved_n, solved_s))
    }
}

impl WebRemixSolver for WebView2RemixSolver {
    fn solve<'a>(
        &'a self,
        req: WebRemixSolveRequest,
    ) -> Pin<Box<dyn Future<Output = CoreResult<WebRemixSolveResult>> + Send + 'a>> {
        Box::pin(async move {
            let _guard = self.solve_lock.lock().await;
            let expected_gen = self.generation.fetch_add(1, Ordering::SeqCst) + 1;

            let session_id = req
                .visitor_data
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&req.video_id)
                .to_string();

            // Fast path: if no unresolved ciphers and PO Token is still fresh, avoid spawning WebView2.
            if req.raw_n_params.is_empty() && req.raw_s_params.is_empty() {
                let cached = {
                    let st = self.state.lock().expect("solver state lock poisoned");
                    st.cached_po_token
                        .as_ref()
                        .filter(|(sid, _, exp)| sid == &session_id && *exp > Instant::now())
                        .map(|(_, tok, _)| tok.clone())
                };
                if let Some(po_token) = cached {
                    tracing::debug!(
                        video_id = %req.video_id,
                        pot_ok = true,
                        n_solved_count = 0usize,
                        s_solved_count = 0usize,
                        "WebView2 solver served cached PO token"
                    );
                    return Ok(WebRemixSolveResult {
                        solved_n: HashMap::new(),
                        solved_s: HashMap::new(),
                        po_token: Some(po_token),
                    });
                }
            }

            let win = self.ensure_window_and_harness(expected_gen).await?;

            let n_requested_count = req.raw_n_params.len();
            let s_requested_count = req.raw_s_params.len();
            let (solved_n, solved_s) = match self.solve_ciphers(&win, &req, expected_gen).await {
                Ok(pair) => {
                    tracing::debug!(
                        video_id = %req.video_id,
                        n_requested_count,
                        s_requested_count,
                        n_solved_count = pair.0.len(),
                        s_solved_count = pair.1.len(),
                        "WebView2 cipher solve completed"
                    );
                    pair
                }
                Err(e) => {
                    let sanitized = sanitize_log_error(&e);
                    tracing::warn!(
                        video_id = %req.video_id,
                        n_requested_count,
                        s_requested_count,
                        n_solved_count = 0usize,
                        s_solved_count = 0usize,
                        error = %sanitized,
                        "WebView2 cipher solve failed"
                    );
                    (HashMap::new(), HashMap::new())
                }
            };

            let po_token = match self.ensure_po_token(&win, &session_id, expected_gen).await {
                Ok(tok) => {
                    tracing::debug!(
                        video_id = %req.video_id,
                        pot_ok = true,
                        "WebView2 PO token ready"
                    );
                    Some(tok)
                }
                Err(e) => {
                    let sanitized = sanitize_log_error(&e);
                    tracing::warn!(
                        video_id = %req.video_id,
                        pot_ok = false,
                        error = %sanitized,
                        "WebView2 PO token minting failed"
                    );
                    None
                }
            };

            if self.generation.load(Ordering::SeqCst) != expected_gen {
                return Err(CoreError::InnerTube(
                    "WebView2 solver aborted due to shutdown".to_string(),
                ));
            }
            let idle_gen = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
            self.schedule_idle_close(idle_gen);

            let missing_n = !req.raw_n_params.is_empty() && solved_n.is_empty();
            let missing_s = !req.raw_s_params.is_empty() && solved_s.is_empty();
            let pot_ok = po_token.is_some();
            if po_token.is_none() && (missing_n || missing_s || (req.raw_n_params.is_empty() && req.raw_s_params.is_empty())) {
                tracing::warn!(
                    video_id = %req.video_id,
                    pot_ok = false,
                    n_solved_count = solved_n.len(),
                    s_solved_count = solved_s.len(),
                    missing_n,
                    missing_s,
                    "WebView2 solver failed to produce PO token or cipher solution"
                );
                return Err(CoreError::InnerTube(
                    "WebView2 solver failed to produce PO token or cipher solution".to_string(),
                ));
            }

            tracing::debug!(
                video_id = %req.video_id,
                pot_ok,
                n_solved_count = solved_n.len(),
                s_solved_count = solved_s.len(),
                "WebView2 solver finished"
            );

            Ok(WebRemixSolveResult {
                solved_n,
                solved_s,
                po_token,
            })
        })
    }

    fn shutdown(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        {
            let mut st = self.state.lock().expect("solver state lock poisoned");
            st.cached_po_token = None;
            st.minter_expires_at = None;
            st.loaded_player_js_url = None;
            st.harness_loaded = false;
            st.page_loaded_tx = None;
            for (_, call) in st.pending.drain() {
                let _ = call.tx.send(Err("solver shutdown".to_string()));
            }
        }
        if let Some(win) = self.app.get_webview_window(SOLVER_WINDOW_LABEL) {
            let _ = win.destroy();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_solver_navigation_strictly() {
        assert_eq!(
            classify_solver_navigation(
                &Url::parse("https://bitchord-solver.invalid/result?id=1&nonce=a&payload=b").unwrap()
            ),
            SolverNavAction::ResultPayload
        );
        assert_eq!(
            classify_solver_navigation(&Url::parse("https://www.youtube.com/robots.txt").unwrap()),
            SolverNavAction::Allow
        );
        assert_eq!(
            classify_solver_navigation(&Url::parse("https://jnn-pa.googleapis.com/$rpc/foo").unwrap()),
            SolverNavAction::Allow
        );
        assert_eq!(
            classify_solver_navigation(&Url::parse("http://www.youtube.com/").unwrap()),
            SolverNavAction::Block
        );
        assert_eq!(
            classify_solver_navigation(&Url::parse("https://evil.example.com/").unwrap()),
            SolverNavAction::Block
        );
        assert_eq!(
            classify_solver_navigation(&Url::parse("tauri://localhost/index.html").unwrap()),
            SolverNavAction::Block
        );
        assert_eq!(
            classify_solver_navigation(&Url::parse("javascript:alert(1)").unwrap()),
            SolverNavAction::Block
        );
        assert_eq!(
            classify_solver_navigation(&Url::parse("https://www.youtube.com:8443/").unwrap()),
            SolverNavAction::Block
        );
        assert_eq!(
            classify_solver_navigation(&Url::parse("https://user@www.youtube.com/").unwrap()),
            SolverNavAction::Block
        );
        assert_eq!(
            classify_solver_navigation(&Url::parse(concat!("https://", "user", ":", "pass", "@music.youtube.com/")).unwrap()),
            SolverNavAction::Block
        );
        assert_eq!(
            classify_solver_navigation(
                &Url::parse("https://user@bitchord-solver.invalid/result?id=1&nonce=a&payload=b")
                    .unwrap()
            ),
            SolverNavAction::Block
        );
        assert_eq!(
            classify_solver_navigation(
                &Url::parse("https://bitchord-solver.invalid:8443/result?id=1&nonce=a&payload=b")
                    .unwrap()
            ),
            SolverNavAction::Block
        );

        assert!(is_allowed_solver_redirect_target(
            &Url::parse("https://www.youtube.com/api/jnn/v1/Create").unwrap()
        ));
        assert!(!is_allowed_solver_redirect_target(
            &Url::parse("http://www.youtube.com/").unwrap()
        ));
        assert!(!is_allowed_solver_redirect_target(
            &Url::parse("https://www.youtube.com:8443/").unwrap()
        ));
        assert!(!is_allowed_solver_redirect_target(
            &Url::parse("https://user@www.youtube.com/").unwrap()
        ));
        assert!(!is_allowed_solver_redirect_target(
            &Url::parse("https://evil.example.com/").unwrap()
        ));
    }

    #[test]
    fn parses_result_url_and_base64url() {
        let payload = base64url_encode(br#"{"ok":true,"value":{"n":{"a":"b"}}}"#);
        let raw = format!(
            "https://bitchord-solver.invalid/result?id=42&nonce=abc123&payload={payload}"
        );
        let url = Url::parse(&raw).unwrap();
        let (id, nonce, b64) = parse_result_url(&url).unwrap();
        assert_eq!(id, 42);
        assert_eq!(nonce, "abc123");
        let bytes = base64_decode_lenient(&b64).unwrap();
        let val: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(val["ok"], true);
        assert_eq!(val["value"]["n"]["a"], "b");
    }

    #[test]
    fn parses_unscrambled_and_scrambled_challenge_data() {
        let unscrambled = json!([[
            "msg1",
            ["safeScript"],
            Value::Null,
            "hash1",
            "prog1",
            "bgGlobal",
            Value::Null,
            "expBlob"
        ]])
        .to_string();
        let parsed = parse_challenge_data(&unscrambled).unwrap();
        assert_eq!(parsed["messageId"], "msg1");
        assert_eq!(
            parsed["interpreterJavascript"]["privateDoNotAccessOrElseSafeScriptWrappedValue"],
            "safeScript"
        );
        assert_eq!(parsed["globalName"], "bgGlobal");
        assert_eq!(parsed["clientExperimentsStateBlob"], "expBlob");

        let inner = json!([
            "msg2",
            ["interp2"],
            ["trusted2"],
            "hash2",
            "prog2",
            "bg2",
            Value::Null,
            "exp2"
        ])
        .to_string();
        let scrambled_bytes: Vec<u8> = inner.bytes().map(|b| b.wrapping_sub(97)).collect();
        let scrambled_b64 = base64url_encode(&scrambled_bytes);
        let scrambled = json!([Value::Null, scrambled_b64]).to_string();
        let parsed2 = parse_challenge_data(&scrambled).unwrap();
        assert_eq!(parsed2["messageId"], "msg2");
        assert_eq!(parsed2["program"], "prog2");
        assert_eq!(parsed2["globalName"], "bg2");
    }

    #[test]
    fn parses_integrity_token_data() {
        let b64 = base64url_encode(&[1, 2, 3, 255]);
        let raw = json!([b64, 43200]).to_string();
        let (bytes, ttl) = parse_integrity_token_data(&raw).unwrap();
        assert_eq!(bytes, vec![1, 2, 3, 255]);
        assert_eq!(ttl, 43200);
    }

    #[test]
    fn sanitizes_log_errors_without_leaking_urls_or_tokens() {
        let sensitive = CoreError::InnerTube(
            "failed fetching https://rr1.googlevideo.com/videoplayback?sig=SECRET&pot=TOK with key=AIza123 and SAPISID=abc".to_string(),
        );
        let sanitized = sanitize_log_error(&sensitive);
        assert!(!sanitized.contains("https://"));
        assert!(!sanitized.contains("SECRET"));
        assert!(!sanitized.contains("TOK"));
        assert!(!sanitized.contains("AIza123"));
        assert!(!sanitized.contains("SAPISID=abc"));
        assert!(sanitized.contains("[redacted]"));

        let benign = CoreError::InnerTube("BotGuard endpoint returned HTTP 403".to_string());
        assert_eq!(
            sanitize_log_error(&benign),
            "InnerTube API error: BotGuard endpoint returned HTTP 403"
        );

        let long = CoreError::InnerTube("x".repeat(350));
        assert!(sanitize_log_error(&long).chars().count() <= 200);

        let spaced = concat!(
            "Failed with n: N_SECRET, s = S_SECRET, \"visitorData\": \"CgtSecret\", ",
            "Cookie: SID=abc; SAPISID=cookSecret, SAPISIDHASH 123_hash"
        );
        let red_spaced = sanitize_log_str(spaced, 200);
        assert!(!red_spaced.contains("N_SECRET"));
        assert!(!red_spaced.contains("S_SECRET"));
        assert!(!red_spaced.contains("CgtSecret"));
        assert!(!red_spaced.contains("cookSecret"));
        assert!(!red_spaced.contains("123_hash"));
        assert!(red_spaced.contains("[redacted]"));
    }

    #[test]
    fn nonce_mismatch_leaves_pending_entry_intact_until_real_nonce_arrives() {
        let state = Mutex::new(InnerState::default());
        let (tx, mut rx) = oneshot::channel::<Result<Value, String>>();
        {
            let mut st = state.lock().unwrap();
            st.pending.insert(
                7,
                PendingCall {
                    nonce: "real_nonce".to_string(),
                    tx,
                },
            );
        }

        // Unknown id: no-op, pending entry untouched.
        let unknown_id = Url::parse(
            "https://bitchord-solver.invalid/result?id=999&nonce=real_nonce&payload=e30",
        )
        .unwrap();
        handle_solver_result_navigation(&state, &unknown_id);
        assert!(state.lock().unwrap().pending.contains_key(&7));

        // Mismatched nonce with invalid base64: entry MUST remain intact and receiver still open.
        let bad_nonce = Url::parse(
            "https://bitchord-solver.invalid/result?id=7&nonce=wrong_nonce&payload=%%%bad%%%",
        )
        .unwrap();
        handle_solver_result_navigation(&state, &bad_nonce);
        assert!(state.lock().unwrap().pending.contains_key(&7));
        assert!(rx.try_recv().is_err());

        // Matching (id, nonce): consumes pending entry and delivers decoded JSON value.
        let payload = base64url_encode(br#"{"ok":true,"value":"done"}"#);
        let good = Url::parse(&format!(
            "https://bitchord-solver.invalid/result?id=7&nonce=real_nonce&payload={payload}"
        ))
        .unwrap();
        handle_solver_result_navigation(&state, &good);
        assert!(!state.lock().unwrap().pending.contains_key(&7));
        assert_eq!(rx.try_recv().unwrap().unwrap(), Value::String("done".to_string()));
    }

    #[test]
    fn stale_generation_aborts_state_commits_after_shutdown() {
        let state = Mutex::new(InnerState::default());
        let generation = AtomicU64::new(1);
        let expected_gen = 1;

        // Simulate concurrent shutdown() bumping generation.
        generation.fetch_add(1, Ordering::SeqCst);

        assert!(commit_loaded_player_js(
            &state,
            &generation,
            expected_gen,
            "https://www.youtube.com/s/player/abcd1234/base.js".to_string(),
        )
        .is_err());
        assert!(commit_minter_expiry(
            &state,
            &generation,
            expected_gen,
            Instant::now() + Duration::from_secs(600),
        )
        .is_err());
        assert!(commit_po_token(
            &state,
            &generation,
            expected_gen,
            "sess1".to_string(),
            "po_tok".to_string(),
            Duration::from_secs(600),
        )
        .is_err());

        let st = state.lock().unwrap();
        assert!(st.loaded_player_js_url.is_none());
        assert!(st.minter_expires_at.is_none());
        assert!(st.cached_po_token.is_none());
    }
}
</file>

<file path="src-tauri/Cargo.toml">
[package]
name = "bitchord-desktop"
version.workspace = true
edition.workspace = true
license.workspace = true
rust-version.workspace = true
description = "BitChord Desktop (Windows Native) - Tauri v2 adapter"

[lib]
name = "bitchord_desktop_lib"
crate-type = ["staticlib", "cdylib", "rlib"]

[[bin]]
name = "bitchord-desktop"
path = "src/main.rs"

[build-dependencies]
tauri-build = { version = "2", features = [] }

[dependencies]
bitchord-core.workspace = true
tauri = { version = "2", features = ["tray-icon", "image-png", "unstable"] }
tokio.workspace = true
serde.workspace = true
reqwest.workspace = true
sha2.workspace = true
hex.workspace = true
futures-util.workspace = true
serde_json.workspace = true
tracing.workspace = true
tracing-subscriber.workspace = true
uuid.workspace = true

[target.'cfg(windows)'.dependencies]
windows = { version = "0.58", features = [
    "Media",
    "Foundation",
    "Storage_Streams",
    "Win32_Foundation",
    "Win32_Graphics_Dwm",
    "Win32_Graphics_Gdi",
    "Win32_System_Com",
    "Win32_System_StationsAndDesktops",
    "Win32_System_Threading",
    "Win32_System_WinRT",
    "Win32_UI_Shell",
    "Win32_UI_WindowsAndMessaging",
] }
</file>

<file path="src-tauri/tauri.conf.json">
{
  "$schema": "https://schema.tauri.app/config/2",
  "productName": "BitChord",
  "version": "0.1.0",
  "identifier": "com.bitchord.desktop",
  "build": {
    "beforeDevCommand": "npm run dev",
    "beforeBuildCommand": "npm run build",
    "devUrl": "http://localhost:1420",
    "frontendDist": "../ui/dist"
  },
  "app": {
    "windows": [
      {
        "label": "main",
        "title": "BitChord",
        "width": 1200,
        "height": 760,
        "minWidth": 900,
        "minHeight": 600,
        "decorations": false,
        "transparent": false,
        "visible": false,
        "backgroundColor": "#1f1f1f",
        "maximized": false,
        "skipTaskbar": false,
        "center": true
      }
    ],
    "security": {
      "csp": "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; font-src 'self' data:; img-src 'self' data: blob: asset: https://asset.localhost https:; media-src 'self' blob: https:; connect-src 'self' ipc: http://ipc.localhost https://ipc.localhost https://mvod.itunes.apple.com https://*.apple.com https://*.mzstatic.com; object-src 'none'; base-uri 'none'; frame-ancestors 'none'"
    }
  },
  "bundle": {
    "active": true,
    "targets": ["nsis"],
    "publisher": "RifqiNabil-dev",
    "copyright": "Copyright © 2026 BitChord",
    "homepage": "https://github.com/RifqiNabil-dev",
    "license": "../LICENSE",
    "icon": [
      "icons/32x32.png",
      "icons/128x128.png",
      "icons/128x128@2x.png",
      "icons/icon.ico",
      "icons/icon.png"
    ],
    "windows": {
      "nsis": {
        "installMode": "currentUser",
        "languages": ["English", "Indonesian"],
        "displayLanguageSelector": true,
        "installerIcon": "icons/icon.ico",
        "headerImage": "icons/nsis-header.bmp",
        "sidebarImage": "icons/nsis-sidebar.bmp",
        "installerHooks": "nsis-hooks.nsh"
      }
    }
  }
}
</file>

<file path="src-tauri/src/commands.rs">
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State, Url, WebviewUrl, WebviewWindowBuilder};

use bitchord_core::innertube::{
    AlbumDetail, ArtistDetail, BrowseCategoryPage, CatalogItem, CatalogShelf, HomeFeed,
    MoodCategoryGroup, SearchCatalogResult, SearchFilter, SearchSuggestions, WEB_USER_AGENT,
};
use bitchord_core::apple_music::{AppleAlbumArtwork, AppleArtistArt};
use bitchord_core::listen_together::ListenTogetherState;
use bitchord_core::lyrics::LyricsQuery;
use bitchord_core::models::{
    AddonConfig, AddonResolutionMode, AudioFormatInfo, AudioOutputDevice, BackupImportSummary,
    DiscordRpcSettings, DiscordRpcStatus, DspSettings, LocalFolder, LocalLibrarySettings,
    LocalPlaylist, LocalScanSummary, LocalTrack, LyricDocument, LyricsSourcesConfig,
    NetworkShareConfig, PaletteColors, PlaybackState, QueueTimeline, RepeatMode, ReplayStats,
    SpotifyAuthStatus, SpotifyPlaylist, SpotifySyncSummary, Track, UiContentPreferences,
    YouTubeAccountSummary, YouTubeAuthStatus,
};
use bitchord_core::CORE_VERSION;

use crate::state::{AppState, IpcError};

const YTM_LOGIN_WINDOW_LABEL: &str = "ytm-login";
const YTM_LOGIN_URL: &str =
    "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fmusic.youtube.com%2F";
const YTM_ADD_ACCOUNT_URL: &str =
    "https://accounts.google.com/AddSession?service=youtube&continue=https%3A%2F%2Fmusic.youtube.com%2F";
const YTM_MUSIC_URL: &str = "https://music.youtube.com";
const YTM_WWW_URL: &str = "https://www.youtube.com";
const AUTH_CHANGED_EVENT: &str = "auth://youtube-changed";
const SPOTIFY_LOGIN_WINDOW_LABEL: &str = "spotify-login";
const SPOTIFY_LOGIN_URL: &str =
    "https://accounts.spotify.com/en/login?continue=https%3A%2F%2Fopen.spotify.com%2F";
const SPOTIFY_OPEN_URL: &str = "https://open.spotify.com";
const SPOTIFY_AUTH_CHANGED_EVENT: &str = "auth://spotify-changed";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfoPayload {
    pub name: String,
    pub core_version: String,
    pub innertube_client_version: String,
    pub installed_addons: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayVideoIdResponse {
    pub track: Track,
    pub audio_format: AudioFormatInfo,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchLyricsRequest {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
    pub video_id: Option<String>,
    pub isrc: Option<String>,
}

#[tauri::command]
pub fn get_app_info(state: State<'_, AppState>) -> Result<AppInfoPayload, IpcError> {
    let addons = state.engine.list_addons()?;
    Ok(AppInfoPayload {
        name: "BitChord".to_string(),
        core_version: CORE_VERSION.to_string(),
        innertube_client_version: state.engine.innertube.client_version().to_string(),
        installed_addons: addons.len(),
    })
}

#[tauri::command]
pub async fn get_home_feed(state: State<'_, AppState>) -> Result<HomeFeed, IpcError> {
    state.engine.innertube.browse_home().await.map_err(Into::into)
}

#[tauri::command]
pub async fn get_home_feed_continuation(
    state: State<'_, AppState>,
    continuation: String,
) -> Result<HomeFeed, IpcError> {
    state
        .engine
        .innertube
        .browse_home_continuation(&continuation)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn get_moods_and_genres(
    state: State<'_, AppState>,
) -> Result<Vec<MoodCategoryGroup>, IpcError> {
    state
        .engine
        .get_moods_and_genres()
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn get_explore_feed(state: State<'_, AppState>) -> Result<Vec<CatalogShelf>, IpcError> {
    state
        .engine
        .innertube
        .browse_explore()
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn get_browse_category(
    state: State<'_, AppState>,
    browse_id: String,
    params: Option<String>,
    title: Option<String>,
) -> Result<BrowseCategoryPage, IpcError> {
    state
        .engine
        .innertube
        .browse_category(&browse_id, params.as_deref(), title.as_deref())
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn get_search_suggestions(
    state: State<'_, AppState>,
    query: String,
) -> Result<SearchSuggestions, IpcError> {
    state
        .engine
        .innertube
        .search_suggestions(&query)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn search_tracks(
    state: State<'_, AppState>,
    query: String,
    filter: Option<SearchFilter>,
) -> Result<Vec<Track>, IpcError> {
    state
        .engine
        .innertube
        .search(&query, filter.unwrap_or(SearchFilter::Songs))
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn search_catalog(
    state: State<'_, AppState>,
    query: String,
    filter: Option<SearchFilter>,
) -> Result<SearchCatalogResult, IpcError> {
    state
        .engine
        .innertube
        .search_catalog(&query, filter.unwrap_or(SearchFilter::All))
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn get_album_detail(
    state: State<'_, AppState>,
    browse_id: String,
) -> Result<AlbumDetail, IpcError> {
    state
        .engine
        .innertube
        .browse_album(&browse_id)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn get_artist_detail(
    state: State<'_, AppState>,
    browse_id: String,
) -> Result<ArtistDetail, IpcError> {
    state
        .engine
        .innertube
        .browse_artist(&browse_id)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn play_context(
    state: State<'_, AppState>,
    tracks: Vec<Track>,
    start_index: usize,
    shuffle: Option<bool>,
    source_title: Option<String>,
    output_supports_lossless: Option<bool>,
) -> Result<Option<AudioFormatInfo>, IpcError> {
    state
        .engine
        .play_context(
            tracks,
            start_index,
            shuffle.unwrap_or(false),
            source_title.as_deref(),
            output_supports_lossless.unwrap_or(true),
        )
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub fn get_playback_state(state: State<'_, AppState>) -> PlaybackState {
    state.engine.playback_state()
}

#[tauri::command]
pub async fn play_track(
    state: State<'_, AppState>,
    track: Track,
    output_supports_lossless: Option<bool>,
) -> Result<AudioFormatInfo, IpcError> {
    state
        .engine
        .play_track(track, output_supports_lossless.unwrap_or(true))
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn play_video_id(
    state: State<'_, AppState>,
    video_id: String,
) -> Result<PlayVideoIdResponse, IpcError> {
    let (track, audio_format) = state.engine.play_video_id(&video_id).await?;
    Ok(PlayVideoIdResponse {
        track,
        audio_format,
    })
}

#[tauri::command]
pub async fn toggle_playback(state: State<'_, AppState>) -> Result<PlaybackState, IpcError> {
    let current = state.engine.playback_state();
    if current.status == bitchord_core::models::PlaybackStatus::Stopped {
        if let Some(track) = current.current_track {
            let resume_pos_ms = current.position_ms;
            let _ = state.engine.play_track(track, true).await?;
            if resume_pos_ms > 0 {
                let _ = state.engine.seek_to(resume_pos_ms);
            }
            return Ok(state.engine.playback_state());
        }
    }
    Ok(state.engine.toggle_playback())
}

#[tauri::command]
pub fn seek_to(state: State<'_, AppState>, position_ms: u64) -> Result<PlaybackState, IpcError> {
    state.engine.seek_to(position_ms).map_err(Into::into)
}

#[tauri::command]
pub fn set_volume(state: State<'_, AppState>, volume: f32) -> PlaybackState {
    state.engine.set_volume(volume)
}

#[tauri::command]
pub fn set_muted(state: State<'_, AppState>, muted: bool) -> PlaybackState {
    state.engine.set_muted(muted)
}

#[tauri::command]
pub fn set_crossfade_seconds(state: State<'_, AppState>, seconds: f32) -> PlaybackState {
    state.engine.set_crossfade_seconds(seconds)
}

#[tauri::command]
pub fn list_audio_output_devices(
    state: State<'_, AppState>,
) -> Result<Vec<AudioOutputDevice>, IpcError> {
    state
        .engine
        .list_audio_output_devices()
        .map_err(Into::into)
}

#[tauri::command]
pub fn set_audio_output_device(
    state: State<'_, AppState>,
    device_name: Option<String>,
) -> Result<Option<String>, IpcError> {
    state
        .engine
        .set_audio_output_device(device_name)
        .map_err(Into::into)
}

#[tauri::command]
pub fn get_dsp_settings(state: State<'_, AppState>) -> Result<DspSettings, IpcError> {
    state.engine.get_dsp_settings().map_err(Into::into)
}

#[tauri::command]
pub fn update_dsp_settings(
    state: State<'_, AppState>,
    settings: DspSettings,
) -> Result<DspSettings, IpcError> {
    state
        .engine
        .update_dsp_settings(settings)
        .map_err(Into::into)
}

#[tauri::command]
pub fn get_queue(state: State<'_, AppState>) -> QueueTimeline {
    state.engine.queue_snapshot()
}

#[tauri::command]
pub fn enqueue_next(state: State<'_, AppState>, track: Track) -> QueueTimeline {
    state.engine.play_next(track)
}

#[tauri::command]
pub fn enqueue_end(state: State<'_, AppState>, track: Track) -> QueueTimeline {
    state.engine.add_to_queue(track)
}

#[tauri::command]
pub fn remove_queue_item(state: State<'_, AppState>, queue_entry_id: String) -> QueueTimeline {
    state.engine.remove_queue_item(&queue_entry_id)
}

#[tauri::command]
pub fn clear_user_queue(state: State<'_, AppState>) -> QueueTimeline {
    state.engine.clear_user_queue()
}

#[tauri::command]
pub fn set_repeat_mode(state: State<'_, AppState>, mode: RepeatMode) -> QueueTimeline {
    state.engine.set_repeat_mode(mode)
}

#[tauri::command]
pub fn toggle_shuffle(state: State<'_, AppState>) -> QueueTimeline {
    let snapshot = state.engine.toggle_shuffle();
    let status = state.engine.playback_state().status;
    if matches!(
        status,
        bitchord_core::models::PlaybackStatus::Playing
            | bitchord_core::models::PlaybackStatus::Paused
    ) {
        let engine = Arc::clone(&state.engine);
        tauri::async_runtime::spawn(async move {
            if let Err(err) = engine.prebuffer_next_in_queue(true).await {
                tracing::debug!(%err, "Standby Deck pre-buffer refresh after shuffle skipped");
            }
        });
    }
    snapshot
}

#[tauri::command]
pub async fn set_autoplay_enabled(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<QueueTimeline, IpcError> {
    state
        .engine
        .set_autoplay_enabled(enabled)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn refresh_autoplay_queue(
    state: State<'_, AppState>,
) -> Result<QueueTimeline, IpcError> {
    state
        .engine
        .refresh_autoplay_queue()
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn play_next_track(
    state: State<'_, AppState>,
) -> Result<Option<AudioFormatInfo>, IpcError> {
    state
        .engine
        .play_next_in_queue(true)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn play_previous_track(
    state: State<'_, AppState>,
) -> Result<Option<AudioFormatInfo>, IpcError> {
    state
        .engine
        .play_previous_in_queue(true)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn jump_to_queue_index(
    state: State<'_, AppState>,
    index: usize,
) -> Result<Option<AudioFormatInfo>, IpcError> {
    state
        .engine
        .jump_to_queue_index(index, true)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn fetch_lyrics(
    state: State<'_, AppState>,
    request: FetchLyricsRequest,
) -> Result<Option<LyricDocument>, IpcError> {
    let query = LyricsQuery {
        title: request.title,
        artist: request.artist,
        album: request.album,
        duration_ms: request.duration_ms,
        video_id: request.video_id,
        isrc: request.isrc,
    };
    state.engine.fetch_lyrics(&query).await.map_err(Into::into)
}

#[tauri::command]
pub async fn extract_track_palette(
    state: State<'_, AppState>,
    artwork_url: String,
) -> Result<PaletteColors, IpcError> {
    state
        .engine
        .extract_palette_for_url(&artwork_url)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub fn list_addons(state: State<'_, AppState>) -> Result<Vec<AddonConfig>, IpcError> {
    state.engine.list_addons().map_err(Into::into)
}

#[tauri::command]
pub async fn install_addon(
    state: State<'_, AppState>,
    manifest_url: String,
) -> Result<AddonConfig, IpcError> {
    state
        .engine
        .install_addon(&manifest_url)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub fn toggle_addon(
    state: State<'_, AppState>,
    addon_id: String,
    enabled: bool,
) -> Result<bool, IpcError> {
    state
        .engine
        .set_addon_enabled(&addon_id, enabled)
        .map_err(Into::into)
}

#[tauri::command]
pub fn reorder_addons(
    state: State<'_, AppState>,
    ordered_ids: Vec<String>,
) -> Result<(), IpcError> {
    state
        .engine
        .reorder_addons(&ordered_ids)
        .map_err(Into::into)
}

#[tauri::command]
pub fn remove_addon(
    state: State<'_, AppState>,
    addon_id: String,
) -> Result<bool, IpcError> {
    state.engine.remove_addon(&addon_id).map_err(Into::into)
}

#[tauri::command]
pub fn set_addon_quality(
    state: State<'_, AppState>,
    addon_id: String,
    quality: Option<String>,
) -> Result<bool, IpcError> {
    state
        .engine
        .set_addon_quality(&addon_id, quality.as_deref())
        .map_err(Into::into)
}

#[tauri::command]
pub fn get_addon_resolution_mode(
    state: State<'_, AppState>,
) -> Result<AddonResolutionMode, IpcError> {
    state.engine.addon_resolution_mode().map_err(Into::into)
}

#[tauri::command]
pub fn set_addon_resolution_mode(
    state: State<'_, AppState>,
    mode: AddonResolutionMode,
) -> Result<AddonResolutionMode, IpcError> {
    state
        .engine
        .set_addon_resolution_mode(mode)
        .map_err(Into::into)
}

#[tauri::command]
pub async fn upgrade_current_track_to_lossless(
    state: State<'_, AppState>,
    output_supports_lossless: Option<bool>,
) -> Result<AudioFormatInfo, IpcError> {
    state
        .engine
        .upgrade_current_track_to_lossless(output_supports_lossless.unwrap_or(true))
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn switch_current_track_to_youtube(
    state: State<'_, AppState>,
) -> Result<AudioFormatInfo, IpcError> {
    state
        .engine
        .switch_current_track_to_youtube()
        .await
        .map_err(Into::into)
}

const YOUTUBE_LOGIN_ALLOWED_HOSTS: &[&str] = &[
    "accounts.google.com",
    "accounts.youtube.com",
    "music.youtube.com",
    "www.youtube.com",
    "youtube.com",
    "consent.youtube.com",
];

const SPOTIFY_LOGIN_ALLOWED_HOSTS: &[&str] = &[
    "accounts.spotify.com",
    "open.spotify.com",
    "login.spotify.com",
    "www.spotify.com",
];

fn is_allowed_oauth_navigation(url: &Url, allowed_hosts: &[&str]) -> bool {
    if url.scheme() != "https" {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let normalized = host.trim_end_matches('.').to_ascii_lowercase();
    allowed_hosts.iter().any(|allowed| normalized == *allowed)
}

#[tauri::command]
pub async fn open_youtube_login(
    app: AppHandle,
    state: State<'_, AppState>,
    add_account: Option<bool>,
) -> Result<(), IpcError> {
    let is_add = add_account.unwrap_or(false);
    if let Some(existing) = app.get_webview_window(YTM_LOGIN_WINDOW_LABEL) {
        if is_add {
            let _ = existing.close();
        } else {
            let _ = existing.unminimize();
            let _ = existing.show();
            let _ = existing.set_focus();
            return Ok(());
        }
    }

    let target_url_str = if is_add {
        YTM_ADD_ACCOUNT_URL
    } else {
        YTM_LOGIN_URL
    };
    let login_url = Url::parse(target_url_str).map_err(|e| IpcError {
        code: "INVALID_INPUT".to_string(),
        message: format!("Invalid login URL: {e}"),
    })?;

    // Use an isolated incognito WebView2 profile so adding another Google account
    // always starts with a clean cookie jar without clobbering saved sessions in SQLite.
    WebviewWindowBuilder::new(&app, YTM_LOGIN_WINDOW_LABEL, WebviewUrl::External(login_url))
        .title(if is_add {
            "Add YouTube Music Account"
        } else {
            "Sign in to YouTube Music"
        })
        .inner_size(520.0, 720.0)
        .decorations(true)
        .incognito(true)
        .center()
        .user_agent(WEB_USER_AGENT)
        .on_navigation(|url| {
            let allowed = is_allowed_oauth_navigation(url, YOUTUBE_LOGIN_ALLOWED_HOSTS);
            if !allowed {
                tracing::warn!(
                    scheme = %url.scheme(),
                    host = ?url.host_str(),
                    "Blocked external navigation in YouTube login window"
                );
            }
            allowed
        })
        .build()
        .map_err(|e| IpcError {
            code: "WINDOW_ERROR".to_string(),
            message: format!("Failed to open YouTube Music login window: {e}"),
        })?;

    let app_handle = app.clone();
    let engine = Arc::clone(&state.engine);
    tauri::async_runtime::spawn(async move {
        let music_url = Url::parse(YTM_MUSIC_URL).expect("valid music url");
        let www_url = Url::parse(YTM_WWW_URL).expect("valid youtube url");
        let mut ticker = tokio::time::interval(Duration::from_millis(800));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            ticker.tick().await;
            let Some(win) = app_handle.get_webview_window(YTM_LOGIN_WINDOW_LABEL) else {
                break;
            };

            let mut cookie_map: BTreeMap<String, String> = BTreeMap::new();
            if let Ok(www_cookies) = win.cookies_for_url(www_url.clone()) {
                for c in www_cookies {
                    let name = c.name().trim();
                    let val = c.value().trim();
                    if !name.is_empty() && !val.is_empty() {
                        cookie_map.insert(name.to_string(), val.to_string());
                    }
                }
            }
            if let Ok(music_cookies) = win.cookies_for_url(music_url.clone()) {
                for c in music_cookies {
                    let name = c.name().trim();
                    let val = c.value().trim();
                    if !name.is_empty() && !val.is_empty() {
                        cookie_map.insert(name.to_string(), val.to_string());
                    }
                }
            }

            let has_sapisid = cookie_map.contains_key("SAPISID")
                || cookie_map.contains_key("__Secure-3PAPISID");
            let has_sid = cookie_map.contains_key("SID");

            if has_sapisid && has_sid {
                let cookie_header = cookie_map
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join("; ");

                match engine.set_youtube_auth(cookie_header, None).await {
                    Ok(status) => {
                        let _ = win.close();
                        let _ = app_handle.emit(AUTH_CHANGED_EVENT, status);
                        break;
                    }
                    Err(err) => {
                        tracing::warn!(%err, "Failed to persist captured YouTube Music cookies");
                    }
                }
            }
        }
    });

    Ok(())
}

#[tauri::command]
pub async fn get_youtube_auth_status(
    state: State<'_, AppState>,
) -> Result<YouTubeAuthStatus, IpcError> {
    state
        .engine
        .get_youtube_auth_status()
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub fn list_youtube_accounts(
    state: State<'_, AppState>,
) -> Result<Vec<YouTubeAccountSummary>, IpcError> {
    state.engine.list_youtube_accounts().map_err(Into::into)
}

#[tauri::command]
pub async fn switch_youtube_account(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
) -> Result<YouTubeAuthStatus, IpcError> {
    let status = state.engine.switch_youtube_account(&account_id).await?;
    let _ = app.emit(AUTH_CHANGED_EVENT, &status);
    Ok(status)
}

#[tauri::command]
pub async fn remove_youtube_account(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
) -> Result<YouTubeAuthStatus, IpcError> {
    let status = state.engine.remove_youtube_account(&account_id).await?;
    let _ = app.emit(AUTH_CHANGED_EVENT, &status);
    Ok(status)
}

#[tauri::command]
pub fn logout_youtube(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<YouTubeAuthStatus, IpcError> {
    let status = state.engine.clear_youtube_auth()?;
    let _ = app.emit(AUTH_CHANGED_EVENT, &status);
    Ok(status)
}

#[tauri::command]
pub async fn open_spotify_login(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), IpcError> {
    if let Some(existing) = app.get_webview_window(SPOTIFY_LOGIN_WINDOW_LABEL) {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(());
    }

    let login_url = Url::parse(SPOTIFY_LOGIN_URL).map_err(|e| IpcError {
        code: "INVALID_INPUT".to_string(),
        message: format!("Invalid Spotify login URL: {e}"),
    })?;

    WebviewWindowBuilder::new(
        &app,
        SPOTIFY_LOGIN_WINDOW_LABEL,
        WebviewUrl::External(login_url),
    )
    .title("Sign in to Spotify")
    .inner_size(520.0, 720.0)
    .decorations(true)
    .incognito(true)
    .center()
    .user_agent(WEB_USER_AGENT)
    .on_navigation(|url| {
        let allowed = is_allowed_oauth_navigation(url, SPOTIFY_LOGIN_ALLOWED_HOSTS);
        if !allowed {
            tracing::warn!(
                scheme = %url.scheme(),
                host = ?url.host_str(),
                "Blocked external navigation in Spotify login window"
            );
        }
        allowed
    })
    .build()
    .map_err(|e| IpcError {
        code: "WINDOW_ERROR".to_string(),
        message: format!("Failed to open Spotify login window: {e}"),
    })?;

    let app_handle = app.clone();
    let engine = Arc::clone(&state.engine);
    tauri::async_runtime::spawn(async move {
        let open_url = Url::parse(SPOTIFY_OPEN_URL).expect("valid spotify open url");
        let mut ticker = tokio::time::interval(Duration::from_millis(800));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            ticker.tick().await;
            let Some(win) = app_handle.get_webview_window(SPOTIFY_LOGIN_WINDOW_LABEL) else {
                break;
            };

            let mut captured_sp_dc: Option<String> = None;
            if let Ok(cookies) = win.cookies_for_url(open_url.clone()) {
                for c in cookies {
                    if c.name().trim() == "sp_dc" {
                        let val = c.value().trim();
                        if !val.is_empty() {
                            captured_sp_dc = Some(val.to_string());
                            break;
                        }
                    }
                }
            }

            if let Some(sp_dc) = captured_sp_dc {
                match engine.set_spotify_auth(sp_dc).await {
                    Ok(status) => {
                        let _ = win.close();
                        let _ = app_handle.emit(SPOTIFY_AUTH_CHANGED_EVENT, status);
                        break;
                    }
                    Err(err) => {
                        tracing::warn!(%err, "Failed to persist captured Spotify sp_dc cookie");
                    }
                }
            }
        }
    });

    Ok(())
}

#[tauri::command]
pub async fn get_spotify_auth_status(
    state: State<'_, AppState>,
) -> Result<SpotifyAuthStatus, IpcError> {
    state
        .engine
        .get_spotify_auth_status()
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub fn logout_spotify(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SpotifyAuthStatus, IpcError> {
    let status = state.engine.clear_spotify_auth()?;
    let _ = app.emit(SPOTIFY_AUTH_CHANGED_EVENT, &status);
    Ok(status)
}

#[tauri::command]
pub async fn list_spotify_playlists(
    state: State<'_, AppState>,
) -> Result<Vec<SpotifyPlaylist>, IpcError> {
    state
        .engine
        .list_spotify_playlists()
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn sync_spotify_playlist(
    state: State<'_, AppState>,
    spotify_playlist_id: String,
    title: Option<String>,
    description: Option<String>,
    thumbnail_url: Option<String>,
) -> Result<SpotifySyncSummary, IpcError> {
    state
        .engine
        .sync_spotify_playlist(
            &spotify_playlist_id,
            title.as_deref(),
            description.as_deref(),
            thumbnail_url.as_deref(),
        )
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub fn list_local_playlists(state: State<'_, AppState>) -> Result<Vec<LocalPlaylist>, IpcError> {
    state.engine.list_local_playlists().map_err(Into::into)
}

#[tauri::command]
pub fn create_local_playlist(
    state: State<'_, AppState>,
    title: String,
    description: Option<String>,
    initial_tracks: Vec<Track>,
) -> Result<LocalPlaylist, IpcError> {
    state
        .engine
        .create_local_playlist(&title, description.as_deref(), &initial_tracks)
        .map_err(Into::into)
}

#[tauri::command]
pub fn add_track_to_local_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
    track: Track,
) -> Result<LocalPlaylist, IpcError> {
    state
        .engine
        .add_track_to_local_playlist(&playlist_id, &track)
        .map_err(Into::into)
}

#[tauri::command]
pub fn delete_local_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
) -> Result<bool, IpcError> {
    state
        .engine
        .delete_local_playlist(&playlist_id)
        .map_err(Into::into)
}

#[tauri::command]
pub async fn add_track_to_youtube_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
    video_id: String,
) -> Result<(), IpcError> {
    state
        .engine
        .add_track_to_youtube_playlist(&playlist_id, &video_id)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn create_youtube_playlist(
    state: State<'_, AppState>,
    title: String,
    description: Option<String>,
    privacy_status: Option<String>,
    video_ids: Vec<String>,
) -> Result<String, IpcError> {
    state
        .engine
        .create_youtube_playlist(
            &title,
            description.as_deref(),
            privacy_status.as_deref(),
            &video_ids,
        )
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn get_user_playlists(
    state: State<'_, AppState>,
) -> Result<Vec<CatalogItem>, IpcError> {
    state.engine.get_user_playlists().await.map_err(Into::into)
}

#[tauri::command]
pub async fn get_liked_songs(state: State<'_, AppState>) -> Result<Vec<Track>, IpcError> {
    state.engine.get_liked_songs().await.map_err(Into::into)
}

#[tauri::command]
pub async fn get_library_albums(
    state: State<'_, AppState>,
) -> Result<Vec<CatalogItem>, IpcError> {
    state.engine.get_library_albums().await.map_err(Into::into)
}

#[tauri::command]
pub async fn get_library_artists(
    state: State<'_, AppState>,
) -> Result<Vec<CatalogItem>, IpcError> {
    state.engine.get_library_artists().await.map_err(Into::into)
}

#[tauri::command]
pub async fn get_playlist_tracks(
    state: State<'_, AppState>,
    browse_id: String,
) -> Result<Vec<Track>, IpcError> {
    state
        .engine
        .get_playlist_tracks(&browse_id)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn set_track_liked(
    state: State<'_, AppState>,
    video_id: String,
    liked: bool,
) -> Result<(), IpcError> {
    state
        .engine
        .set_track_liked(&video_id, liked)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub fn get_discord_rpc_settings(
    state: State<'_, AppState>,
) -> Result<DiscordRpcSettings, IpcError> {
    state.engine.get_discord_rpc_settings().map_err(Into::into)
}

#[tauri::command]
pub fn update_discord_rpc_settings(
    state: State<'_, AppState>,
    settings: DiscordRpcSettings,
) -> Result<DiscordRpcSettings, IpcError> {
    state
        .engine
        .update_discord_rpc_settings(settings)
        .map_err(Into::into)
}

#[tauri::command]
pub fn get_discord_rpc_status(state: State<'_, AppState>) -> DiscordRpcStatus {
    state.engine.get_discord_rpc_status()
}

#[tauri::command]
pub fn get_replay_stats(
    state: State<'_, AppState>,
    year: Option<i32>,
) -> Result<ReplayStats, IpcError> {
    state.engine.get_replay_stats(year).map_err(Into::into)
}

#[tauri::command]
pub fn export_backup_data(
    state: State<'_, AppState>,
    include_addons: Option<bool>,
) -> Result<String, IpcError> {
    state
        .engine
        .export_backup_json_with_options(include_addons.unwrap_or(false))
        .map_err(Into::into)
}

#[tauri::command]
pub fn import_backup_data(
    state: State<'_, AppState>,
    json_str: String,
) -> Result<BackupImportSummary, IpcError> {
    state
        .engine
        .import_backup_json(&json_str)
        .map_err(Into::into)
}

#[tauri::command]
pub fn list_local_folders(state: State<'_, AppState>) -> Result<Vec<LocalFolder>, IpcError> {
    state.engine.list_local_folders().map_err(Into::into)
}

#[tauri::command]
pub fn add_local_folder(
    state: State<'_, AppState>,
    path: String,
    name: Option<String>,
) -> Result<LocalFolder, IpcError> {
    state
        .engine
        .add_local_folder(&path, name.as_deref())
        .map_err(Into::into)
}

#[tauri::command]
pub fn remove_local_folder(
    state: State<'_, AppState>,
    folder_id: String,
) -> Result<bool, IpcError> {
    state
        .engine
        .remove_local_folder(&folder_id)
        .map_err(Into::into)
}

#[tauri::command]
pub fn configure_network_share(
    state: State<'_, AppState>,
    config: NetworkShareConfig,
) -> Result<LocalFolder, IpcError> {
    state
        .engine
        .configure_network_share(config)
        .map_err(Into::into)
}

#[tauri::command]
pub async fn scan_local_library(
    state: State<'_, AppState>,
    folder_id: Option<String>,
) -> Result<LocalScanSummary, IpcError> {
    state
        .engine
        .scan_local_library(folder_id.as_deref())
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub fn get_local_tracks(
    state: State<'_, AppState>,
    filter_non_music: Option<bool>,
) -> Result<Vec<LocalTrack>, IpcError> {
    state
        .engine
        .get_local_tracks(filter_non_music)
        .map_err(Into::into)
}

#[tauri::command]
pub fn get_local_library_settings(
    state: State<'_, AppState>,
) -> Result<LocalLibrarySettings, IpcError> {
    state
        .engine
        .get_local_library_settings()
        .map_err(Into::into)
}

#[tauri::command]
pub fn set_local_filter_non_music(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<LocalLibrarySettings, IpcError> {
    state
        .engine
        .set_local_filter_non_music(enabled)
        .map_err(Into::into)
}

#[cfg(target_os = "windows")]
fn pick_folder_windows(owner_hwnd_raw: Option<isize>) -> Result<Option<String>, IpcError> {
    use core::ffi::c_void;
    use windows::core::w;
    use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS,
        SIGDN_FILESYSPATH,
    };

    unsafe {
        let hr_init = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let should_uninit = hr_init.is_ok();

        struct ComGuard(bool);
        impl Drop for ComGuard {
            fn drop(&mut self) {
                if self.0 {
                    unsafe { CoUninitialize() };
                }
            }
        }
        let _guard = ComGuard(should_uninit);

        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL)
            .map_err(|e| IpcError {
                code: "DIALOG_ERROR".to_string(),
                message: format!("Failed to create Windows folder picker: {e}"),
            })?;

        let mut opts = dialog.GetOptions().map_err(|e| IpcError {
            code: "DIALOG_ERROR".to_string(),
            message: format!("Failed to read folder picker options: {e}"),
        })?;
        opts |= FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST;
        dialog.SetOptions(opts).map_err(|e| IpcError {
            code: "DIALOG_ERROR".to_string(),
            message: format!("Failed to configure folder picker options: {e}"),
        })?;
        let _ = dialog.SetTitle(w!("Select Local Music Folder"));

        let owner = owner_hwnd_raw
            .map(|raw| HWND(raw as *mut c_void))
            .unwrap_or_default();

        match dialog.Show(owner) {
            Ok(()) => {}
            Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
            Err(e) => {
                return Err(IpcError {
                    code: "DIALOG_ERROR".to_string(),
                    message: format!("Folder picker failed: {e}"),
                });
            }
        }

        let item = dialog.GetResult().map_err(|e| IpcError {
            code: "DIALOG_ERROR".to_string(),
            message: format!("Failed to read selected folder: {e}"),
        })?;
        let raw_path = item
            .GetDisplayName(SIGDN_FILESYSPATH)
            .map_err(|e| IpcError {
                code: "DIALOG_ERROR".to_string(),
                message: format!("Failed to read folder path: {e}"),
            })?;

        let path_string = raw_path.to_string().map_err(|e| IpcError {
            code: "DIALOG_ERROR".to_string(),
            message: format!("Invalid UTF-16 folder path: {e}"),
        })?;
        CoTaskMemFree(Some(raw_path.0 as *const c_void));

        let trimmed = path_string.trim().to_string();
        if trimmed.is_empty() {
            Ok(None)
        } else {
            Ok(Some(trimmed))
        }
    }
}

#[tauri::command]
pub async fn pick_local_folder(app: AppHandle) -> Result<Option<String>, IpcError> {
    #[cfg(target_os = "windows")]
    {
        let owner_hwnd = app
            .get_webview_window("main")
            .and_then(|win| win.hwnd().ok())
            .map(|h| h.0 as isize);

        tokio::task::spawn_blocking(move || pick_folder_windows(owner_hwnd))
            .await
            .map_err(|e| IpcError {
                code: "DIALOG_ERROR".to_string(),
                message: format!("Folder picker thread failed: {e}"),
            })?
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
        Ok(None)
    }
}

#[tauri::command]
pub fn get_ui_content_preferences(
    state: State<'_, AppState>,
) -> Result<UiContentPreferences, IpcError> {
    state
        .engine
        .get_ui_content_preferences()
        .map_err(Into::into)
}

#[tauri::command]
pub fn update_ui_content_preferences(
    app: AppHandle,
    state: State<'_, AppState>,
    preferences: UiContentPreferences,
) -> Result<UiContentPreferences, IpcError> {
    let saved = state.engine.update_ui_content_preferences(preferences)?;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_zoom(saved.ui_zoom_percent as f64 / 100.0);
    }
    Ok(saved)
}

/// Apple Music editorial artist art (photo, logo, accent). Returns an empty payload when disabled.
#[tauri::command]
pub async fn get_apple_artist_art(
    state: State<'_, AppState>,
    artist_name: String,
) -> Result<AppleArtistArt, IpcError> {
    let prefs = state.engine.get_ui_content_preferences()?;
    if !prefs.apple_artist_art {
        return Ok(AppleArtistArt {
            artist_name,
            ..Default::default()
        });
    }
    state
        .apple_music
        .get_artist_art(&state.engine.db, &artist_name)
        .await
        .map_err(Into::into)
}

/// Apple Music animated (motion) album artwork. Returns an empty payload when disabled.
#[tauri::command]
pub async fn get_apple_album_artwork(
    state: State<'_, AppState>,
    album_title: String,
    artist_name: String,
) -> Result<AppleAlbumArtwork, IpcError> {
    let prefs = state.engine.get_ui_content_preferences()?;
    if !prefs.apple_animated_artwork {
        return Ok(AppleAlbumArtwork {
            album_title,
            artist_name,
            ..Default::default()
        });
    }
    state
        .apple_music
        .get_album_artwork(&state.engine.db, &album_title, &artist_name)
        .await
        .map_err(Into::into)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListenTogetherRelayConfig {
    pub custom_url: Option<String>,
    pub effective_url: String,
}

fn relay_config(state: &AppState) -> Result<ListenTogetherRelayConfig, IpcError> {
    Ok(ListenTogetherRelayConfig {
        custom_url: state.listen_together.custom_relay_url()?,
        effective_url: state.listen_together.effective_relay_url()?,
    })
}

#[tauri::command]
pub fn get_listen_together_state(state: State<'_, AppState>) -> ListenTogetherState {
    state.listen_together.state()
}

#[tauri::command]
pub fn get_listen_together_relay_config(
    state: State<'_, AppState>,
) -> Result<ListenTogetherRelayConfig, IpcError> {
    relay_config(&state)
}

#[tauri::command]
pub async fn create_listen_together_room(
    state: State<'_, AppState>,
    display_name: Option<String>,
) -> Result<ListenTogetherState, IpcError> {
    state
        .listen_together
        .create_room(display_name)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn join_listen_together_room(
    state: State<'_, AppState>,
    room_code: String,
    display_name: Option<String>,
) -> Result<ListenTogetherState, IpcError> {
    state
        .listen_together
        .join_room(&room_code, display_name)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn leave_listen_together_room(
    state: State<'_, AppState>,
) -> Result<ListenTogetherState, IpcError> {
    Ok(state.listen_together.leave_room())
}

#[tauri::command]
pub fn update_listen_together_relay_url(
    state: State<'_, AppState>,
    relay_url: Option<String>,
) -> Result<ListenTogetherRelayConfig, IpcError> {
    state.listen_together.update_relay_url(relay_url)?;
    relay_config(&state)
}

#[tauri::command]
pub fn set_ui_zoom_level(
    app: AppHandle,
    state: State<'_, AppState>,
    zoom_percent: u32,
) -> Result<u32, IpcError> {
    let saved = state.engine.set_ui_zoom_level(zoom_percent)?;
    if let Some(window) = app.get_webview_window("main") {
        window
            .set_zoom(saved as f64 / 100.0)
            .map_err(|e| IpcError {
                code: "WINDOW_ERROR".to_string(),
                message: format!("Failed to apply WebView2 zoom level {saved}%: {e}"),
            })?;
    }
    Ok(saved)
}

#[tauri::command]
pub fn get_lyrics_sources_config(
    state: State<'_, AppState>,
) -> Result<LyricsSourcesConfig, IpcError> {
    state
        .engine
        .get_lyrics_sources_config()
        .map_err(Into::into)
}

#[tauri::command]
pub fn update_lyrics_sources_config(
    state: State<'_, AppState>,
    config: LyricsSourcesConfig,
) -> Result<LyricsSourcesConfig, IpcError> {
    state
        .engine
        .update_lyrics_sources_config(config)
        .map_err(Into::into)
}

#[tauri::command]
pub fn reveal_main_window(app: AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        crate::reveal_main_window_impl(&win, "frontend");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oauth_navigation_allowlists_enforce_https_and_official_hosts() {
        for raw in [
            "https://accounts.google.com/ServiceLogin",
            "https://accounts.youtube.com/accounts/SetSID",
            "https://music.youtube.com/",
            "https://www.youtube.com/signin",
            "https://youtube.com/",
            "https://consent.youtube.com/m",
        ] {
            let url = Url::parse(raw).unwrap();
            assert!(
                is_allowed_oauth_navigation(&url, YOUTUBE_LOGIN_ALLOWED_HOSTS),
                "expected YouTube OAuth URL to be allowed: {raw}"
            );
        }

        for raw in [
            "http://accounts.google.com/ServiceLogin",
            "https://evil.example.com/",
            "https://accounts.google.com.evil.com/",
            "https://open.spotify.com/",
            "javascript:alert(1)",
        ] {
            let url = Url::parse(raw).unwrap();
            assert!(
                !is_allowed_oauth_navigation(&url, YOUTUBE_LOGIN_ALLOWED_HOSTS),
                "expected URL to be blocked for YouTube login: {raw}"
            );
        }

        for raw in [
            "https://accounts.spotify.com/en/login",
            "https://open.spotify.com/",
            "https://login.spotify.com/v1/login",
            "https://www.spotify.com/",
        ] {
            let url = Url::parse(raw).unwrap();
            assert!(
                is_allowed_oauth_navigation(&url, SPOTIFY_LOGIN_ALLOWED_HOSTS),
                "expected Spotify OAuth URL to be allowed: {raw}"
            );
        }

        for raw in [
            "http://accounts.spotify.com/en/login",
            "https://evil.example.com/",
            "https://accounts.spotify.com.evil.com/",
            "https://accounts.google.com/",
        ] {
            let url = Url::parse(raw).unwrap();
            assert!(
                !is_allowed_oauth_navigation(&url, SPOTIFY_LOGIN_ALLOWED_HOSTS),
                "expected URL to be blocked for Spotify login: {raw}"
            );
        }
    }
}

#[tauri::command]
pub async fn check_for_update() -> Result<crate::updater::UpdateCheckResult, IpcError> {
    crate::updater::check_for_update().await
}

#[tauri::command]
pub async fn download_and_install_update(app: AppHandle) -> Result<(), IpcError> {
    // No URL parameters on purpose: the updater installs only the last verified check result.
    crate::updater::download_and_install_update(app).await
}
</file>

<file path="src-tauri/src/lib.rs">
use std::sync::Arc;
use std::time::Duration;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, WindowEvent};
use tracing_subscriber::EnvFilter;

use bitchord_core::models::PlaybackStatus;
use bitchord_core::{EngineEvent, PlayerEngine};

pub mod commands;
#[cfg(target_os = "windows")]
pub mod smtc;
pub mod state;
pub mod updater;
pub mod webview_solver;

use state::AppState;

fn init_engine(app: &tauri::AppHandle) -> Arc<PlayerEngine> {
    if let Ok(custom_path) = std::env::var("BITCHORD_DB_PATH") {
        let trimmed = custom_path.trim();
        if !trimmed.is_empty() {
            match PlayerEngine::new(trimmed) {
                Ok(engine) => {
                    tracing::info!(
                        db_path = trimmed,
                        "Initialized PlayerEngine using BITCHORD_DB_PATH"
                    );
                    return Arc::new(engine);
                }
                Err(err) => {
                    tracing::warn!(
                        %err,
                        db_path = trimmed,
                        "Failed to open BITCHORD_DB_PATH; falling back to default database path"
                    );
                }
            }
        }
    }

    if let Ok(mut dir) = app.path().app_local_data_dir() {
        dir.push("bitchord.db");
        if let Ok(engine) = PlayerEngine::new(&dir) {
            return Arc::new(engine);
        }
    }
    Arc::new(PlayerEngine::new_in_memory().expect("failed to initialize in-memory PlayerEngine"))
}

fn spawn_event_bridge(
    app: tauri::AppHandle,
    engine: Arc<PlayerEngine>,
    #[cfg(target_os = "windows")] smtc_controller: Option<Arc<smtc::SmtcController>>,
) {
    let mut rx = engine.subscribe();
    let app_for_events = app.clone();
    let engine_for_events = Arc::clone(&engine);
    tauri::async_runtime::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(event) => match event {
                    EngineEvent::StateChanged(payload) => {
                        let is_playing = payload.status == PlaybackStatus::Playing;
                        #[cfg(target_os = "windows")]
                        if let Some(ref ctrl) = smtc_controller {
                            ctrl.update_status(payload.status);
                        }
                        let _ = app_for_events.emit("player://state-changed", payload);
                        if is_playing {
                            let eng = Arc::clone(&engine_for_events);
                            tauri::async_runtime::spawn(async move {
                                if let Err(err) = eng.prebuffer_next_in_queue(true).await {
                                    tracing::debug!(%err, "Background Standby Deck pre-buffer skipped");
                                }
                            });
                        }
                    }
                    EngineEvent::TrackChanged(payload) => {
                        #[cfg(target_os = "windows")]
                        if let Some(ref ctrl) = smtc_controller {
                            ctrl.update_track(payload.as_ref());
                        }
                        let _ = app_for_events.emit("player://track-changed", payload);
                    }
                    EngineEvent::TrackEnded(payload) => {
                        // Automatically advance and play the next track in Up Next when available.
                        let eng = Arc::clone(&engine_for_events);
                        let app_next = app_for_events.clone();
                        #[cfg(target_os = "windows")]
                        let smtc_next = smtc_controller.clone();
                        tauri::async_runtime::spawn(async move {
                            match eng.play_next_in_queue(true).await {
                                Ok(Some(_)) => {}
                                Ok(None) => {
                                    #[cfg(target_os = "windows")]
                                    if let Some(ref ctrl) = smtc_next {
                                        ctrl.update_status(payload.status);
                                    }
                                    let _ = app_next.emit("player://state-changed", payload);
                                }
                                Err(err) => {
                                    tracing::warn!(
                                        %err,
                                        "Failed to auto-advance to next track in Up Next"
                                    );
                                    #[cfg(target_os = "windows")]
                                    if let Some(ref ctrl) = smtc_next {
                                        ctrl.update_status(payload.status);
                                    }
                                    let _ = app_next.emit("player://state-changed", payload);
                                }
                            }
                        });
                    }
                    EngineEvent::PlaybackError { message, state } => {
                        #[cfg(target_os = "windows")]
                        if let Some(ref ctrl) = smtc_controller {
                            ctrl.update_status(state.status);
                        }
                        let _ = app_for_events.emit("player://state-changed", state);
                        let _ = app_for_events.emit(
                            "player://playback-error",
                            serde_json::json!({ "message": message }),
                        );
                    }
                    EngineEvent::PlaybackNotice(payload) => {
                        let _ = app_for_events.emit("player://playback-notice", payload);
                    }
                    EngineEvent::Progress {
                        position_ms,
                        duration_ms,
                    } => {
                        let _ = app_for_events.emit(
                            "player://progress",
                            serde_json::json!({
                                "positionMs": position_ms,
                                "durationMs": duration_ms,
                            }),
                        );
                    }
                    EngineEvent::VolumeChanged { volume, muted } => {
                        let _ = app_for_events.emit(
                            "player://volume-changed",
                            serde_json::json!({
                                "volume": volume,
                                "muted": muted,
                            }),
                        );
                    }
                    EngineEvent::AudioFormatChanged(payload) => {
                        let _ = app_for_events.emit("player://audio-format-changed", payload);
                    }
                    EngineEvent::PaletteChanged(payload) => {
                        let _ = app_for_events.emit("player://palette-changed", payload);
                    }
                    EngineEvent::QueueChanged(payload) => {
                        let _ = app_for_events.emit("player://queue-changed", &payload);
                        // Keep the Standby Deck pre-buffered with the next track (including AutoPlay)
                        // for gapless / crossfaded transitions whenever playback is active.
                        let status = engine_for_events.playback_state().status;
                        if matches!(status, PlaybackStatus::Playing | PlaybackStatus::Paused) {
                            let eng = Arc::clone(&engine_for_events);
                            tauri::async_runtime::spawn(async move {
                                if let Err(err) = eng.prebuffer_next_in_queue(true).await {
                                    tracing::debug!(%err, "Background Standby Deck pre-buffer skipped");
                                }
                            });
                        }
                    }
                    EngineEvent::YouTubeAuthChanged(payload) => {
                        let _ = app_for_events.emit("auth://youtube-changed", payload);
                    }
                    EngineEvent::SpotifyAuthChanged(payload) => {
                        let _ = app_for_events.emit("auth://spotify-changed", payload);
                    }
                    EngineEvent::SpotifySyncProgress(payload) => {
                        let _ = app_for_events.emit("spotify://sync-progress", payload);
                    }
                    EngineEvent::DiscordStatusChanged(payload) => {
                        let _ = app_for_events.emit("discord://status-changed", payload);
                    }
                    EngineEvent::ListenTogetherChanged(payload) => {
                        let _ = app_for_events.emit("listen-together://changed", payload);
                    }
                },
                Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                    tracing::debug!(skipped, "Event bridge lagged behind EngineEvent channel");
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    });

    // Lightweight 100ms sample-clock progress emitter while playing so the frontend stays synced
    // with high precision for synced lyrics without polling IPC commands aggressively.
    tauri::async_runtime::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_millis(100));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut last_emitted_pos: u64 = u64::MAX;
        loop {
            ticker.tick().await;
            let st = engine.playback_state();
            if st.status == PlaybackStatus::Playing && st.position_ms != last_emitted_pos {
                last_emitted_pos = st.position_ms;
                let _ = app.emit(
                    "player://progress",
                    serde_json::json!({
                        "positionMs": st.position_ms,
                        "durationMs": st.duration_ms,
                    }),
                );
            }
        }
    });
}

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let toggle_item = MenuItem::with_id(app, "toggle", "Show / Hide BitChord", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&toggle_item, &quit_item])?;

    let mut builder = TrayIconBuilder::with_id("bitchord-tray")
        .menu(&menu)
        .tooltip("BitChord")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "toggle" => {
                if let Some(win) = app.get_webview_window("main") {
                    if win.is_visible().unwrap_or(false) {
                        let _ = win.hide();
                    } else {
                        if win.is_minimized().unwrap_or(false) {
                            let _ = win.unminimize();
                        }
                        let _ = win.show();
                        let _ = win.set_focus();
                    }
                }
            }
            "quit" => {
                if let Some(state) = app.try_state::<AppState>() {
                    state.engine.shutdown_discord_rpc();
                    state.engine.shutdown_web_remix_solver();
                }
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                if let Some(win) = tray.app_handle().get_webview_window("main") {
                    if win.is_minimized().unwrap_or(false) {
                        let _ = win.unminimize();
                    }
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    } else {
        tracing::warn!("default_window_icon() returned None; tray icon may not have an image");
    }

    match builder.build(app) {
        Ok(_) => {
            tracing::info!("Windows System Tray icon created successfully");
            Ok(())
        }
        Err(err) => {
            tracing::error!(%err, "Failed to create Windows System Tray icon");
            Err(err)
        }
    }
}

#[cfg(target_os = "windows")]
fn dark_background_brush() -> isize {
    use std::sync::OnceLock;
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::Graphics::Gdi::CreateSolidBrush;

    static BRUSH: OnceLock<isize> = OnceLock::new();
    *BRUSH.get_or_init(|| unsafe { CreateSolidBrush(COLORREF(0x001F_1F1F)).0 as isize })
}

#[cfg(target_os = "windows")]
fn configure_win32_dark_mode(hwnd_raw: isize) {
    use core::ffi::c_void;
    use windows::Win32::Foundation::{BOOL, HWND};
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_COLOR_NONE,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
    };
    use windows::Win32::UI::WindowsAndMessaging::GCLP_HBRBACKGROUND;

    unsafe {
        let hwnd = HWND(hwnd_raw as *mut c_void);

        // Replace the Win32 window class background brush so native backing areas never paint white.
        let brush = dark_background_brush();
        if brush != 0 {
            #[cfg(target_pointer_width = "64")]
            {
                use windows::Win32::UI::WindowsAndMessaging::SetClassLongPtrW;
                SetClassLongPtrW(hwnd, GCLP_HBRBACKGROUND, brush);
            }
            #[cfg(target_pointer_width = "32")]
            {
                use windows::Win32::UI::WindowsAndMessaging::SetClassLongW;
                SetClassLongW(hwnd, GCLP_HBRBACKGROUND, brush as i32);
            }
        }

        let dark_mode = BOOL(1);
        if let Err(err) = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_mode as *const BOOL as *const c_void,
            std::mem::size_of::<BOOL>() as u32,
        ) {
            tracing::debug!(%err, "DWMWA_USE_IMMERSIVE_DARK_MODE attribute not applied");
        }

        // Disable the Windows 11 DWM border around frameless windows so no white outline appears.
        let border_none: u32 = DWMWA_COLOR_NONE;
        if let Err(err) = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border_none as *const u32 as *const c_void,
            std::mem::size_of::<u32>() as u32,
        ) {
            tracing::debug!(%err, "DWMWA_BORDER_COLOR attribute not applied");
        }

        // Match the non-client caption color to dark --pageBG (#1f1f1f in COLORREF BGR).
        let caption_dark: u32 = 0x001F_1F1F;
        if let Err(err) = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR,
            &caption_dark as *const u32 as *const c_void,
            std::mem::size_of::<u32>() as u32,
        ) {
            tracing::debug!(%err, "DWMWA_CAPTION_COLOR attribute not applied");
        }
    }
}

#[cfg(target_os = "windows")]
fn log_win32_window_geometry(hwnd_raw: isize, source: &'static str, is_maximized: bool) {
    use core::ffi::c_void;
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClientRect, GetWindowLongW, GetWindowRect, GWL_EXSTYLE, GWL_STYLE,
    };

    unsafe {
        let hwnd = HWND(hwnd_raw as *mut c_void);
        let mut win_rect = RECT::default();
        let mut client_rect = RECT::default();
        let mut dwm_rect = RECT::default();
        let _ = GetWindowRect(hwnd, &mut win_rect);
        let _ = GetClientRect(hwnd, &mut client_rect);
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut dwm_rect as *mut RECT as *mut c_void,
            std::mem::size_of::<RECT>() as u32,
        );
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let _ = GetMonitorInfoW(mon, &mut mi);
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;

        tracing::info!(
            source,
            is_maximized,
            win_rect = format_args!(
                "({},{},{},{})",
                win_rect.left, win_rect.top, win_rect.right, win_rect.bottom
            ),
            client_rect = format_args!("{}x{}", client_rect.right, client_rect.bottom),
            dwm_rect = format_args!(
                "({},{},{},{})",
                dwm_rect.left, dwm_rect.top, dwm_rect.right, dwm_rect.bottom
            ),
            work_area = format_args!(
                "({},{},{},{})",
                mi.rcWork.left, mi.rcWork.top, mi.rcWork.right, mi.rcWork.bottom
            ),
            style = format_args!("0x{:08X}", style),
            ex_style = format_args!("0x{:08X}", ex_style),
            "Main window revealed"
        );
    }
}

pub(crate) fn reveal_main_window_impl(win: &tauri::WebviewWindow, source: &'static str) {
    if win.is_visible().unwrap_or(false) {
        return;
    }

    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = win.hwnd() {
        configure_win32_dark_mode(hwnd.0 as isize);
    }

    if !win.is_maximized().unwrap_or(false) {
        let _ = win.maximize();
    }
    let _ = win.show();
    let _ = win.set_focus();

    let is_maximized = win.is_maximized().unwrap_or(false);
    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = win.hwnd() {
        let hwnd_raw = hwnd.0 as isize;
        configure_win32_dark_mode(hwnd_raw);
        log_win32_window_geometry(hwnd_raw, source, is_maximized);
    }
    #[cfg(not(target_os = "windows"))]
    tracing::info!(source, is_maximized, "Main window revealed");
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    tauri::Builder::default()
        .setup(|app| {
            let engine = init_engine(app.handle());
            let web_remix_solver =
                Arc::new(webview_solver::WebView2RemixSolver::new(app.handle().clone()));
            engine.set_web_remix_solver(Some(web_remix_solver));

            #[cfg(target_os = "windows")]
            let mut smtc_controller: Option<Arc<smtc::SmtcController>> = None;

            let saved_zoom_percent = engine
                .get_ui_content_preferences()
                .map(|p| p.ui_zoom_percent)
                .unwrap_or(100);

            let windows = app.webview_windows();
            tracing::info!(
                window_count = windows.len(),
                saved_zoom_percent,
                "Configuring Tauri webview windows"
            );

            for (label, window) in windows {
                let is_main = label == "main";
                tracing::info!(%label, "Configuring hidden webview window before first paint");
                if is_main {
                    if let Err(err) = window.set_zoom(saved_zoom_percent as f64 / 100.0) {
                        tracing::warn!(%err, saved_zoom_percent, "Failed to restore saved WebView2 zoom");
                    }
                    let _ = window.set_skip_taskbar(false);
                }

                #[cfg(target_os = "windows")]
                match window.hwnd() {
                    Ok(hwnd) => {
                        let hwnd_raw = hwnd.0 as isize;
                        configure_win32_dark_mode(hwnd_raw);
                        if smtc_controller.is_none() {
                            match smtc::SmtcController::attach(hwnd_raw, Arc::clone(&engine)) {
                                Ok(ctrl) => smtc_controller = Some(Arc::new(ctrl)),
                                Err(err) => tracing::warn!(%err, "Failed to attach Windows SMTC"),
                            }
                        }
                    }
                    Err(err) => tracing::warn!(%err, "Failed to read window HWND"),
                }
            }

            // Safety fallback: reveal the main window if the frontend fails to invoke reveal_main_window.
            let app_handle_fallback = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_millis(3000)).await;
                if let Some(win) = app_handle_fallback.get_webview_window("main") {
                    if !win.is_visible().unwrap_or(false) {
                        tracing::warn!(
                            "Main window still hidden after 3000ms; showing via Rust fallback"
                        );
                        reveal_main_window_impl(&win, "rust-fallback");
                    }
                }
            });

            #[cfg(target_os = "windows")]
            spawn_event_bridge(app.handle().clone(), Arc::clone(&engine), smtc_controller);
            #[cfg(not(target_os = "windows"))]
            spawn_event_bridge(app.handle().clone(), Arc::clone(&engine));

            // Restore last persisted playback session (paused) with ATV resolution before add-on lookup.
            let engine_for_restore = Arc::clone(&engine);
            tauri::async_runtime::spawn(async move {
                if let Err(err) = engine_for_restore.restore_last_session(true).await {
                    tracing::debug!(%err, "Startup last-session restore skipped");
                }
            });

            let listen_together = Arc::new(bitchord_core::listen_together::ListenTogetherManager::new(
                Arc::clone(&engine),
            ));
            let apple_music = match bitchord_core::apple_music::AppleMusicClient::new() {
                Ok(client) => client,
                Err(err) => {
                    tracing::error!(%err, "Failed to initialize Apple Music client");
                    return Err(Box::new(err));
                }
            };
            app.manage(AppState {
                engine,
                listen_together,
                apple_music,
            });
            if let Err(err) = setup_tray(app) {
                tracing::error!(%err, "Continuing startup without system tray icon");
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    // Keep background playback alive by minimizing/hiding to Windows System Tray.
                    let _ = window.hide();
                    api.prevent_close();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_info,
            commands::reveal_main_window,
            commands::open_youtube_login,
            commands::get_youtube_auth_status,
            commands::list_youtube_accounts,
            commands::switch_youtube_account,
            commands::remove_youtube_account,
            commands::logout_youtube,
            commands::open_spotify_login,
            commands::get_spotify_auth_status,
            commands::logout_spotify,
            commands::list_spotify_playlists,
            commands::sync_spotify_playlist,
            commands::list_local_playlists,
            commands::create_local_playlist,
            commands::add_track_to_local_playlist,
            commands::delete_local_playlist,
            commands::add_track_to_youtube_playlist,
            commands::create_youtube_playlist,
            commands::get_user_playlists,
            commands::get_liked_songs,
            commands::get_library_albums,
            commands::get_library_artists,
            commands::get_playlist_tracks,
            commands::set_track_liked,
            commands::get_home_feed,
            commands::get_home_feed_continuation,
            commands::get_moods_and_genres,
            commands::get_explore_feed,
            commands::get_browse_category,
            commands::get_search_suggestions,
            commands::search_tracks,
            commands::search_catalog,
            commands::get_album_detail,
            commands::get_artist_detail,
            commands::get_playback_state,
            commands::play_track,
            commands::play_context,
            commands::play_video_id,
            commands::toggle_playback,
            commands::seek_to,
            commands::set_volume,
            commands::set_muted,
            commands::set_crossfade_seconds,
            commands::list_audio_output_devices,
            commands::set_audio_output_device,
            commands::get_dsp_settings,
            commands::update_dsp_settings,
            commands::get_queue,
            commands::enqueue_next,
            commands::enqueue_end,
            commands::remove_queue_item,
            commands::clear_user_queue,
            commands::set_repeat_mode,
            commands::toggle_shuffle,
            commands::set_autoplay_enabled,
            commands::refresh_autoplay_queue,
            commands::play_next_track,
            commands::play_previous_track,
            commands::jump_to_queue_index,
            commands::fetch_lyrics,
            commands::extract_track_palette,
            commands::list_addons,
            commands::install_addon,
            commands::toggle_addon,
            commands::reorder_addons,
            commands::remove_addon,
            commands::set_addon_quality,
            commands::get_addon_resolution_mode,
            commands::set_addon_resolution_mode,
            commands::upgrade_current_track_to_lossless,
            commands::switch_current_track_to_youtube,
            commands::get_discord_rpc_settings,
            commands::update_discord_rpc_settings,
            commands::get_discord_rpc_status,
            commands::get_replay_stats,
            commands::export_backup_data,
            commands::import_backup_data,
            commands::list_local_folders,
            commands::add_local_folder,
            commands::remove_local_folder,
            commands::configure_network_share,
            commands::scan_local_library,
            commands::get_local_tracks,
            commands::get_local_library_settings,
            commands::set_local_filter_non_music,
            commands::pick_local_folder,
            commands::get_ui_content_preferences,
            commands::update_ui_content_preferences,
        commands::get_apple_artist_art,
        commands::get_apple_album_artwork,
        commands::get_listen_together_state,
        commands::get_listen_together_relay_config,
        commands::create_listen_together_room,
        commands::join_listen_together_room,
        commands::leave_listen_together_room,
        commands::update_listen_together_relay_url,
            commands::set_ui_zoom_level,
            commands::check_for_update,
            commands::download_and_install_update,
            commands::get_lyrics_sources_config,
            commands::update_lyrics_sources_config,
        ])
        .build(tauri::generate_context!())
        .expect("error while building BitChord Desktop")
        .run(|app_handle, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                if let Some(state) = app_handle.try_state::<AppState>() {
                    state.engine.shutdown_discord_rpc();
                    state.engine.shutdown_web_remix_solver();
                }
            }
        });
}
</file>

</files>
