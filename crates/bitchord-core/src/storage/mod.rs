pub mod dpapi;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::{Datelike, Local, TimeZone, Utc};
use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::error::{CoreError, CoreResult};
use crate::models::{
    is_valid_ui_zoom_percent, AddonCapabilityFlags, AddonConfig, AddonResolutionMode,
    BackupAddonRecord, BackupAppSettingRecord, BackupImportSummary, BackupPayload,
    BackupPlaylistRecord, BackupPlaylistTrackRecord, DiscordRpcSettings, DspSettings, LocalFolder,
    LocalLibrarySettings, LocalPlaylist, LocalSourceKind, LocalTrack, LyricDocument, LyricSyncType,
    LyricsSourcesConfig, PersistedPlaybackSession, PlaybackHistoryEntry, QueueTier,
    ReplayAlbumStat, ReplayArtistStat, ReplaySongStat, ReplayStats, StoredAuthSession, Track,
    UiContentPreferences, BACKUP_FORMAT_VERSION, NON_MUSIC_FILTER_MIN_DURATION_MS,
    VALID_UI_ZOOM_LEVELS, ArtistRef,
};

const CURRENT_SCHEMA_VERSION: i32 = 8;
/// Default 24-hour TTL for cached Moods & Genres category cover URLs.
pub const MOOD_COVER_CACHE_TTL_SECS: i64 = 24 * 60 * 60;
pub const SETTING_ADDON_RESOLUTION_MODE: &str = "addon_resolution_mode";
pub const SETTING_DISCORD_RPC_ENABLED: &str = "discord_rpc_enabled";
pub const SETTING_DISCORD_SHOW_LOSSLESS_BADGE: &str = "discord_show_lossless_badge";
pub const SETTING_DISCORD_CLEAR_ON_PAUSE: &str = "discord_clear_on_pause";
pub const SETTING_DISCORD_CLIENT_ID: &str = "discord_client_id";
pub const SETTING_AUDIO_DSP_SETTINGS: &str = "audio_dsp_settings";
pub const SETTING_AUDIO_OUTPUT_DEVICE: &str = "audio_output_device";
pub const SETTING_LOCAL_FILTER_NON_MUSIC: &str = "local_filter_non_music";
pub const SETTING_UI_CONTENT_PREFERENCES: &str = "ui_content_preferences";
pub const SETTING_LYRICS_SOURCES_CONFIG: &str = "lyrics_sources_config";
pub const SETTING_AUTOPLAY_ENABLED: &str = "autoplay_enabled";
pub const SETTING_LAST_PLAYBACK_SESSION: &str = "last_playback_session";
pub const SETTING_LISTEN_TOGETHER_RELAY_URL: &str = "listen_together_relay_url";
/// 24-hour TTL for cached Apple Music artist/album metadata.
pub const APPLE_MUSIC_CACHE_TTL_SECS: i64 = 24 * 60 * 60;
/// Maximum allowed byte size of a backup JSON payload (16 MiB).
pub const MAX_BACKUP_JSON_BYTES: usize = 16 * 1024 * 1024;
/// Maximum number of playback history records accepted in a single backup import.
pub const MAX_BACKUP_PLAYBACK_HISTORY: usize = 50_000;
/// Maximum number of playlists accepted in a single backup import.
pub const MAX_BACKUP_PLAYLISTS: usize = 1_000;
/// Maximum number of playlist track records accepted in a single backup import.
pub const MAX_BACKUP_PLAYLIST_TRACKS: usize = 50_000;
/// Maximum number of add-ons accepted in a single backup import.
pub const MAX_BACKUP_ADDONS: usize = 50;
/// Maximum number of app_settings entries accepted in a single backup import.
pub const MAX_BACKUP_APP_SETTINGS: usize = 200;

/// Allowlist of official application setting keys permitted during backup import.
const ALLOWED_BACKUP_SETTING_KEYS: &[&str] = &[
    "crossfade_seconds",
    "ui_theme",
    SETTING_ADDON_RESOLUTION_MODE,
    "discord_rpc_settings",
    SETTING_DISCORD_RPC_ENABLED,
    SETTING_DISCORD_SHOW_LOSSLESS_BADGE,
    SETTING_DISCORD_CLEAR_ON_PAUSE,
    SETTING_DISCORD_CLIENT_ID,
    "dsp_settings",
    SETTING_AUDIO_DSP_SETTINGS,
    SETTING_AUDIO_OUTPUT_DEVICE,
    SETTING_AUTOPLAY_ENABLED,
    SETTING_UI_CONTENT_PREFERENCES,
    SETTING_LYRICS_SOURCES_CONFIG,
    "local_library_settings",
    SETTING_LOCAL_FILTER_NON_MUSIC,
    SETTING_LAST_PLAYBACK_SESSION,
    SETTING_LISTEN_TOGETHER_RELAY_URL,
];

/// Thread-safe SQLite persistence layer backed by `rusqlite` (`bundled`).
pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    /// Returns the default on-disk database path (`%LOCALAPPDATA%\BitChord\bitchord.db` on Windows).
    pub fn default_db_path() -> PathBuf {
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            if !local_app_data.trim().is_empty() {
                return PathBuf::from(local_app_data)
                    .join("BitChord")
                    .join("bitchord.db");
            }
        }
        if let Ok(xdg_data) = std::env::var("XDG_DATA_HOME") {
            if !xdg_data.trim().is_empty() {
                return PathBuf::from(xdg_data).join("BitChord").join("bitchord.db");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home)
                    .join(".local")
                    .join("share")
                    .join("BitChord")
                    .join("bitchord.db");
            }
        }
        PathBuf::from("bitchord.db")
    }

    /// Opens or creates an on-disk SQLite database with WAL mode and schema migrations.
    pub fn open(path: impl AsRef<Path>) -> CoreResult<Self> {
        if let Some(parent) = path.as_ref().parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| {
                    crate::error::CoreError::InvalidInput(format!(
                        "Failed to create database directory: {e}"
                    ))
                })?;
            }
        }
        let conn = Connection::open(path)?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.init_schema(true)?;
        Ok(db)
    }

    /// Opens an isolated in-memory SQLite database (ideal for tests and CLI dry runs).
    pub fn open_in_memory() -> CoreResult<Self> {
        let conn = Connection::open_in_memory()?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.init_schema(false)?;
        Ok(db)
    }

    fn init_schema(&self, enable_wal: bool) -> CoreResult<()> {
        let mut conn = self.conn.lock().expect("database mutex poisoned");
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )?;
        if enable_wal {
            conn.execute_batch("PRAGMA journal_mode = WAL;")?;
        }

        let version: i32 = conn.query_row("PRAGMA user_version;", [], |row| row.get(0))?;
        if version < 1 {
            conn.execute_batch(
                r#"
                CREATE TABLE IF NOT EXISTS addons (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    base_url TEXT NOT NULL UNIQUE,
                    version TEXT NOT NULL DEFAULT '',
                    description TEXT NOT NULL DEFAULT '',
                    enabled INTEGER NOT NULL DEFAULT 1,
                    priority INTEGER NOT NULL DEFAULT 0,
                    allow_downloads INTEGER NOT NULL DEFAULT 1,
                    check_valid_lossless INTEGER NOT NULL DEFAULT 0,
                    bitchord_auth INTEGER NOT NULL DEFAULT 0,
                    quality_options_json TEXT NOT NULL DEFAULT '[]',
                    picked_quality TEXT,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS playlists (
                    id TEXT PRIMARY KEY,
                    title TEXT NOT NULL,
                    description TEXT NOT NULL DEFAULT '',
                    remote_browse_id TEXT,
                    thumbnail_url TEXT,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS playlist_tracks (
                    playlist_id TEXT NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
                    position INTEGER NOT NULL,
                    video_id TEXT NOT NULL,
                    title TEXT NOT NULL,
                    artist TEXT NOT NULL,
                    album TEXT,
                    duration_ms INTEGER,
                    thumbnail_url TEXT,
                    added_at INTEGER NOT NULL,
                    PRIMARY KEY (playlist_id, position)
                );

                CREATE TABLE IF NOT EXISTS playback_history (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    video_id TEXT NOT NULL,
                    title TEXT NOT NULL,
                    artist TEXT NOT NULL,
                    album TEXT,
                    duration_ms INTEGER,
                    thumbnail_url TEXT,
                    source_name TEXT,
                    played_at INTEGER NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_history_played_at
                    ON playback_history(played_at DESC);

                CREATE TABLE IF NOT EXISTS track_cache (
                    video_id TEXT PRIMARY KEY,
                    metadata_json TEXT NOT NULL,
                    palette_json TEXT,
                    updated_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS lyrics_cache (
                    cache_key TEXT PRIMARY KEY,
                    provider TEXT NOT NULL,
                    sync_type TEXT NOT NULL,
                    content TEXT NOT NULL,
                    fetched_at INTEGER NOT NULL,
                    expires_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS app_settings (
                    key TEXT PRIMARY KEY,
                    value_json TEXT NOT NULL,
                    updated_at INTEGER NOT NULL
                );

                PRAGMA user_version = 1;
                "#,
            )?;
        }
        if version < 2 {
            conn.execute_batch(
                r#"
                CREATE TABLE IF NOT EXISTS auth_sessions (
                    provider TEXT PRIMARY KEY,
                    cookie_header TEXT NOT NULL,
                    sapisid TEXT NOT NULL,
                    auth_user TEXT NOT NULL,
                    display_name TEXT,
                    avatar_url TEXT,
                    updated_at INTEGER NOT NULL
                );

                PRAGMA user_version = 2;
                "#,
            )?;
        }
        if version < 3 {
            // Safe v2 -> v3 migration preserving existing single-account sessions while
            // upgrading auth_sessions to support multiple accounts per provider.
            conn.execute_batch(
                r#"
                CREATE TABLE IF NOT EXISTS auth_sessions_v3 (
                    account_id TEXT PRIMARY KEY,
                    provider TEXT NOT NULL DEFAULT 'youtube_music',
                    cookie_header TEXT NOT NULL,
                    sapisid TEXT NOT NULL,
                    auth_user TEXT NOT NULL,
                    display_name TEXT,
                    email TEXT,
                    avatar_url TEXT,
                    is_active INTEGER NOT NULL DEFAULT 0,
                    updated_at INTEGER NOT NULL
                );

                INSERT OR IGNORE INTO auth_sessions_v3 (
                    account_id, provider, cookie_header, sapisid, auth_user,
                    display_name, email, avatar_url, is_active, updated_at
                )
                SELECT
                    CASE
                        WHEN display_name IS NOT NULL AND trim(display_name) != ''
                            THEN provider || ':' || lower(trim(display_name)) || ':' || auth_user
                        ELSE provider || ':default:' || auth_user
                    END,
                    provider,
                    cookie_header,
                    sapisid,
                    auth_user,
                    display_name,
                    NULL,
                    avatar_url,
                    1,
                    updated_at
                FROM auth_sessions;

                DROP TABLE auth_sessions;
                ALTER TABLE auth_sessions_v3 RENAME TO auth_sessions;
                CREATE INDEX IF NOT EXISTS idx_auth_sessions_provider_active
                    ON auth_sessions(provider, is_active DESC, updated_at DESC);

                PRAGMA user_version = 3;
                "#,
            )?;
        }
        if version < 4 {
            // Safe v3 -> v4 migration adding `duration_listened_ms` to `playback_history`
            // for accurate local Replay statistics.
            let has_duration_listened: bool = conn
                .prepare("PRAGMA table_info(playback_history)")?
                .query_map([], |row| row.get::<_, String>(1))?
                .filter_map(Result::ok)
                .any(|col| col == "duration_listened_ms");

            if !has_duration_listened {
                conn.execute_batch(
                    "ALTER TABLE playback_history ADD COLUMN duration_listened_ms INTEGER NOT NULL DEFAULT 0;",
                )?;
            }
            conn.execute_batch("PRAGMA user_version = 4;")?;
        }
        if version < 5 {
            // Safe v4 -> v5 migration adding local music & SMB/WebDAV network share index tables.
            conn.execute_batch(
                r#"
                CREATE TABLE IF NOT EXISTS local_folders (
                    id TEXT PRIMARY KEY,
                    kind TEXT NOT NULL DEFAULT 'local',
                    name TEXT NOT NULL,
                    path TEXT NOT NULL UNIQUE,
                    username TEXT,
                    password TEXT,
                    enabled INTEGER NOT NULL DEFAULT 1,
                    last_scanned_at INTEGER,
                    track_count INTEGER NOT NULL DEFAULT 0,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS local_tracks (
                    id TEXT PRIMARY KEY,
                    folder_id TEXT NOT NULL REFERENCES local_folders(id) ON DELETE CASCADE,
                    source_kind TEXT NOT NULL DEFAULT 'local',
                    file_path TEXT NOT NULL UNIQUE,
                    title TEXT NOT NULL,
                    artist TEXT NOT NULL,
                    album TEXT,
                    track_number INTEGER,
                    duration_ms INTEGER,
                    codec TEXT,
                    sample_rate_hz INTEGER,
                    bit_depth INTEGER,
                    channels INTEGER,
                    bitrate_kbps INTEGER,
                    file_size INTEGER,
                    modified_at INTEGER,
                    artwork_data_url TEXT,
                    indexed_at INTEGER NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_local_tracks_folder
                    ON local_tracks(folder_id);
                CREATE INDEX IF NOT EXISTS idx_local_tracks_artist_album
                    ON local_tracks(artist, album, track_number, title);

                PRAGMA user_version = 5;
                "#,
            )?;
        }
        if version < 6 {
            // Safe v5 -> v6 migration adding persistent Moods & Genres category cover cache (24h TTL).
            conn.execute_batch(
                r#"
                CREATE TABLE IF NOT EXISTS mood_cover_cache (
                    params TEXT PRIMARY KEY,
                    thumbnail_url TEXT NOT NULL,
                    fetched_at INTEGER NOT NULL,
                    expires_at INTEGER NOT NULL
                );

                PRAGMA user_version = 6;
                "#,
            )?;
        }
        if version < 7 {
            // Safe v6 -> v7 migration adding Apple Music metadata cache (24h TTL).
            conn.execute_batch(
                r#"
                CREATE TABLE IF NOT EXISTS apple_music_cache (
                    cache_key TEXT PRIMARY KEY,
                    payload_json TEXT NOT NULL,
                    fetched_at INTEGER NOT NULL,
                    expires_at INTEGER NOT NULL
                );

                PRAGMA user_version = 7;
                "#,
            )?;
        }
        if version < CURRENT_SCHEMA_VERSION {
            // Safe v7 -> v8 migration encrypting legacy plaintext credentials at rest via DPAPI.
            let tx = conn.transaction()?;

            {
                let mut auth_rows: Vec<(String, String, String)> = Vec::new();
                {
                    let mut stmt = tx.prepare(
                        "SELECT account_id, cookie_header, sapisid FROM auth_sessions",
                    )?;
                    let rows = stmt.query_map([], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, String>(2)?,
                        ))
                    })?;
                    for row in rows {
                        auth_rows.push(row?);
                    }
                }
                for (account_id, cookie_header, sapisid) in auth_rows {
                    let needs_cookie =
                        !cookie_header.is_empty() && !dpapi::is_encrypted(&cookie_header);
                    let needs_sapisid = !sapisid.is_empty() && !dpapi::is_encrypted(&sapisid);
                    if needs_cookie || needs_sapisid {
                        let enc_cookie = dpapi::encrypt_string(&cookie_header)?;
                        let enc_sapisid = dpapi::encrypt_string(&sapisid)?;
                        tx.execute(
                            "UPDATE auth_sessions SET cookie_header = ?1, sapisid = ?2 WHERE account_id = ?3",
                            params![enc_cookie, enc_sapisid, account_id],
                        )?;
                    }
                }
            }

            {
                let mut folder_rows: Vec<(String, String)> = Vec::new();
                {
                    let mut stmt = tx.prepare(
                        "SELECT id, password FROM local_folders WHERE password IS NOT NULL AND password != ''",
                    )?;
                    let rows = stmt.query_map([], |row| {
                        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                    })?;
                    for row in rows {
                        folder_rows.push(row?);
                    }
                }
                for (id, password) in folder_rows {
                    if !dpapi::is_encrypted(&password) {
                        let enc_password = dpapi::encrypt_string(&password)?;
                        tx.execute(
                            "UPDATE local_folders SET password = ?1 WHERE id = ?2",
                            params![enc_password, id],
                        )?;
                    }
                }
            }

            tx.execute_batch("PRAGMA user_version = 8;")?;
            tx.commit()?;
        }
        Ok(())
    }

    /// Returns the active SQLite journal mode (e.g. `wal` or `memory`).
    pub fn journal_mode(&self) -> CoreResult<String> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let mode: String = conn.query_row("PRAGMA journal_mode;", [], |row| row.get(0))?;
        Ok(mode)
    }

    /// Returns the current SQLite `PRAGMA user_version`.
    pub fn schema_version(&self) -> CoreResult<i32> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let version: i32 = conn.query_row("PRAGMA user_version;", [], |row| row.get(0))?;
        Ok(version)
    }

    fn map_addon_row(row: &Row<'_>) -> rusqlite::Result<AddonConfig> {
        Ok(AddonConfig {
            id: row.get(0)?,
            name: row.get(1)?,
            base_url: row.get(2)?,
            version: row.get(3)?,
            description: row.get(4)?,
            enabled: row.get::<_, i64>(5)? != 0,
            priority: row.get(6)?,
            capabilities: AddonCapabilityFlags {
                allow_downloads: row.get::<_, i64>(7)? != 0,
                check_valid_lossless: row.get::<_, i64>(8)? != 0,
                bitchord_auth: row.get::<_, i64>(9)? != 0,
            },
            quality_options_json: row.get(10)?,
            picked_quality: row.get(11)?,
        })
    }

    /// Lists all configured add-ons ordered by ascending priority.
    pub fn list_addons(&self) -> CoreResult<Vec<AddonConfig>> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let mut stmt = conn.prepare(
            r#"
            SELECT id, name, base_url, version, description, enabled, priority,
                   allow_downloads, check_valid_lossless, bitchord_auth,
                   quality_options_json, picked_quality
            FROM addons
            ORDER BY priority ASC, created_at ASC
            "#,
        )?;
        let rows = stmt.query_map([], Self::map_addon_row)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Lists only enabled add-ons ordered by ascending priority.
    pub fn list_enabled_addons(&self) -> CoreResult<Vec<AddonConfig>> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let mut stmt = conn.prepare(
            r#"
            SELECT id, name, base_url, version, description, enabled, priority,
                   allow_downloads, check_valid_lossless, bitchord_auth,
                   quality_options_json, picked_quality
            FROM addons
            WHERE enabled != 0
            ORDER BY priority ASC, created_at ASC
            "#,
        )?;
        let rows = stmt.query_map([], Self::map_addon_row)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Fetches a single add-on by its ID.
    pub fn get_addon(&self, addon_id: &str) -> CoreResult<Option<AddonConfig>> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let row = conn
            .query_row(
                r#"
                SELECT id, name, base_url, version, description, enabled, priority,
                       allow_downloads, check_valid_lossless, bitchord_auth,
                       quality_options_json, picked_quality
                FROM addons
                WHERE id = ?1
                "#,
                params![addon_id],
                Self::map_addon_row,
            )
            .optional()?;
        Ok(row)
    }

    /// Fetches a single add-on by its normalized `base_url`.
    pub fn get_addon_by_base_url(&self, base_url: &str) -> CoreResult<Option<AddonConfig>> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let row = conn
            .query_row(
                r#"
                SELECT id, name, base_url, version, description, enabled, priority,
                       allow_downloads, check_valid_lossless, bitchord_auth,
                       quality_options_json, picked_quality
                FROM addons
                WHERE base_url = ?1
                "#,
                params![base_url],
                Self::map_addon_row,
            )
            .optional()?;
        Ok(row)
    }

    /// Inserts or updates an add-on record.
    pub fn upsert_addon(&self, addon: &AddonConfig) -> CoreResult<()> {
        let now = Utc::now().timestamp();
        let conn = self.conn.lock().expect("database mutex poisoned");
        conn.execute(
            r#"
            INSERT INTO addons (
                id, name, base_url, version, description, enabled, priority,
                allow_downloads, check_valid_lossless, bitchord_auth,
                quality_options_json, picked_quality, created_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13)
            ON CONFLICT(base_url) DO UPDATE SET
                id = excluded.id,
                name = excluded.name,
                version = excluded.version,
                description = excluded.description,
                enabled = excluded.enabled,
                priority = excluded.priority,
                allow_downloads = excluded.allow_downloads,
                check_valid_lossless = excluded.check_valid_lossless,
                bitchord_auth = excluded.bitchord_auth,
                quality_options_json = excluded.quality_options_json,
                picked_quality = excluded.picked_quality,
                updated_at = excluded.updated_at
            "#,
            params![
                addon.id,
                addon.name,
                addon.base_url,
                addon.version,
                addon.description,
                i64::from(addon.enabled),
                addon.priority,
                i64::from(addon.capabilities.allow_downloads),
                i64::from(addon.capabilities.check_valid_lossless),
                i64::from(addon.capabilities.bitchord_auth),
                addon.quality_options_json,
                addon.picked_quality,
                now,
            ],
        )?;
        Ok(())
    }

    /// Enables or disables a stored add-on by ID.
    pub fn set_addon_enabled(&self, addon_id: &str, enabled: bool) -> CoreResult<bool> {
        let now = Utc::now().timestamp();
        let conn = self.conn.lock().expect("database mutex poisoned");
        let changed = conn.execute(
            "UPDATE addons SET enabled = ?1, updated_at = ?2 WHERE id = ?3",
            params![i64::from(enabled), now, addon_id],
        )?;
        Ok(changed > 0)
    }

    /// Sets the priority value for a single add-on by ID.
    pub fn set_addon_priority(&self, addon_id: &str, priority: i32) -> CoreResult<bool> {
        let now = Utc::now().timestamp();
        let conn = self.conn.lock().expect("database mutex poisoned");
        let changed = conn.execute(
            "UPDATE addons SET priority = ?1, updated_at = ?2 WHERE id = ?3",
            params![priority, now, addon_id],
        )?;
        Ok(changed > 0)
    }

    /// Updates add-on priority ordering according to the provided ordered ID slice.
    pub fn reorder_addons(&self, ordered_ids: &[String]) -> CoreResult<()> {
        let now = Utc::now().timestamp();
        let mut conn = self.conn.lock().expect("database mutex poisoned");
        let tx = conn.transaction()?;
        for (idx, addon_id) in ordered_ids.iter().enumerate() {
            tx.execute(
                "UPDATE addons SET priority = ?1, updated_at = ?2 WHERE id = ?3",
                params![idx as i32, now, addon_id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Updates the user-selected quality tier for a single add-on.
    pub fn set_addon_picked_quality(
        &self,
        addon_id: &str,
        picked_quality: Option<&str>,
    ) -> CoreResult<bool> {
        let now = Utc::now().timestamp();
        let conn = self.conn.lock().expect("database mutex poisoned");
        let changed = conn.execute(
            "UPDATE addons SET picked_quality = ?1, updated_at = ?2 WHERE id = ?3",
            params![picked_quality, now, addon_id],
        )?;
        Ok(changed > 0)
    }

    /// Removes an add-on by ID.
    pub fn remove_addon(&self, addon_id: &str) -> CoreResult<bool> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let deleted = conn.execute("DELETE FROM addons WHERE id = ?1", params![addon_id])?;
        Ok(deleted > 0)
    }

    /// Reads a JSON value from `app_settings`.
    pub fn get_setting(&self, key: &str) -> CoreResult<Option<String>> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let val = conn
            .query_row(
                "SELECT value_json FROM app_settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?;
        Ok(val)
    }

    /// Inserts or updates a JSON value in `app_settings`.
    pub fn set_setting(&self, key: &str, value_json: &str) -> CoreResult<()> {
        let now = Utc::now().timestamp();
        let conn = self.conn.lock().expect("database mutex poisoned");
        conn.execute(
            r#"
            INSERT INTO app_settings (key, value_json, updated_at)
            VALUES (?1, ?2, ?3)
            ON CONFLICT(key) DO UPDATE SET
                value_json = excluded.value_json,
                updated_at = excluded.updated_at
            "#,
            params![key, value_json, now],
        )?;
        Ok(())
    }

    /// Reads persisted `AddonResolutionMode` from `app_settings` (defaults to `BeforePlay`).
    pub fn get_addon_resolution_mode(&self) -> CoreResult<AddonResolutionMode> {
        let Some(raw) = self.get_setting(SETTING_ADDON_RESOLUTION_MODE)? else {
            return Ok(AddonResolutionMode::default());
        };
        Ok(serde_json::from_str::<AddonResolutionMode>(&raw).unwrap_or_default())
    }

    /// Persists `AddonResolutionMode` to `app_settings`.
    pub fn set_addon_resolution_mode(&self, mode: AddonResolutionMode) -> CoreResult<()> {
        let json = serde_json::to_string(&mode).map_err(|e| {
            crate::error::CoreError::InvalidInput(format!(
                "Failed to serialize addon_resolution_mode: {e}"
            ))
        })?;
        self.set_setting(SETTING_ADDON_RESOLUTION_MODE, &json)
    }

    /// Reads persisted `autoplay_enabled` from `app_settings` (defaults to `true`).
    pub fn get_autoplay_enabled(&self) -> CoreResult<bool> {
        let Some(raw) = self.get_setting(SETTING_AUTOPLAY_ENABLED)? else {
            return Ok(true);
        };
        Ok(serde_json::from_str::<bool>(&raw).unwrap_or(true))
    }

    /// Persists `autoplay_enabled` to `app_settings` and returns the saved value.
    pub fn set_autoplay_enabled(&self, enabled: bool) -> CoreResult<bool> {
        let json = serde_json::to_string(&enabled).map_err(|e| {
            crate::error::CoreError::InvalidInput(format!(
                "Failed to serialize autoplay_enabled: {e}"
            ))
        })?;
        self.set_setting(SETTING_AUTOPLAY_ENABLED, &json)?;
        Ok(enabled)
    }

    /// Reads the persisted last playback session (including `is_video`) from `app_settings`.
    pub fn get_last_playback_session(&self) -> CoreResult<Option<PersistedPlaybackSession>> {
        let Some(raw) = self.get_setting(SETTING_LAST_PLAYBACK_SESSION)? else {
            return Ok(None);
        };
        let Some(mut session) = serde_json::from_str::<PersistedPlaybackSession>(&raw).ok() else {
            return Ok(None);
        };
        session.is_video = session.is_video || session.track.is_video;
        session.track.is_video = session.is_video;
        Ok(Some(session))
    }

    /// Persists the last playback session (including `is_video`) to `app_settings`.
    pub fn set_last_playback_session(&self, session: &PersistedPlaybackSession) -> CoreResult<()> {
        let mut normalized = session.clone();
        normalized.is_video = normalized.is_video || normalized.track.is_video;
        normalized.track.is_video = normalized.is_video;
        let json = serde_json::to_string(&normalized).map_err(|e| {
            crate::error::CoreError::InvalidInput(format!(
                "Failed to serialize last_playback_session: {e}"
            ))
        })?;
        self.set_setting(SETTING_LAST_PLAYBACK_SESSION, &json)
    }

    /// Clears the persisted last playback session from `app_settings`.
    pub fn clear_last_playback_session(&self) -> CoreResult<()> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        conn.execute(
            "DELETE FROM app_settings WHERE key = ?1",
            params![SETTING_LAST_PLAYBACK_SESSION],
        )?;
        Ok(())
    }

    /// Reads persisted `DiscordRpcSettings` from `app_settings` with safe defaults.
    pub fn get_discord_rpc_settings(&self) -> CoreResult<DiscordRpcSettings> {
        let defaults = DiscordRpcSettings::default();

        let enabled = self
            .get_setting(SETTING_DISCORD_RPC_ENABLED)?
            .and_then(|raw| serde_json::from_str::<bool>(&raw).ok())
            .unwrap_or(defaults.enabled);
        let show_lossless_badge = self
            .get_setting(SETTING_DISCORD_SHOW_LOSSLESS_BADGE)?
            .and_then(|raw| serde_json::from_str::<bool>(&raw).ok())
            .unwrap_or(defaults.show_lossless_badge);
        let clear_on_pause = self
            .get_setting(SETTING_DISCORD_CLEAR_ON_PAUSE)?
            .and_then(|raw| serde_json::from_str::<bool>(&raw).ok())
            .unwrap_or(defaults.clear_on_pause);
        let client_id = self
            .get_setting(SETTING_DISCORD_CLIENT_ID)?
            .and_then(|raw| serde_json::from_str::<Option<String>>(&raw).ok())
            .flatten();

        Ok(DiscordRpcSettings {
            enabled,
            show_lossless_badge,
            clear_on_pause,
            client_id,
        }
        .normalized())
    }

    /// Persists `DiscordRpcSettings` to `app_settings` and returns the normalized settings.
    pub fn set_discord_rpc_settings(
        &self,
        settings: &DiscordRpcSettings,
    ) -> CoreResult<DiscordRpcSettings> {
        let normalized = settings.normalized();
        self.set_setting(
            SETTING_DISCORD_RPC_ENABLED,
            &serde_json::to_string(&normalized.enabled).unwrap_or_else(|_| "true".to_string()),
        )?;
        self.set_setting(
            SETTING_DISCORD_SHOW_LOSSLESS_BADGE,
            &serde_json::to_string(&normalized.show_lossless_badge)
                .unwrap_or_else(|_| "true".to_string()),
        )?;
        self.set_setting(
            SETTING_DISCORD_CLEAR_ON_PAUSE,
            &serde_json::to_string(&normalized.clear_on_pause)
                .unwrap_or_else(|_| "false".to_string()),
        )?;
        let client_id_json = serde_json::to_string(&normalized.client_id).map_err(|e| {
            crate::error::CoreError::InvalidInput(format!(
                "Failed to serialize discord_client_id: {e}"
            ))
        })?;
        self.set_setting(SETTING_DISCORD_CLIENT_ID, &client_id_json)?;
        Ok(normalized)
    }

    /// Reads persisted `DspSettings` (including selected output device) from `app_settings`.
    pub fn get_dsp_settings(&self) -> CoreResult<DspSettings> {
        let mut settings = self
            .get_setting(SETTING_AUDIO_DSP_SETTINGS)?
            .and_then(|raw| serde_json::from_str::<DspSettings>(&raw).ok())
            .unwrap_or_default();

        if let Some(raw_dev) = self.get_setting(SETTING_AUDIO_OUTPUT_DEVICE)? {
            if let Ok(dev) = serde_json::from_str::<Option<String>>(&raw_dev) {
                settings.output_device_name = dev;
            }
        }

        Ok(settings.normalized())
    }

    /// Persists `DspSettings` and selected `output_device_name` into `app_settings`.
    pub fn set_dsp_settings(&self, settings: &DspSettings) -> CoreResult<DspSettings> {
        let normalized = settings.normalized();
        let dsp_json = serde_json::to_string(&normalized).map_err(|e| {
            crate::error::CoreError::InvalidInput(format!(
                "Failed to serialize audio_dsp_settings: {e}"
            ))
        })?;
        self.set_setting(SETTING_AUDIO_DSP_SETTINGS, &dsp_json)?;
        let dev_json = serde_json::to_string(&normalized.output_device_name).map_err(|e| {
            crate::error::CoreError::InvalidInput(format!(
                "Failed to serialize audio_output_device: {e}"
            ))
        })?;
        self.set_setting(SETTING_AUDIO_OUTPUT_DEVICE, &dev_json)?;
        Ok(normalized)
    }

    /// Reads the persisted WASAPI output device name (`None` = Windows System Default).
    pub fn get_audio_output_device(&self) -> CoreResult<Option<String>> {
        Ok(self.get_dsp_settings()?.output_device_name)
    }

    /// Persists the selected WASAPI output device name into `app_settings`.
    pub fn set_audio_output_device(&self, device_name: Option<&str>) -> CoreResult<Option<String>> {
        let mut settings = self.get_dsp_settings()?;
        settings.output_device_name = device_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let saved = self.set_dsp_settings(&settings)?;
        Ok(saved.output_device_name)
    }

    /// Reads persisted `UiContentPreferences` from `app_settings` with safe defaults.
    pub fn get_ui_content_preferences(&self) -> CoreResult<UiContentPreferences> {
        let prefs = self
            .get_setting(SETTING_UI_CONTENT_PREFERENCES)?
            .and_then(|raw| serde_json::from_str::<UiContentPreferences>(&raw).ok())
            .unwrap_or_default();
        Ok(prefs.normalized())
    }

    /// Persists `UiContentPreferences` to `app_settings` and returns the normalized preferences.
    pub fn set_ui_content_preferences(
        &self,
        prefs: &UiContentPreferences,
    ) -> CoreResult<UiContentPreferences> {
        let normalized = prefs.normalized();
        let json = serde_json::to_string(&normalized).map_err(|e| {
            crate::error::CoreError::InvalidInput(format!(
                "Failed to serialize ui_content_preferences: {e}"
            ))
        })?;
        self.set_setting(SETTING_UI_CONTENT_PREFERENCES, &json)?;
        Ok(normalized)
    }

    /// Validates `zoom_percent` against `VALID_UI_ZOOM_LEVELS` and persists it in `app_settings`.
    pub fn set_ui_zoom_percent(&self, zoom_percent: u32) -> CoreResult<u32> {
        if !is_valid_ui_zoom_percent(zoom_percent) {
            return Err(CoreError::InvalidInput(format!(
                "Invalid zoom level {zoom_percent}; expected one of {:?}",
                VALID_UI_ZOOM_LEVELS
            )));
        }
        let mut prefs = self.get_ui_content_preferences()?;
        prefs.ui_zoom_percent = zoom_percent;
        let saved = self.set_ui_content_preferences(&prefs)?;
        Ok(saved.ui_zoom_percent)
    }

    /// Reads the ordered priority and enablement list of all 11 lyrics providers from `app_settings`.
    pub fn get_lyrics_sources_config(&self) -> CoreResult<LyricsSourcesConfig> {
        let cfg = self
            .get_setting(SETTING_LYRICS_SOURCES_CONFIG)?
            .and_then(|raw| serde_json::from_str::<LyricsSourcesConfig>(&raw).ok())
            .unwrap_or_default();
        Ok(cfg.normalized())
    }

    /// Persists `LyricsSourcesConfig` into `app_settings` and invalidates cached lyrics so
    /// priority/toggle updates take effect immediately on the next lookup.
    pub fn set_lyrics_sources_config(
        &self,
        config: &LyricsSourcesConfig,
    ) -> CoreResult<LyricsSourcesConfig> {
        let normalized = config.normalized();
        let json = serde_json::to_string(&normalized).map_err(|e| {
            crate::error::CoreError::InvalidInput(format!(
                "Failed to serialize lyrics_sources_config: {e}"
            ))
        })?;
        self.set_setting(SETTING_LYRICS_SOURCES_CONFIG, &json)?;
        let _ = self.clear_lyrics_cache();
        Ok(normalized)
    }

    /// Clears all entries from `lyrics_cache`.
    pub fn clear_lyrics_cache(&self) -> CoreResult<usize> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let deleted = conn.execute("DELETE FROM lyrics_cache", [])?;
        Ok(deleted)
    }

    /// Reads a non-expired `LyricDocument` from `lyrics_cache`.
    pub fn get_cached_lyrics(&self, cache_key: &str) -> CoreResult<Option<LyricDocument>> {
        let now = Utc::now().timestamp();
        let conn = self.conn.lock().expect("database mutex poisoned");
        let row: Option<String> = conn
            .query_row(
                "SELECT content FROM lyrics_cache WHERE cache_key = ?1 AND expires_at > ?2",
                params![cache_key, now],
                |row| row.get(0),
            )
            .optional()?;
        match row {
            Some(json_str) => Ok(serde_json::from_str::<LyricDocument>(&json_str).ok()),
            None => Ok(None),
        }
    }

    /// Stores a `LyricDocument` in `lyrics_cache` with the given TTL in seconds (e.g. 12 hours).
    pub fn put_cached_lyrics(
        &self,
        cache_key: &str,
        doc: &LyricDocument,
        ttl_secs: i64,
    ) -> CoreResult<()> {
        let now = Utc::now().timestamp();
        let expires_at = now + ttl_secs.max(60);
        let sync_type = match doc.sync_type {
            LyricSyncType::WordSynced => "word_synced",
            LyricSyncType::LineSynced => "line_synced",
            LyricSyncType::Plain => "plain",
        };
        let content = serde_json::to_string(doc).map_err(|e| {
            crate::error::CoreError::Lyrics(format!("Failed to serialize lyric cache entry: {e}"))
        })?;
        let conn = self.conn.lock().expect("database mutex poisoned");
        conn.execute(
            r#"
            INSERT INTO lyrics_cache (cache_key, provider, sync_type, content, fetched_at, expires_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            ON CONFLICT(cache_key) DO UPDATE SET
                provider = excluded.provider,
                sync_type = excluded.sync_type,
                content = excluded.content,
                fetched_at = excluded.fetched_at,
                expires_at = excluded.expires_at
            "#,
            params![cache_key, doc.provider, sync_type, content, now, expires_at],
        )?;
        Ok(())
    }

    /// Reads a non-expired category cover URL from `mood_cover_cache` keyed by category `params`.
    pub fn get_cached_mood_cover(&self, params_key: &str) -> CoreResult<Option<String>> {
        let trimmed = params_key.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        let now = Utc::now().timestamp();
        let conn = self.conn.lock().expect("database mutex poisoned");
        let url: Option<String> = conn
            .query_row(
                "SELECT thumbnail_url FROM mood_cover_cache WHERE params = ?1 AND expires_at > ?2",
                params![trimmed, now],
                |row| row.get(0),
            )
            .optional()?;
        Ok(url)
    }

    /// Reads all non-expired `(params -> thumbnail_url)` mappings from `mood_cover_cache`.
    pub fn get_cached_mood_covers(&self) -> CoreResult<HashMap<String, String>> {
        let now = Utc::now().timestamp();
        let conn = self.conn.lock().expect("database mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT params, thumbnail_url FROM mood_cover_cache WHERE expires_at > ?1",
        )?;
        let rows = stmt.query_map(params![now], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut map = HashMap::new();
        for row in rows {
            let (k, v) = row?;
            map.insert(k, v);
        }
        Ok(map)
    }

    /// Stores a `(params -> thumbnail_url)` mapping in `mood_cover_cache` with the given TTL in seconds.
    pub fn put_cached_mood_cover(
        &self,
        params_key: &str,
        thumbnail_url: &str,
        ttl_secs: i64,
    ) -> CoreResult<()> {
        let key = params_key.trim();
        let url = thumbnail_url.trim();
        if key.is_empty() || url.is_empty() {
            return Ok(());
        }
        let now = Utc::now().timestamp();
        let expires_at = now + ttl_secs.max(60);
        let conn = self.conn.lock().expect("database mutex poisoned");
        conn.execute(
            r#"
            INSERT INTO mood_cover_cache (params, thumbnail_url, fetched_at, expires_at)
            VALUES (?1, ?2, ?3, ?4)
            ON CONFLICT(params) DO UPDATE SET
                thumbnail_url = excluded.thumbnail_url,
                fetched_at = excluded.fetched_at,
                expires_at = excluded.expires_at
            "#,
            params![key, url, now, expires_at],
        )?;
        Ok(())
    }

    /// Reads a non-expired Apple Music cache payload (JSON) by key.
    pub fn get_apple_music_cache(&self, key: &str) -> CoreResult<Option<String>> {
        let now = Utc::now().timestamp();
        let conn = self.conn.lock().expect("database mutex poisoned");
        let payload: Option<String> = conn
            .query_row(
                "SELECT payload_json FROM apple_music_cache WHERE cache_key = ?1 AND expires_at > ?2",
                params![key, now],
                |row| row.get(0),
            )
            .optional()?;
        Ok(payload)
    }

    /// Stores an Apple Music cache payload (JSON) with the given TTL in seconds.
    pub fn put_apple_music_cache(&self, key: &str, payload_json: &str, ttl_secs: i64) -> CoreResult<()> {
        let now = Utc::now().timestamp();
        let expires_at = now + ttl_secs.max(60);
        let conn = self.conn.lock().expect("database mutex poisoned");
        conn.execute(
            r#"
            INSERT INTO apple_music_cache (cache_key, payload_json, fetched_at, expires_at)
            VALUES (?1, ?2, ?3, ?4)
            ON CONFLICT(cache_key) DO UPDATE SET
                payload_json = excluded.payload_json,
                fetched_at = excluded.fetched_at,
                expires_at = excluded.expires_at
            "#,
            params![key, payload_json, now, expires_at],
        )?;
        Ok(())
    }

    /// Reads the optional custom Listen Together relay URL override.
    pub fn get_listen_together_relay_url(&self) -> CoreResult<Option<String>> {
        Ok(self
            .get_setting(SETTING_LISTEN_TOGETHER_RELAY_URL)?
            .and_then(|raw| serde_json::from_str::<Option<String>>(&raw).ok().flatten())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()))
    }

    /// Persists (or clears, when `None`/blank) the custom Listen Together relay URL.
    pub fn set_listen_together_relay_url(&self, url: Option<&str>) -> CoreResult<()> {
        let value = url.map(str::trim).filter(|s| !s.is_empty());
        let json = serde_json::to_string(&value)
            .map_err(|e| crate::error::CoreError::InvalidInput(format!("Failed to serialize relay url: {e}")))?;
        self.set_setting(SETTING_LISTEN_TOGETHER_RELAY_URL, &json)
    }

    fn map_auth_session_row(row: &Row<'_>) -> rusqlite::Result<StoredAuthSession> {
        let raw_cookie_header: String = row.get(2)?;
        let raw_sapisid: String = row.get(3)?;
        let cookie_header = dpapi::decrypt_string(&raw_cookie_header).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(2, rusqlite::types::Type::Text, Box::new(e))
        })?;
        let sapisid = dpapi::decrypt_string(&raw_sapisid).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(3, rusqlite::types::Type::Text, Box::new(e))
        })?;
        Ok(StoredAuthSession {
            account_id: row.get(0)?,
            provider: row.get(1)?,
            cookie_header,
            sapisid,
            auth_user: row.get(4)?,
            display_name: row.get(5)?,
            email: row.get(6)?,
            avatar_url: row.get(7)?,
            is_active: row.get::<_, i64>(8)? != 0,
            updated_at: row.get(9)?,
        })
    }

    /// Lists all persisted authentication sessions for `provider`, active account first.
    pub fn list_auth_sessions(&self, provider: &str) -> CoreResult<Vec<StoredAuthSession>> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let mut stmt = conn.prepare(
            r#"
            SELECT account_id, provider, cookie_header, sapisid, auth_user,
                   display_name, email, avatar_url, is_active, updated_at
            FROM auth_sessions
            WHERE provider = ?1
            ORDER BY is_active DESC, updated_at DESC
            "#,
        )?;
        let rows = stmt.query_map(params![provider], Self::map_auth_session_row)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Reads the currently active authentication session for `provider` (or most recent fallback).
    pub fn get_active_auth_session(&self, provider: &str) -> CoreResult<Option<StoredAuthSession>> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let row = conn
            .query_row(
                r#"
                SELECT account_id, provider, cookie_header, sapisid, auth_user,
                       display_name, email, avatar_url, is_active, updated_at
                FROM auth_sessions
                WHERE provider = ?1
                ORDER BY is_active DESC, updated_at DESC
                LIMIT 1
                "#,
                params![provider],
                Self::map_auth_session_row,
            )
            .optional()?;
        Ok(row)
    }

    /// Backward-compatible alias returning the active session for `provider`.
    pub fn get_auth_session(&self, provider: &str) -> CoreResult<Option<StoredAuthSession>> {
        self.get_active_auth_session(provider)
    }

    /// Fetches a single stored session by its `account_id`.
    pub fn get_auth_session_by_id(&self, account_id: &str) -> CoreResult<Option<StoredAuthSession>> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let row = conn
            .query_row(
                r#"
                SELECT account_id, provider, cookie_header, sapisid, auth_user,
                       display_name, email, avatar_url, is_active, updated_at
                FROM auth_sessions
                WHERE account_id = ?1
                "#,
                params![account_id],
                Self::map_auth_session_row,
            )
            .optional()?;
        Ok(row)
    }

    /// Inserts or updates an authentication session in `auth_sessions`.
    /// When `session.is_active` is `true`, all other accounts for the same provider are deactivated.
    pub fn upsert_auth_session(&self, session: &StoredAuthSession) -> CoreResult<()> {
        let now = if session.updated_at > 0 {
            session.updated_at
        } else {
            Utc::now().timestamp()
        };
        let encrypted_cookie_header = dpapi::encrypt_string(&session.cookie_header)?;
        let encrypted_sapisid = dpapi::encrypt_string(&session.sapisid)?;
        let mut conn = self.conn.lock().expect("database mutex poisoned");
        let tx = conn.transaction()?;
        if session.is_active {
            tx.execute(
                "UPDATE auth_sessions SET is_active = 0 WHERE provider = ?1 AND account_id != ?2",
                params![session.provider, session.account_id],
            )?;
        }
        tx.execute(
            r#"
            INSERT INTO auth_sessions (
                account_id, provider, cookie_header, sapisid, auth_user,
                display_name, email, avatar_url, is_active, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
            ON CONFLICT(account_id) DO UPDATE SET
                provider = excluded.provider,
                cookie_header = excluded.cookie_header,
                sapisid = excluded.sapisid,
                auth_user = excluded.auth_user,
                display_name = excluded.display_name,
                email = COALESCE(excluded.email, auth_sessions.email),
                avatar_url = excluded.avatar_url,
                is_active = excluded.is_active,
                updated_at = excluded.updated_at
            "#,
            params![
                session.account_id,
                session.provider,
                encrypted_cookie_header,
                encrypted_sapisid,
                session.auth_user,
                session.display_name,
                session.email,
                session.avatar_url,
                i64::from(session.is_active),
                now,
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Marks `account_id` as the sole active account for `provider` and returns it.
    pub fn set_active_auth_session(
        &self,
        provider: &str,
        account_id: &str,
    ) -> CoreResult<Option<StoredAuthSession>> {
        let now = Utc::now().timestamp();
        let mut conn = self.conn.lock().expect("database mutex poisoned");
        let tx = conn.transaction()?;
        let exists: i64 = tx.query_row(
            "SELECT COUNT(*) FROM auth_sessions WHERE provider = ?1 AND account_id = ?2",
            params![provider, account_id],
            |row| row.get(0),
        )?;
        if exists == 0 {
            return Ok(None);
        }
        tx.execute(
            "UPDATE auth_sessions SET is_active = 0 WHERE provider = ?1",
            params![provider],
        )?;
        tx.execute(
            "UPDATE auth_sessions SET is_active = 1, updated_at = ?1 WHERE provider = ?2 AND account_id = ?3",
            params![now, provider, account_id],
        )?;
        let active = tx
            .query_row(
                r#"
                SELECT account_id, provider, cookie_header, sapisid, auth_user,
                       display_name, email, avatar_url, is_active, updated_at
                FROM auth_sessions
                WHERE account_id = ?1
                "#,
                params![account_id],
                Self::map_auth_session_row,
            )
            .optional()?;
        tx.commit()?;
        Ok(active)
    }

    /// Updates cached profile metadata (`display_name`, `email`, `avatar_url`) for an existing account.
    pub fn update_auth_profile(
        &self,
        account_id: &str,
        display_name: Option<&str>,
        email: Option<&str>,
        avatar_url: Option<&str>,
    ) -> CoreResult<bool> {
        let now = Utc::now().timestamp();
        let conn = self.conn.lock().expect("database mutex poisoned");
        let changed = conn.execute(
            r#"
            UPDATE auth_sessions
            SET display_name = COALESCE(?1, display_name),
                email = COALESCE(?2, email),
                avatar_url = COALESCE(?3, avatar_url),
                updated_at = ?4
            WHERE account_id = ?5
            "#,
            params![display_name, email, avatar_url, now, account_id],
        )?;
        Ok(changed > 0)
    }

    /// Deletes a single stored authentication session by `account_id`.
    pub fn delete_auth_session_by_id(&self, account_id: &str) -> CoreResult<bool> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let deleted = conn.execute(
            "DELETE FROM auth_sessions WHERE account_id = ?1",
            params![account_id],
        )?;
        Ok(deleted > 0)
    }

    /// Deletes all stored authentication sessions for `provider`.
    pub fn delete_auth_session(&self, provider: &str) -> CoreResult<bool> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let deleted = conn.execute(
            "DELETE FROM auth_sessions WHERE provider = ?1",
            params![provider],
        )?;
        Ok(deleted > 0)
    }

    /// Inserts a playback history entry and returns the assigned SQLite row ID.
    pub fn record_playback_history(&self, entry: &PlaybackHistoryEntry) -> CoreResult<i64> {
        let played_at = if entry.played_at > 0 {
            entry.played_at
        } else {
            Utc::now().timestamp()
        };
        let conn = self.conn.lock().expect("database mutex poisoned");
        conn.execute(
            r#"
            INSERT INTO playback_history (
                video_id, title, artist, album, duration_ms,
                thumbnail_url, source_name, played_at, duration_listened_ms
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
            "#,
            params![
                entry.video_id,
                entry.title,
                entry.artist,
                entry.album,
                entry.duration_ms.map(|v| v as i64),
                entry.thumbnail_url,
                entry.source_name,
                played_at,
                entry.duration_listened_ms as i64,
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Updates `duration_listened_ms` for an existing `playback_history` row.
    pub fn update_playback_history_duration(
        &self,
        id: i64,
        duration_listened_ms: u64,
    ) -> CoreResult<bool> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let changed = conn.execute(
            "UPDATE playback_history SET duration_listened_ms = ?1 WHERE id = ?2",
            params![duration_listened_ms as i64, id],
        )?;
        Ok(changed > 0)
    }

    /// Computes local Replay statistics for `year` (defaults to current local system year via
    /// `chrono::Local::now()`), marking `is_december_season` when the system month is December.
    pub fn get_replay_stats(&self, year: Option<i32>) -> CoreResult<ReplayStats> {
        let now_local = Local::now();
        let target_year = year.unwrap_or_else(|| now_local.year());
        let is_december_season = now_local.month() == 12;

        let start_ts = Local
            .with_ymd_and_hms(target_year, 1, 1, 0, 0, 0)
            .earliest()
            .map(|dt| dt.timestamp())
            .unwrap_or_else(|| {
                Utc.with_ymd_and_hms(target_year, 1, 1, 0, 0, 0)
                    .single()
                    .map(|dt| dt.timestamp())
                    .unwrap_or(0)
            });
        let end_ts = Local
            .with_ymd_and_hms(target_year + 1, 1, 1, 0, 0, 0)
            .earliest()
            .map(|dt| dt.timestamp())
            .unwrap_or_else(|| {
                Utc.with_ymd_and_hms(target_year + 1, 1, 1, 0, 0, 0)
                    .single()
                    .map(|dt| dt.timestamp())
                    .unwrap_or(i64::MAX)
            });

        let conn = self.conn.lock().expect("database mutex poisoned");

        let (total_plays, total_duration_ms): (u64, u64) = conn.query_row(
            r#"
            SELECT
                COUNT(*),
                COALESCE(SUM(
                    CASE
                        WHEN duration_listened_ms > 0 THEN duration_listened_ms
                        ELSE COALESCE(duration_ms, 0)
                    END
                ), 0)
            FROM playback_history
            WHERE played_at >= ?1 AND played_at < ?2
            "#,
            params![start_ts, end_ts],
            |row| {
                let plays: i64 = row.get(0)?;
                let ms: i64 = row.get(1)?;
                Ok((plays.max(0) as u64, ms.max(0) as u64))
            },
        )?;

        let mut artist_stmt = conn.prepare(
            r#"
            SELECT
                trim(artist) AS artist_name,
                COUNT(*) AS play_count,
                COALESCE(SUM(
                    CASE
                        WHEN duration_listened_ms > 0 THEN duration_listened_ms
                        ELSE COALESCE(duration_ms, 0)
                    END
                ), 0) AS total_ms,
                (
                    SELECT ph2.thumbnail_url
                    FROM playback_history ph2
                    WHERE trim(ph2.artist) = trim(playback_history.artist)
                      AND ph2.played_at >= ?1 AND ph2.played_at < ?2
                      AND ph2.thumbnail_url IS NOT NULL AND trim(ph2.thumbnail_url) != ''
                    ORDER BY ph2.played_at DESC
                    LIMIT 1
                ) AS thumb
            FROM playback_history
            WHERE played_at >= ?1 AND played_at < ?2
              AND trim(artist) != ''
            GROUP BY trim(artist)
            ORDER BY total_ms DESC, play_count DESC, artist_name ASC
            LIMIT 10
            "#,
        )?;
        let top_artists = artist_stmt
            .query_map(params![start_ts, end_ts], |row| {
                let total_ms = row.get::<_, i64>(2)?.max(0) as u64;
                Ok(ReplayArtistStat {
                    artist: row.get(0)?,
                    play_count: row.get::<_, i64>(1)?.max(0) as u64,
                    minutes_listened: total_ms / 60_000,
                    total_duration_ms: total_ms,
                    thumbnail_url: row.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let mut song_stmt = conn.prepare(
            r#"
            SELECT
                video_id,
                title,
                artist,
                album,
                (
                    SELECT ph2.thumbnail_url
                    FROM playback_history ph2
                    WHERE ph2.video_id = playback_history.video_id
                      AND ph2.played_at >= ?1 AND ph2.played_at < ?2
                      AND ph2.thumbnail_url IS NOT NULL AND trim(ph2.thumbnail_url) != ''
                    ORDER BY ph2.played_at DESC
                    LIMIT 1
                ) AS thumb,
                COUNT(*) AS play_count,
                COALESCE(SUM(
                    CASE
                        WHEN duration_listened_ms > 0 THEN duration_listened_ms
                        ELSE COALESCE(duration_ms, 0)
                    END
                ), 0) AS total_ms
            FROM playback_history
            WHERE played_at >= ?1 AND played_at < ?2
            GROUP BY video_id
            ORDER BY play_count DESC, total_ms DESC, title ASC
            LIMIT 10
            "#,
        )?;
        let top_songs = song_stmt
            .query_map(params![start_ts, end_ts], |row| {
                let total_ms = row.get::<_, i64>(6)?.max(0) as u64;
                Ok(ReplaySongStat {
                    video_id: row.get(0)?,
                    title: row.get(1)?,
                    artist: row.get(2)?,
                    album: row.get(3)?,
                    thumbnail_url: row.get(4)?,
                    play_count: row.get::<_, i64>(5)?.max(0) as u64,
                    minutes_listened: total_ms / 60_000,
                    total_duration_ms: total_ms,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let mut album_stmt = conn.prepare(
            r#"
            SELECT
                trim(album) AS album_name,
                artist,
                (
                    SELECT ph2.thumbnail_url
                    FROM playback_history ph2
                    WHERE trim(ph2.album) = trim(playback_history.album)
                      AND ph2.played_at >= ?1 AND ph2.played_at < ?2
                      AND ph2.thumbnail_url IS NOT NULL AND trim(ph2.thumbnail_url) != ''
                    ORDER BY ph2.played_at DESC
                    LIMIT 1
                ) AS thumb,
                COUNT(*) AS play_count,
                COALESCE(SUM(
                    CASE
                        WHEN duration_listened_ms > 0 THEN duration_listened_ms
                        ELSE COALESCE(duration_ms, 0)
                    END
                ), 0) AS total_ms
            FROM playback_history
            WHERE played_at >= ?1 AND played_at < ?2
              AND album IS NOT NULL AND trim(album) != ''
            GROUP BY trim(album)
            ORDER BY total_ms DESC, play_count DESC, album_name ASC
            LIMIT 10
            "#,
        )?;
        let top_albums = album_stmt
            .query_map(params![start_ts, end_ts], |row| {
                let total_ms = row.get::<_, i64>(4)?.max(0) as u64;
                Ok(ReplayAlbumStat {
                    album: row.get(0)?,
                    artist: row.get(1)?,
                    thumbnail_url: row.get(2)?,
                    play_count: row.get::<_, i64>(3)?.max(0) as u64,
                    minutes_listened: total_ms / 60_000,
                    total_duration_ms: total_ms,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(ReplayStats {
            year: target_year,
            is_december_season,
            has_history: total_plays > 0,
            total_plays,
            total_minutes_listened: total_duration_ms / 60_000,
            total_duration_ms,
            top_artists,
            top_songs,
            top_albums,
        })
    }

    /// Exports `playback_history`, `playlists`, `playlist_tracks`, `addons` (optional), and
    /// `app_settings` inside a consistent read transaction into a single structured JSON string.
    pub fn export_backup_json(&self) -> CoreResult<String> {
        self.export_backup_json_with_options(true)
    }

    /// Exports local backup JSON with control over whether installed `addons` (whose `base_url`
    /// may embed private access tokens in the path) are included.
    pub fn export_backup_json_with_options(&self, include_addons: bool) -> CoreResult<String> {
        let mut conn = self.conn.lock().expect("database mutex poisoned");
        let tx = conn.transaction()?;

        let playback_history = {
            let mut stmt = tx.prepare(
                r#"
                SELECT id, video_id, title, artist, album, duration_ms,
                       thumbnail_url, source_name, played_at, duration_listened_ms
                FROM playback_history
                ORDER BY played_at ASC, id ASC
                "#,
            )?;
            let rows = stmt.query_map([], |row| {
                Ok(PlaybackHistoryEntry {
                    id: Some(row.get(0)?),
                    video_id: row.get(1)?,
                    title: row.get(2)?,
                    artist: row.get(3)?,
                    album: row.get(4)?,
                    duration_ms: row.get::<_, Option<i64>>(5)?.map(|v| v.max(0) as u64),
                    thumbnail_url: row.get(6)?,
                    source_name: row.get(7)?,
                    played_at: row.get(8)?,
                    duration_listened_ms: row.get::<_, i64>(9)?.max(0) as u64,
                })
            })?;
            rows.collect::<Result<Vec<_>, _>>()?
        };

        let playlists = {
            let mut stmt = tx.prepare(
                r#"
                SELECT id, title, description, remote_browse_id, thumbnail_url, created_at, updated_at
                FROM playlists
                ORDER BY created_at ASC, id ASC
                "#,
            )?;
            let rows = stmt.query_map([], |row| {
                Ok(BackupPlaylistRecord {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    description: row.get(2)?,
                    remote_browse_id: row.get(3)?,
                    thumbnail_url: row.get(4)?,
                    created_at: row.get(5)?,
                    updated_at: row.get(6)?,
                })
            })?;
            rows.collect::<Result<Vec<_>, _>>()?
        };

        let playlist_tracks = {
            let mut stmt = tx.prepare(
                r#"
                SELECT playlist_id, position, video_id, title, artist, album,
                       duration_ms, thumbnail_url, added_at
                FROM playlist_tracks
                ORDER BY playlist_id ASC, position ASC
                "#,
            )?;
            let rows = stmt.query_map([], |row| {
                Ok(BackupPlaylistTrackRecord {
                    playlist_id: row.get(0)?,
                    position: row.get(1)?,
                    video_id: row.get(2)?,
                    title: row.get(3)?,
                    artist: row.get(4)?,
                    album: row.get(5)?,
                    duration_ms: row.get(6)?,
                    thumbnail_url: row.get(7)?,
                    added_at: row.get(8)?,
                })
            })?;
            rows.collect::<Result<Vec<_>, _>>()?
        };

        let addons = if include_addons {
            let mut stmt = tx.prepare(
                r#"
                SELECT id, name, base_url, version, description, enabled, priority,
                       allow_downloads, check_valid_lossless, bitchord_auth,
                       quality_options_json, picked_quality, created_at, updated_at
                FROM addons
                ORDER BY priority ASC, created_at ASC
                "#,
            )?;
            let rows = stmt.query_map([], |row| {
                Ok(BackupAddonRecord {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    base_url: row.get(2)?,
                    version: row.get(3)?,
                    description: row.get(4)?,
                    enabled: row.get::<_, i64>(5)? != 0,
                    priority: row.get(6)?,
                    allow_downloads: row.get::<_, i64>(7)? != 0,
                    check_valid_lossless: row.get::<_, i64>(8)? != 0,
                    bitchord_auth: row.get::<_, i64>(9)? != 0,
                    quality_options_json: row.get(10)?,
                    picked_quality: row.get(11)?,
                    created_at: row.get(12)?,
                    updated_at: row.get(13)?,
                })
            })?;
            rows.collect::<Result<Vec<_>, _>>()?
        } else {
            Vec::new()
        };

        let app_settings = {
            let mut stmt = tx.prepare(
                r#"
                SELECT key, value_json, updated_at
                FROM app_settings
                ORDER BY key ASC
                "#,
            )?;
            let rows = stmt.query_map([], |row| {
                Ok(BackupAppSettingRecord {
                    key: row.get(0)?,
                    value_json: row.get(1)?,
                    updated_at: row.get(2)?,
                })
            })?;
            rows.collect::<Result<Vec<_>, _>>()?
        };

        tx.commit()?;

        let payload = BackupPayload {
            version: BACKUP_FORMAT_VERSION,
            exported_at: Utc::now().timestamp(),
            app: "BitChord Desktop".to_string(),
            playback_history,
            playlists,
            playlist_tracks,
            addons,
            app_settings,
        };

        serde_json::to_string_pretty(&payload).map_err(|e| {
            CoreError::InvalidInput(format!("Failed to serialize backup JSON: {e}"))
        })
    }

    /// Atomically restores `playback_history`, `playlists`, `playlist_tracks`, `addons`, and
    /// `app_settings` from a structured JSON backup using a single SQLite transaction.
    /// Existing authentication sessions (`auth_sessions`) are preserved untouched.
    pub fn import_backup_json(&self, json_str: &str) -> CoreResult<BackupImportSummary> {
        if json_str.len() > MAX_BACKUP_JSON_BYTES {
            return Err(CoreError::InvalidInput(format!(
                "Backup JSON exceeds maximum allowed size of {} bytes (got {} bytes)",
                MAX_BACKUP_JSON_BYTES,
                json_str.len()
            )));
        }

        let payload: BackupPayload = serde_json::from_str(json_str).map_err(|e| {
            CoreError::InvalidInput(format!("Invalid backup JSON format: {e}"))
        })?;

        if payload.version == 0 || payload.version > BACKUP_FORMAT_VERSION {
            return Err(CoreError::InvalidInput(format!(
                "Unsupported backup format version: {} (expected 1..={})",
                payload.version, BACKUP_FORMAT_VERSION
            )));
        }

        if payload.playback_history.len() > MAX_BACKUP_PLAYBACK_HISTORY {
            return Err(CoreError::InvalidInput(format!(
                "Backup playback_history exceeds maximum limit of {} entries (got {})",
                MAX_BACKUP_PLAYBACK_HISTORY,
                payload.playback_history.len()
            )));
        }
        if payload.playlists.len() > MAX_BACKUP_PLAYLISTS {
            return Err(CoreError::InvalidInput(format!(
                "Backup playlists exceeds maximum limit of {} entries (got {})",
                MAX_BACKUP_PLAYLISTS,
                payload.playlists.len()
            )));
        }
        if payload.playlist_tracks.len() > MAX_BACKUP_PLAYLIST_TRACKS {
            return Err(CoreError::InvalidInput(format!(
                "Backup playlist_tracks exceeds maximum limit of {} entries (got {})",
                MAX_BACKUP_PLAYLIST_TRACKS,
                payload.playlist_tracks.len()
            )));
        }
        if payload.addons.len() > MAX_BACKUP_ADDONS {
            return Err(CoreError::InvalidInput(format!(
                "Backup addons exceeds maximum limit of {} entries (got {})",
                MAX_BACKUP_ADDONS,
                payload.addons.len()
            )));
        }
        if payload.app_settings.len() > MAX_BACKUP_APP_SETTINGS {
            return Err(CoreError::InvalidInput(format!(
                "Backup app_settings exceeds maximum limit of {} entries (got {})",
                MAX_BACKUP_APP_SETTINGS,
                payload.app_settings.len()
            )));
        }

        // Validate every add-on base_url against the anti-SSRF public HTTP(S) validator before
        // touching the database so malicious backups cannot inject local/private targets.
        for addon in &payload.addons {
            let parsed_url = url::Url::parse(addon.base_url.trim()).map_err(|e| {
                CoreError::InvalidInput(format!(
                    "Invalid add-on base_url '{}' in backup: {e}",
                    addon.base_url
                ))
            })?;
            crate::addons::validate_public_http_url(&parsed_url)?;
        }

        // Filter app_settings through the official key allowlist and validate relay URLs.
        let mut allowed_settings: Vec<&BackupAppSettingRecord> =
            Vec::with_capacity(payload.app_settings.len());
        for setting in &payload.app_settings {
            if !ALLOWED_BACKUP_SETTING_KEYS.contains(&setting.key.as_str()) {
                continue;
            }
            if setting.key == SETTING_LISTEN_TOGETHER_RELAY_URL {
                let parsed_val: Option<String> = serde_json::from_str(&setting.value_json)
                    .map_err(|e| {
                        CoreError::InvalidInput(format!(
                            "Invalid listen_together_relay_url JSON in backup: {e}"
                        ))
                    })?;
                if let Some(ref raw_url) = parsed_val {
                    if !raw_url.trim().is_empty() {
                        crate::listen_together::validate_relay_url(raw_url)?;
                    }
                }
            }
            allowed_settings.push(setting);
        }

        let mut conn = self.conn.lock().expect("database mutex poisoned");
        let tx = conn.transaction()?;

        tx.execute("DELETE FROM playlist_tracks", [])?;
        tx.execute("DELETE FROM playlists", [])?;
        tx.execute("DELETE FROM playback_history", [])?;
        tx.execute("DELETE FROM addons", [])?;
        tx.execute("DELETE FROM app_settings", [])?;

        for pl in &payload.playlists {
            tx.execute(
                r#"
                INSERT INTO playlists (
                    id, title, description, remote_browse_id, thumbnail_url, created_at, updated_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                "#,
                params![
                    pl.id,
                    pl.title,
                    pl.description,
                    pl.remote_browse_id,
                    pl.thumbnail_url,
                    pl.created_at,
                    pl.updated_at,
                ],
            )?;
        }

        for pt in &payload.playlist_tracks {
            tx.execute(
                r#"
                INSERT INTO playlist_tracks (
                    playlist_id, position, video_id, title, artist, album,
                    duration_ms, thumbnail_url, added_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                "#,
                params![
                    pt.playlist_id,
                    pt.position,
                    pt.video_id,
                    pt.title,
                    pt.artist,
                    pt.album,
                    pt.duration_ms,
                    pt.thumbnail_url,
                    pt.added_at,
                ],
            )?;
        }

        for item in &payload.playback_history {
            tx.execute(
                r#"
                INSERT INTO playback_history (
                    video_id, title, artist, album, duration_ms,
                    thumbnail_url, source_name, played_at, duration_listened_ms
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                "#,
                params![
                    item.video_id,
                    item.title,
                    item.artist,
                    item.album,
                    item.duration_ms.map(|v| v as i64),
                    item.thumbnail_url,
                    item.source_name,
                    item.played_at,
                    item.duration_listened_ms as i64,
                ],
            )?;
        }

        for addon in &payload.addons {
            tx.execute(
                r#"
                INSERT INTO addons (
                    id, name, base_url, version, description, enabled, priority,
                    allow_downloads, check_valid_lossless, bitchord_auth,
                    quality_options_json, picked_quality, created_at, updated_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
                "#,
                params![
                    addon.id,
                    addon.name,
                    addon.base_url,
                    addon.version,
                    addon.description,
                    i64::from(addon.enabled),
                    addon.priority,
                    i64::from(addon.allow_downloads),
                    i64::from(addon.check_valid_lossless),
                    i64::from(addon.bitchord_auth),
                    addon.quality_options_json,
                    addon.picked_quality,
                    addon.created_at,
                    addon.updated_at,
                ],
            )?;
        }

        for setting in &allowed_settings {
            tx.execute(
                r#"
                INSERT INTO app_settings (key, value_json, updated_at)
                VALUES (?1, ?2, ?3)
                "#,
                params![setting.key, setting.value_json, setting.updated_at],
            )?;
        }

        tx.commit()?;

        Ok(BackupImportSummary {
            playback_history_count: payload.playback_history.len(),
            playlists_count: payload.playlists.len(),
            playlist_tracks_count: payload.playlist_tracks.len(),
            addons_count: payload.addons.len(),
            app_settings_count: allowed_settings.len(),
        })
    }

    fn map_local_folder_row(row: &Row<'_>) -> rusqlite::Result<LocalFolder> {
        let kind_str: String = row.get(1)?;
        let raw_password: Option<String> = row.get(5)?;
        let password = dpapi::decrypt_optional(raw_password).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(5, rusqlite::types::Type::Text, Box::new(e))
        })?;
        let has_password = password.as_deref().is_some_and(|p| !p.is_empty());
        Ok(LocalFolder {
            id: row.get(0)?,
            kind: LocalSourceKind::from_db_str(&kind_str),
            name: row.get(2)?,
            path: row.get(3)?,
            username: row.get(4)?,
            password,
            has_password,
            enabled: row.get::<_, i64>(6)? != 0,
            last_scanned_at: row.get(7)?,
            track_count: row.get::<_, i64>(8)?.max(0) as usize,
            created_at: row.get(9)?,
            updated_at: row.get(10)?,
        })
    }

    fn map_local_track_row(row: &Row<'_>) -> rusqlite::Result<LocalTrack> {
        let kind_str: String = row.get(2)?;
        Ok(LocalTrack {
            id: row.get(0)?,
            folder_id: row.get(1)?,
            source_kind: LocalSourceKind::from_db_str(&kind_str),
            file_path: row.get(3)?,
            title: row.get(4)?,
            artist: row.get(5)?,
            album: row.get(6)?,
            track_number: row.get::<_, Option<i64>>(7)?.and_then(|v| u32::try_from(v).ok()),
            duration_ms: row.get::<_, Option<i64>>(8)?.and_then(|v| u64::try_from(v).ok()),
            codec: row.get(9)?,
            sample_rate_hz: row.get::<_, Option<i64>>(10)?.and_then(|v| u32::try_from(v).ok()),
            bit_depth: row.get::<_, Option<i64>>(11)?.and_then(|v| u8::try_from(v).ok()),
            channels: row.get::<_, Option<i64>>(12)?.and_then(|v| u8::try_from(v).ok()),
            bitrate_kbps: row.get::<_, Option<i64>>(13)?.and_then(|v| u32::try_from(v).ok()),
            file_size: row.get::<_, Option<i64>>(14)?.and_then(|v| u64::try_from(v).ok()),
            modified_at: row.get(15)?,
            artwork_data_url: row.get(16)?,
            indexed_at: row.get(17)?,
        })
    }

    /// Lists all configured local folders and SMB/WebDAV network shares.
    pub fn list_local_folders(&self) -> CoreResult<Vec<LocalFolder>> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let mut stmt = conn.prepare(
            r#"
            SELECT id, kind, name, path, username, password, enabled,
                   last_scanned_at, track_count, created_at, updated_at
            FROM local_folders
            ORDER BY created_at ASC, name ASC
            "#,
        )?;
        let rows = stmt.query_map([], Self::map_local_folder_row)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Fetches a single local folder or network share by ID.
    pub fn get_local_folder(&self, folder_id: &str) -> CoreResult<Option<LocalFolder>> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let row = conn
            .query_row(
                r#"
                SELECT id, kind, name, path, username, password, enabled,
                       last_scanned_at, track_count, created_at, updated_at
                FROM local_folders
                WHERE id = ?1
                "#,
                params![folder_id],
                Self::map_local_folder_row,
            )
            .optional()?;
        Ok(row)
    }

    /// Inserts or updates a local folder or network share by normalized `path`.
    pub fn upsert_local_folder(&self, folder: &LocalFolder) -> CoreResult<LocalFolder> {
        let now = Utc::now().timestamp();
        let encrypted_password = dpapi::encrypt_optional(folder.password.as_deref())?;
        let conn = self.conn.lock().expect("database mutex poisoned");
        conn.execute(
            r#"
            INSERT INTO local_folders (
                id, kind, name, path, username, password, enabled,
                last_scanned_at, track_count, created_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
            ON CONFLICT(path) DO UPDATE SET
                kind = excluded.kind,
                name = excluded.name,
                username = excluded.username,
                password = COALESCE(excluded.password, local_folders.password),
                enabled = excluded.enabled,
                updated_at = excluded.updated_at
            "#,
            params![
                folder.id,
                folder.kind.as_db_str(),
                folder.name,
                folder.path,
                folder.username,
                encrypted_password,
                i64::from(folder.enabled),
                folder.last_scanned_at,
                folder.track_count as i64,
                if folder.created_at > 0 { folder.created_at } else { now },
                now,
            ],
        )?;
        let saved = conn.query_row(
            r#"
            SELECT id, kind, name, path, username, password, enabled,
                   last_scanned_at, track_count, created_at, updated_at
            FROM local_folders
            WHERE path = ?1
            "#,
            params![folder.path],
            Self::map_local_folder_row,
        )?;
        Ok(saved)
    }

    /// Removes a local folder or network share (and cascades deletion of its indexed tracks).
    pub fn remove_local_folder(&self, folder_id: &str) -> CoreResult<bool> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let deleted = conn.execute("DELETE FROM local_folders WHERE id = ?1", params![folder_id])?;
        Ok(deleted > 0)
    }

    /// Atomically replaces all indexed tracks belonging to `folder_id` and updates folder metadata.
    pub fn replace_folder_tracks(
        &self,
        folder_id: &str,
        tracks: &[LocalTrack],
        scanned_at: i64,
    ) -> CoreResult<usize> {
        let mut conn = self.conn.lock().expect("database mutex poisoned");
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM local_tracks WHERE folder_id = ?1", params![folder_id])?;
        {
            let mut stmt = tx.prepare(
                r#"
                INSERT OR REPLACE INTO local_tracks (
                    id, folder_id, source_kind, file_path, title, artist, album,
                    track_number, duration_ms, codec, sample_rate_hz, bit_depth,
                    channels, bitrate_kbps, file_size, modified_at, artwork_data_url, indexed_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)
                "#,
            )?;
            for t in tracks {
                stmt.execute(params![
                    t.id,
                    folder_id,
                    t.source_kind.as_db_str(),
                    t.file_path,
                    t.title,
                    t.artist,
                    t.album,
                    t.track_number.map(i64::from),
                    t.duration_ms.map(|v| v as i64),
                    t.codec,
                    t.sample_rate_hz.map(i64::from),
                    t.bit_depth.map(i64::from),
                    t.channels.map(i64::from),
                    t.bitrate_kbps.map(i64::from),
                    t.file_size.map(|v| v as i64),
                    t.modified_at,
                    t.artwork_data_url,
                    t.indexed_at,
                ])?;
            }
        }
        tx.execute(
            "UPDATE local_folders SET last_scanned_at = ?1, track_count = ?2, updated_at = ?1 WHERE id = ?3",
            params![scanned_at, tracks.len() as i64, folder_id],
        )?;
        tx.commit()?;
        Ok(tracks.len())
    }

    /// Lists indexed local and network tracks. When `filter_non_music` is `true`,
    /// hides audio clips with a known duration shorter than 30 seconds.
    pub fn list_local_tracks(&self, filter_non_music: bool) -> CoreResult<Vec<LocalTrack>> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let sql = if filter_non_music {
            r#"
            SELECT id, folder_id, source_kind, file_path, title, artist, album,
                   track_number, duration_ms, codec, sample_rate_hz, bit_depth,
                   channels, bitrate_kbps, file_size, modified_at, artwork_data_url, indexed_at
            FROM local_tracks
            WHERE duration_ms IS NULL OR duration_ms >= ?1
            ORDER BY lower(artist) ASC, lower(COALESCE(album, '')) ASC,
                     COALESCE(track_number, 999999) ASC, lower(title) ASC
            "#
        } else {
            r#"
            SELECT id, folder_id, source_kind, file_path, title, artist, album,
                   track_number, duration_ms, codec, sample_rate_hz, bit_depth,
                   channels, bitrate_kbps, file_size, modified_at, artwork_data_url, indexed_at
            FROM local_tracks
            ORDER BY lower(artist) ASC, lower(COALESCE(album, '')) ASC,
                     COALESCE(track_number, 999999) ASC, lower(title) ASC
            "#
        };
        let mut stmt = conn.prepare(sql)?;
        let rows = if filter_non_music {
            stmt.query_map(
                params![NON_MUSIC_FILTER_MIN_DURATION_MS as i64],
                Self::map_local_track_row,
            )?
            .collect::<Result<Vec<_>, _>>()?
        } else {
            stmt.query_map([], Self::map_local_track_row)?
                .collect::<Result<Vec<_>, _>>()?
        };
        Ok(rows)
    }

    /// Fetches a single indexed local/network track by its `local:...` ID.
    pub fn get_local_track(&self, track_id: &str) -> CoreResult<Option<LocalTrack>> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let row = conn
            .query_row(
                r#"
                SELECT id, folder_id, source_kind, file_path, title, artist, album,
                       track_number, duration_ms, codec, sample_rate_hz, bit_depth,
                       channels, bitrate_kbps, file_size, modified_at, artwork_data_url, indexed_at
                FROM local_tracks
                WHERE id = ?1
                "#,
                params![track_id],
                Self::map_local_track_row,
            )
            .optional()?;
        Ok(row)
    }

    /// Reads persisted `LocalLibrarySettings` (defaults to `filter_non_music_audio = true`).
    pub fn get_local_library_settings(&self) -> CoreResult<LocalLibrarySettings> {
        let defaults = LocalLibrarySettings::default();
        let filter_non_music_audio = self
            .get_setting(SETTING_LOCAL_FILTER_NON_MUSIC)?
            .and_then(|raw| serde_json::from_str::<bool>(&raw).ok())
            .unwrap_or(defaults.filter_non_music_audio);
        Ok(LocalLibrarySettings {
            filter_non_music_audio,
        })
    }

    /// Persists the `filter_non_music_audio` toggle in `app_settings`.
    pub fn set_local_filter_non_music(&self, enabled: bool) -> CoreResult<LocalLibrarySettings> {
        self.set_setting(
            SETTING_LOCAL_FILTER_NON_MUSIC,
            if enabled { "true" } else { "false" },
        )?;
        Ok(LocalLibrarySettings {
            filter_non_music_audio: enabled,
        })
    }

    fn map_local_playlist_row(row: &Row<'_>) -> rusqlite::Result<LocalPlaylist> {
        Ok(LocalPlaylist {
            id: row.get(0)?,
            title: row.get(1)?,
            description: row.get(2)?,
            remote_browse_id: row.get(3)?,
            thumbnail_url: row.get(4)?,
            track_count: row.get::<_, i64>(5)?.max(0) as usize,
            created_at: row.get(6)?,
            updated_at: row.get(7)?,
        })
    }

    /// Lists all local SQLite playlists (including synced Spotify playlists), newest updated first.
    pub fn list_local_playlists(&self) -> CoreResult<Vec<LocalPlaylist>> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let mut stmt = conn.prepare(
            r#"
            SELECT p.id, p.title, p.description, p.remote_browse_id, p.thumbnail_url,
                   (SELECT COUNT(*) FROM playlist_tracks pt WHERE pt.playlist_id = p.id) AS track_count,
                   p.created_at, p.updated_at
            FROM playlists p
            ORDER BY p.updated_at DESC, p.created_at DESC
            "#,
        )?;
        let rows = stmt.query_map([], Self::map_local_playlist_row)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Fetches a single local playlist by its primary `id`.
    pub fn get_local_playlist(&self, playlist_id: &str) -> CoreResult<Option<LocalPlaylist>> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let row = conn
            .query_row(
                r#"
                SELECT p.id, p.title, p.description, p.remote_browse_id, p.thumbnail_url,
                       (SELECT COUNT(*) FROM playlist_tracks pt WHERE pt.playlist_id = p.id) AS track_count,
                       p.created_at, p.updated_at
                FROM playlists p
                WHERE p.id = ?1
                "#,
                params![playlist_id],
                Self::map_local_playlist_row,
            )
            .optional()?;
        Ok(row)
    }

    /// Fetches a single local playlist by its `remote_browse_id` (e.g. `spotify:playlist:<id>` or `spotify:liked`).
    pub fn get_local_playlist_by_remote_id(
        &self,
        remote_browse_id: &str,
    ) -> CoreResult<Option<LocalPlaylist>> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let row = conn
            .query_row(
                r#"
                SELECT p.id, p.title, p.description, p.remote_browse_id, p.thumbnail_url,
                       (SELECT COUNT(*) FROM playlist_tracks pt WHERE pt.playlist_id = p.id) AS track_count,
                       p.created_at, p.updated_at
                FROM playlists p
                WHERE p.remote_browse_id = ?1
                LIMIT 1
                "#,
                params![remote_browse_id],
                Self::map_local_playlist_row,
            )
            .optional()?;
        Ok(row)
    }

    /// Fetches a single local playlist matching either `playlists.id` or `playlists.remote_browse_id`.
    pub fn get_local_playlist_by_id_or_remote(
        &self,
        id_or_remote: &str,
    ) -> CoreResult<Option<LocalPlaylist>> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let row = conn
            .query_row(
                r#"
                SELECT p.id, p.title, p.description, p.remote_browse_id, p.thumbnail_url,
                       (SELECT COUNT(*) FROM playlist_tracks pt WHERE pt.playlist_id = p.id) AS track_count,
                       p.created_at, p.updated_at
                FROM playlists p
                WHERE p.id = ?1 OR p.remote_browse_id = ?1
                LIMIT 1
                "#,
                params![id_or_remote],
                Self::map_local_playlist_row,
            )
            .optional()?;
        Ok(row)
    }

    /// Lists ordered playable `Track` rows stored in `playlist_tracks` for a local playlist
    /// identified by either `playlists.id` or `playlists.remote_browse_id`.
    pub fn get_local_playlist_tracks(&self, id_or_remote: &str) -> CoreResult<Vec<Track>> {
        let Some(pl) = self.get_local_playlist_by_id_or_remote(id_or_remote)? else {
            return Ok(Vec::new());
        };
        let conn = self.conn.lock().expect("database mutex poisoned");
        let mut stmt = conn.prepare(
            r#"
            SELECT video_id, title, artist, album, duration_ms, thumbnail_url
            FROM playlist_tracks
            WHERE playlist_id = ?1
            ORDER BY position ASC
            "#,
        )?;
        let source_title = pl.title.clone();
        let rows = stmt.query_map(params![pl.id], |row| {
            let video_id: String = row.get(0)?;
            let title: String = row.get(1)?;
            let artist: String = row.get(2)?;
            let album_name: Option<String> = row.get(3)?;
            let duration_ms: Option<u64> = row
                .get::<_, Option<i64>>(4)?
                .and_then(|v| u64::try_from(v).ok());
            let thumbnail_url: Option<String> = row.get(5)?;
            let artists = artist
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|name| ArtistRef {
                    name: name.to_string(),
                    browse_id: None,
                })
                .collect();
            Ok(Track {
                video_id,
                title,
                artist,
                artists,
                album_id: None,
                album_name,
                duration_ms,
                thumbnail_url,
                is_video: false,
                is_explicit: None,
                queue_tier: QueueTier::Context,
                queue_entry_id: None,
                playback_source: Some(source_title.clone()),
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Inserts or updates a synced remote playlist (keyed by `remote_browse_id`, e.g.
    /// `spotify:playlist:<id>` or `spotify:liked`) and atomically replaces its `playlist_tracks`
    /// without duplicating rows on re-sync.
    pub fn upsert_synced_playlist(
        &self,
        remote_browse_id: &str,
        title: &str,
        description: &str,
        thumbnail_url: Option<&str>,
        tracks: &[Track],
    ) -> CoreResult<LocalPlaylist> {
        let remote_key = remote_browse_id.trim();
        if remote_key.is_empty() {
            return Err(CoreError::InvalidInput(
                "remote_browse_id cannot be empty".to_string(),
            ));
        }
        let clean_title = title.trim();
        let effective_title = if clean_title.is_empty() {
            "Untitled Playlist"
        } else {
            clean_title
        };
        let now = Utc::now().timestamp();
        let mut conn = self.conn.lock().expect("database mutex poisoned");
        let tx = conn.transaction()?;

        let existing: Option<(String, i64)> = tx
            .query_row(
                "SELECT id, created_at FROM playlists WHERE remote_browse_id = ?1 LIMIT 1",
                params![remote_key],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;

        let (playlist_id, created_at) = match existing {
            Some((existing_id, existing_created)) => {
                tx.execute(
                    r#"
                    UPDATE playlists
                    SET title = ?1,
                        description = ?2,
                        thumbnail_url = COALESCE(?3, thumbnail_url),
                        updated_at = ?4
                    WHERE id = ?5
                    "#,
                    params![effective_title, description, thumbnail_url, now, existing_id],
                )?;
                (existing_id, existing_created)
            }
            None => {
                let new_id = format!("local:playlist:{}", uuid::Uuid::new_v4());
                tx.execute(
                    r#"
                    INSERT INTO playlists (
                        id, title, description, remote_browse_id, thumbnail_url, created_at, updated_at
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                    "#,
                    params![
                        new_id,
                        effective_title,
                        description,
                        remote_key,
                        thumbnail_url,
                        now,
                        now,
                    ],
                )?;
                (new_id, now)
            }
        };

        tx.execute(
            "DELETE FROM playlist_tracks WHERE playlist_id = ?1",
            params![playlist_id],
        )?;

        {
            let mut stmt = tx.prepare(
                r#"
                INSERT INTO playlist_tracks (
                    playlist_id, position, video_id, title, artist, album,
                    duration_ms, thumbnail_url, added_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                "#,
            )?;
            for (idx, track) in tracks.iter().enumerate() {
                stmt.execute(params![
                    playlist_id,
                    idx as i64,
                    track.video_id,
                    track.title,
                    track.artist,
                    track.album_name,
                    track.duration_ms.map(|v| v as i64),
                    track.thumbnail_url,
                    now,
                ])?;
            }
        }

        let final_thumb: Option<String> = tx
            .query_row(
                "SELECT thumbnail_url FROM playlists WHERE id = ?1",
                params![playlist_id],
                |row| row.get(0),
            )
            .optional()?
            .flatten();

        tx.commit()?;

        Ok(LocalPlaylist {
            id: playlist_id,
            title: effective_title.to_string(),
            description: description.to_string(),
            remote_browse_id: Some(remote_key.to_string()),
            thumbnail_url: final_thumb,
            track_count: tracks.len(),
            created_at,
            updated_at: now,
        })
    }

    /// Creates a new local SQLite playlist (`id = "local:playlist:<uuid>"`, `remote_browse_id = NULL`)
    /// with optional initial tracks (deduplicated by `video_id`).
    pub fn create_local_playlist(
        &self,
        title: &str,
        description: &str,
        initial_tracks: &[Track],
    ) -> CoreResult<LocalPlaylist> {
        let clean_title = title.trim();
        if clean_title.is_empty() {
            return Err(CoreError::InvalidInput(
                "Playlist title cannot be empty".to_string(),
            ));
        }

        let mut seen_video_ids = std::collections::HashSet::new();
        let mut unique_tracks: Vec<&Track> = Vec::with_capacity(initial_tracks.len());
        for track in initial_tracks {
            let vid = track.video_id.trim();
            if !vid.is_empty() && seen_video_ids.insert(vid.to_string()) {
                unique_tracks.push(track);
            }
        }

        let thumbnail_url = unique_tracks
            .iter()
            .find_map(|t| {
                t.thumbnail_url
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
            });

        let playlist_id = format!("local:playlist:{}", uuid::Uuid::new_v4());
        let clean_desc = description.trim();
        let now = Utc::now().timestamp();

        let mut conn = self.conn.lock().expect("database mutex poisoned");
        let tx = conn.transaction()?;

        tx.execute(
            r#"
            INSERT INTO playlists (
                id, title, description, remote_browse_id, thumbnail_url, created_at, updated_at
            ) VALUES (?1, ?2, ?3, NULL, ?4, ?5, ?5)
            "#,
            params![playlist_id, clean_title, clean_desc, thumbnail_url, now],
        )?;

        if !unique_tracks.is_empty() {
            let mut stmt = tx.prepare(
                r#"
                INSERT INTO playlist_tracks (
                    playlist_id, position, video_id, title, artist, album,
                    duration_ms, thumbnail_url, added_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                "#,
            )?;
            for (idx, track) in unique_tracks.iter().enumerate() {
                stmt.execute(params![
                    playlist_id,
                    idx as i64,
                    track.video_id.trim(),
                    track.title,
                    track.artist,
                    track.album_name,
                    track.duration_ms.map(|v| v as i64),
                    track.thumbnail_url,
                    now,
                ])?;
            }
        }

        tx.commit()?;

        Ok(LocalPlaylist {
            id: playlist_id,
            title: clean_title.to_string(),
            description: clean_desc.to_string(),
            remote_browse_id: None,
            thumbnail_url,
            track_count: unique_tracks.len(),
            created_at: now,
            updated_at: now,
        })
    }

    /// Appends `track` to a local SQLite playlist (including playlists imported from Spotify)
    /// at `MAX(position) + 1`, updating `thumbnail_url` if empty and `updated_at`, while preventing
    /// exact `video_id` duplicates inside the playlist.
    pub fn add_track_to_local_playlist(
        &self,
        playlist_id: &str,
        track: &Track,
    ) -> CoreResult<LocalPlaylist> {
        let trimmed_pl = playlist_id.trim();
        if trimmed_pl.is_empty() {
            return Err(CoreError::InvalidInput(
                "playlist_id cannot be empty".to_string(),
            ));
        }
        let trimmed_vid = track.video_id.trim();
        if trimmed_vid.is_empty() {
            return Err(CoreError::InvalidInput(
                "track.video_id cannot be empty".to_string(),
            ));
        }

        let now = Utc::now().timestamp();
        let track_thumb = track
            .thumbnail_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let mut conn = self.conn.lock().expect("database mutex poisoned");
        let tx = conn.transaction()?;

        let resolved_id: String = tx
            .query_row(
                "SELECT id FROM playlists WHERE id = ?1 OR remote_browse_id = ?1 LIMIT 1",
                params![trimmed_pl],
                |row| row.get(0),
            )
            .optional()?
            .ok_or_else(|| {
                CoreError::InvalidInput(format!("Local playlist not found: {trimmed_pl}"))
            })?;

        let already_exists: bool = tx
            .query_row(
                "SELECT 1 FROM playlist_tracks WHERE playlist_id = ?1 AND video_id = ?2 LIMIT 1",
                params![resolved_id, trimmed_vid],
                |_| Ok(true),
            )
            .optional()?
            .unwrap_or(false);

        if !already_exists {
            let next_pos: i64 = tx.query_row(
                "SELECT COALESCE(MAX(position), -1) + 1 FROM playlist_tracks WHERE playlist_id = ?1",
                params![resolved_id],
                |row| row.get(0),
            )?;

            tx.execute(
                r#"
                INSERT INTO playlist_tracks (
                    playlist_id, position, video_id, title, artist, album,
                    duration_ms, thumbnail_url, added_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                "#,
                params![
                    resolved_id,
                    next_pos,
                    trimmed_vid,
                    track.title,
                    track.artist,
                    track.album_name,
                    track.duration_ms.map(|v| v as i64),
                    track.thumbnail_url,
                    now,
                ],
            )?;

            tx.execute(
                r#"
                UPDATE playlists
                SET thumbnail_url = CASE
                        WHEN thumbnail_url IS NULL OR trim(thumbnail_url) = '' THEN ?1
                        ELSE thumbnail_url
                    END,
                    updated_at = ?2
                WHERE id = ?3
                "#,
                params![track_thumb, now, resolved_id],
            )?;
        }

        let updated = tx.query_row(
            r#"
            SELECT p.id, p.title, p.description, p.remote_browse_id, p.thumbnail_url,
                   (SELECT COUNT(*) FROM playlist_tracks pt WHERE pt.playlist_id = p.id) AS track_count,
                   p.created_at, p.updated_at
            FROM playlists p
            WHERE p.id = ?1
            "#,
            params![resolved_id],
            Self::map_local_playlist_row,
        )?;

        tx.commit()?;
        Ok(updated)
    }

    /// Deletes a local playlist (and cascades deletion of its `playlist_tracks`).
    pub fn delete_local_playlist(&self, playlist_id: &str) -> CoreResult<bool> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let deleted = conn.execute("DELETE FROM playlists WHERE id = ?1", params![playlist_id])?;
        Ok(deleted > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_addon(id: &str, url: &str, priority: i32) -> AddonConfig {
        AddonConfig {
            id: id.to_string(),
            name: format!("Name {id}"),
            base_url: url.to_string(),
            version: "1.0.0".to_string(),
            description: "Test add-on".to_string(),
            enabled: true,
            priority,
            capabilities: AddonCapabilityFlags {
                allow_downloads: true,
                check_valid_lossless: true,
                bitchord_auth: false,
            },
            quality_options_json: r#"[{"value":"LOSSLESS","label":"FLAC"}]"#.to_string(),
            picked_quality: Some("LOSSLESS".to_string()),
        }
    }

    #[test]
    fn test_file_database_uses_wal_and_creates_all_tables() {
        let tmp_dir = std::env::temp_dir().join(format!("bitchord-db-test-{}", uuid::Uuid::new_v4()));
        let db_path = tmp_dir.join("bitchord.db");
        let db = Database::open(&db_path).expect("open on-disk db");

        assert_eq!(db.journal_mode().unwrap().to_ascii_lowercase(), "wal");
        assert_eq!(db.schema_version().unwrap(), CURRENT_SCHEMA_VERSION);

        let expected_tables = [
            "addons",
            "playlists",
            "playlist_tracks",
            "playback_history",
            "track_cache",
            "lyrics_cache",
            "app_settings",
            "auth_sessions",
            "local_folders",
            "local_tracks",
            "mood_cover_cache",
            "apple_music_cache",
        ];
        {
            let conn = db.conn.lock().unwrap();
            for table in expected_tables {
                let count: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                        params![table],
                        |row| row.get(0),
                    )
                    .unwrap();
                assert_eq!(count, 1, "missing table {table}");
            }
        }

        drop(db);
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_addon_full_crud_and_priority() {
        let db = Database::open_in_memory().unwrap();
        let a = sample_addon("com.a", "https://a.example.com", 5);
        let b = sample_addon("com.b", "https://b.example.com", 1);

        db.upsert_addon(&a).unwrap();
        db.upsert_addon(&b).unwrap();

        let listed = db.list_addons().unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].id, "com.b");
        assert_eq!(listed[1].id, "com.a");

        assert!(db.get_addon("com.a").unwrap().is_some());
        assert!(db
            .get_addon_by_base_url("https://b.example.com")
            .unwrap()
            .is_some());

        assert!(db.set_addon_priority("com.a", 0).unwrap());
        let listed = db.list_addons().unwrap();
        assert_eq!(listed[0].id, "com.a");

        assert!(db.set_addon_enabled("com.a", false).unwrap());
        let enabled = db.list_enabled_addons().unwrap();
        assert_eq!(enabled.len(), 1);
        assert_eq!(enabled[0].id, "com.b");

        assert!(db
            .set_addon_picked_quality("com.b", Some("HI_RES_LOSSLESS"))
            .unwrap());
        assert_eq!(
            db.get_addon("com.b").unwrap().unwrap().picked_quality.as_deref(),
            Some("HI_RES_LOSSLESS")
        );

        assert!(db.remove_addon("com.a").unwrap());
        assert!(!db.remove_addon("com.missing").unwrap());
        assert_eq!(db.list_addons().unwrap().len(), 1);
    }

    #[test]
    fn test_addon_resolution_mode_persistence() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(
            db.get_addon_resolution_mode().unwrap(),
            AddonResolutionMode::BeforePlay
        );

        db.set_addon_resolution_mode(AddonResolutionMode::ManualOnDemand)
            .unwrap();
        assert_eq!(
            db.get_addon_resolution_mode().unwrap(),
            AddonResolutionMode::ManualOnDemand
        );

        db.set_addon_resolution_mode(AddonResolutionMode::Disabled)
            .unwrap();
        assert_eq!(
            db.get_addon_resolution_mode().unwrap(),
            AddonResolutionMode::Disabled
        );
    }

    #[test]
    fn test_auth_session_crud() {
        let db = Database::open_in_memory().unwrap();
        assert!(db.get_auth_session("youtube_music").unwrap().is_none());

        let alice = StoredAuthSession {
            account_id: "youtube_music:alice@example.com:0".to_string(),
            provider: "youtube_music".to_string(),
            cookie_header: "SID=abc; SAPISID=xyz".to_string(),
            sapisid: "xyz".to_string(),
            auth_user: "0".to_string(),
            display_name: Some("Alice".to_string()),
            email: Some("alice@example.com".to_string()),
            avatar_url: Some("https://lh3.googleusercontent.com/a/alice".to_string()),
            is_active: true,
            updated_at: 1_700_000_000,
        };
        let bob = StoredAuthSession {
            account_id: "youtube_music:bob@example.com:0".to_string(),
            provider: "youtube_music".to_string(),
            cookie_header: "SID=def; SAPISID=uvw".to_string(),
            sapisid: "uvw".to_string(),
            auth_user: "0".to_string(),
            display_name: Some("Bob".to_string()),
            email: Some("bob@example.com".to_string()),
            avatar_url: Some("https://lh3.googleusercontent.com/a/bob".to_string()),
            is_active: true,
            updated_at: 1_700_000_100,
        };

        db.upsert_auth_session(&alice).unwrap();
        db.upsert_auth_session(&bob).unwrap();

        let all = db.list_auth_sessions("youtube_music").unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].account_id, bob.account_id);
        assert!(all[0].is_active);
        assert!(!all[1].is_active);

        let switched = db
            .set_active_auth_session("youtube_music", &alice.account_id)
            .unwrap()
            .unwrap();
        assert_eq!(switched.account_id, alice.account_id);
        assert!(switched.is_active);

        assert!(db
            .update_auth_profile(
                &alice.account_id,
                Some("Alice B."),
                Some("alice@example.com"),
                Some("https://example.com/a.jpg"),
            )
            .unwrap());
        let updated = db
            .get_auth_session_by_id(&alice.account_id)
            .unwrap()
            .unwrap();
        assert_eq!(updated.display_name.as_deref(), Some("Alice B."));
        assert_eq!(updated.email.as_deref(), Some("alice@example.com"));

        assert!(db.delete_auth_session_by_id(&alice.account_id).unwrap());
        assert_eq!(db.list_auth_sessions("youtube_music").unwrap().len(), 1);

        assert!(db.delete_auth_session("youtube_music").unwrap());
        assert!(db.get_auth_session("youtube_music").unwrap().is_none());
    }

    #[test]
    fn test_discord_rpc_settings_persistence() {
        let db = Database::open_in_memory().unwrap();
        let initial = db.get_discord_rpc_settings().unwrap();
        assert!(initial.enabled);
        assert!(initial.show_lossless_badge);
        assert!(!initial.clear_on_pause);
        assert!(initial.client_id.is_none());
        assert_eq!(
            initial.effective_client_id(),
            crate::models::DEFAULT_DISCORD_CLIENT_ID
        );

        let updated = DiscordRpcSettings {
            enabled: false,
            show_lossless_badge: false,
            clear_on_pause: true,
            client_id: Some("  123456789012345678  ".to_string()),
        };
        let saved = db.set_discord_rpc_settings(&updated).unwrap();
        assert!(!saved.enabled);
        assert!(!saved.show_lossless_badge);
        assert!(saved.clear_on_pause);
        assert_eq!(saved.client_id.as_deref(), Some("123456789012345678"));
        assert_eq!(saved.effective_client_id(), "123456789012345678");

        let reloaded = db.get_discord_rpc_settings().unwrap();
        assert_eq!(reloaded, saved);

        // Resetting to empty or default client ID normalizes back to None.
        let reset = DiscordRpcSettings {
            enabled: true,
            show_lossless_badge: true,
            clear_on_pause: false,
            client_id: Some("   ".to_string()),
        };
        let saved_reset = db.set_discord_rpc_settings(&reset).unwrap();
        assert!(saved_reset.client_id.is_none());
        assert_eq!(
            saved_reset.effective_client_id(),
            crate::models::DEFAULT_DISCORD_CLIENT_ID
        );
    }

    #[test]
    fn test_replay_stats_aggregation_and_year_filter() {
        let db = Database::open_in_memory().unwrap();
        let current_year = Local::now().year();
        let expected_december = Local::now().month() == 12;

        let ts_this_year = Local
            .with_ymd_and_hms(current_year, 6, 15, 12, 0, 0)
            .earliest()
            .unwrap()
            .timestamp();
        let ts_prev_year = Local
            .with_ymd_and_hms(current_year - 1, 6, 15, 12, 0, 0)
            .earliest()
            .unwrap()
            .timestamp();

        let id1 = db
            .record_playback_history(&PlaybackHistoryEntry {
                id: None,
                video_id: "vid1".to_string(),
                title: "Starboy".to_string(),
                artist: "The Weeknd".to_string(),
                album: Some("Starboy".to_string()),
                duration_ms: Some(230_000),
                thumbnail_url: Some("https://img.example/starboy.jpg".to_string()),
                source_name: Some("YouTube Music".to_string()),
                played_at: ts_this_year,
                duration_listened_ms: 180_000,
            })
            .unwrap();
        // Update listened duration to 240_000ms (4 min)
        assert!(db.update_playback_history_duration(id1, 240_000).unwrap());

        db.record_playback_history(&PlaybackHistoryEntry {
            id: None,
            video_id: "vid1".to_string(),
            title: "Starboy".to_string(),
            artist: "The Weeknd".to_string(),
            album: Some("Starboy".to_string()),
            duration_ms: Some(230_000),
            thumbnail_url: Some("https://img.example/starboy.jpg".to_string()),
            source_name: Some("YouTube Music".to_string()),
            played_at: ts_this_year + 300,
            duration_listened_ms: 120_000, // 2 min
        })
        .unwrap();

        db.record_playback_history(&PlaybackHistoryEntry {
            id: None,
            video_id: "vid2".to_string(),
            title: "Midnight City".to_string(),
            artist: "M83".to_string(),
            album: Some("Hurry Up, We're Dreaming".to_string()),
            duration_ms: Some(244_000),
            thumbnail_url: Some("https://img.example/m83.jpg".to_string()),
            source_name: Some("FLAC".to_string()),
            played_at: ts_this_year + 600,
            duration_listened_ms: 180_000, // 3 min
        })
        .unwrap();

        // Previous year entry should not leak into current year stats
        db.record_playback_history(&PlaybackHistoryEntry {
            id: None,
            video_id: "vid_old".to_string(),
            title: "Old Song".to_string(),
            artist: "Legacy Artist".to_string(),
            album: Some("Old Album".to_string()),
            duration_ms: Some(300_000),
            thumbnail_url: None,
            source_name: None,
            played_at: ts_prev_year,
            duration_listened_ms: 300_000,
        })
        .unwrap();

        let stats = db.get_replay_stats(None).unwrap();
        assert_eq!(stats.year, current_year);
        assert_eq!(stats.is_december_season, expected_december);
        assert!(stats.has_history);
        assert_eq!(stats.total_plays, 3);
        assert_eq!(stats.total_duration_ms, 540_000);
        assert_eq!(stats.total_minutes_listened, 9);
        assert_eq!(stats.top_artists.len(), 2);
        assert_eq!(stats.top_artists[0].artist, "The Weeknd");
        assert_eq!(stats.top_artists[0].play_count, 2);
        assert_eq!(stats.top_artists[0].minutes_listened, 6);
        assert_eq!(stats.top_songs[0].video_id, "vid1");
        assert_eq!(stats.top_songs[0].play_count, 2);
        assert_eq!(stats.top_albums[0].album, "Starboy");
        assert_eq!(stats.top_albums[0].minutes_listened, 6);

        let prev_stats = db.get_replay_stats(Some(current_year - 1)).unwrap();
        assert_eq!(prev_stats.year, current_year - 1);
        assert_eq!(prev_stats.total_plays, 1);
        assert_eq!(prev_stats.total_minutes_listened, 5);
    }

    #[test]
    fn test_backup_export_import_roundtrip_and_atomic_rollback() {
        let src = Database::open_in_memory().unwrap();
        src.upsert_addon(&sample_addon("com.test.flac", "https://flac.example.com", 0))
            .unwrap();
        src.set_addon_resolution_mode(AddonResolutionMode::ManualOnDemand)
            .unwrap();
        src.record_playback_history(&PlaybackHistoryEntry {
            id: None,
            video_id: "vid42".to_string(),
            title: "Digital Love".to_string(),
            artist: "Daft Punk".to_string(),
            album: Some("Discovery".to_string()),
            duration_ms: Some(298_000),
            thumbnail_url: Some("https://img.example/discovery.jpg".to_string()),
            source_name: Some("Lossless".to_string()),
            played_at: Utc::now().timestamp(),
            duration_listened_ms: 240_000,
        })
        .unwrap();

        {
            let conn = src.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO playlists (id, title, description, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params!["pl1", "Favorites", "Local playlist", 1_700_000_000i64, 1_700_000_000i64],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO playlist_tracks (playlist_id, position, video_id, title, artist, album, duration_ms, thumbnail_url, added_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params!["pl1", 0i64, "vid42", "Digital Love", "Daft Punk", "Discovery", 298_000i64, "https://img.example/discovery.jpg", 1_700_000_000i64],
            )
            .unwrap();
        }

        let json = src.export_backup_json().unwrap();

        // Restore into a fresh database
        let dst = Database::open_in_memory().unwrap();
        let summary = dst.import_backup_json(&json).unwrap();
        assert_eq!(summary.playback_history_count, 1);
        assert_eq!(summary.playlists_count, 1);
        assert_eq!(summary.playlist_tracks_count, 1);
        assert_eq!(summary.addons_count, 1);
        assert_eq!(summary.app_settings_count, 1);

        assert_eq!(
            dst.get_addon_resolution_mode().unwrap(),
            AddonResolutionMode::ManualOnDemand
        );
        assert_eq!(dst.list_addons().unwrap().len(), 1);
        assert_eq!(dst.get_replay_stats(None).unwrap().total_plays, 1);

        // Invalid JSON must fail without modifying existing data
        assert!(dst.import_backup_json("{not valid json").is_err());
        assert_eq!(dst.get_replay_stats(None).unwrap().total_plays, 1);

        // Broken foreign key in playlist_tracks must roll back transaction atomically
        let broken_fk = r#"{
            "version": 1,
            "exportedAt": 1700000000,
            "app": "BitChord Desktop",
            "playbackHistory": [],
            "playlists": [],
            "playlistTracks": [{
                "playlistId": "nonexistent_pl",
                "position": 0,
                "videoId": "v1",
                "title": "Orphan",
                "artist": "Nobody",
                "album": null,
                "durationMs": 120000,
                "thumbnailUrl": null,
                "addedAt": 1700000000
            }],
            "addons": [],
            "appSettings": []
        }"#;
        assert!(dst.import_backup_json(broken_fk).is_err());
        // Original restored data must remain intact after rollback
        assert_eq!(dst.get_replay_stats(None).unwrap().total_plays, 1);
        assert_eq!(dst.list_addons().unwrap().len(), 1);
    }

    #[test]
    fn test_ui_content_preferences_and_zoom_validation() {
        assert!(UiContentPreferences::default().prefer_music_only);
        assert_eq!(UiContentPreferences::default().app_language, "en");
        let from_empty_json: UiContentPreferences = serde_json::from_str("{}").unwrap();
        assert!(from_empty_json.prefer_music_only);
        assert_eq!(from_empty_json.app_language, "en");

        assert_eq!(crate::models::normalize_app_language("id"), "id");
        assert_eq!(crate::models::normalize_app_language("id-ID"), "id");
        assert_eq!(crate::models::normalize_app_language("Indonesian"), "id");
        assert_eq!(crate::models::normalize_app_language("bahasa"), "id");
        assert_eq!(crate::models::normalize_app_language("en"), "en");
        assert_eq!(crate::models::normalize_app_language("en-US"), "en");
        assert_eq!(crate::models::normalize_app_language("fr"), "en");
        assert_eq!(crate::models::normalize_app_language(""), "en");

        let db = Database::open_in_memory().unwrap();
        let defaults = db.get_ui_content_preferences().unwrap();
        assert!(defaults.prefer_music_only);
        assert!(!defaults.hide_recents);
        assert!(!defaults.hide_videos_from_home);
        assert!(!defaults.hide_top_picks);
        assert!(!defaults.hide_moods);
        assert_eq!(defaults.ui_zoom_percent, 100);
        assert!(defaults.blur_unfocused_lyrics);
        assert_eq!(defaults.app_language, "en");

        let updated = db
            .set_ui_content_preferences(&UiContentPreferences {
                prefer_music_only: false,
                hide_recents: true,
                hide_videos_from_home: true,
                hide_top_picks: false,
                hide_moods: true,
                ui_zoom_percent: 120,
                blur_unfocused_lyrics: false,
                app_language: "ID".to_string(),
                share_listening_activity: false,
                apple_artist_art: true,
                apple_animated_artwork: true,
            })
            .unwrap();
        assert!(!updated.prefer_music_only);
        assert!(!db.get_ui_content_preferences().unwrap().prefer_music_only);
        assert_eq!(updated.app_language, "id");
        assert_eq!(updated.ui_zoom_percent, 120);
        assert!(!updated.blur_unfocused_lyrics);

        let back_to_en = db
            .set_ui_content_preferences(&UiContentPreferences {
                app_language: "unknown".to_string(),
                ..updated
            })
            .unwrap();
        assert_eq!(back_to_en.app_language, "en");

        assert_eq!(db.set_ui_zoom_percent(80).unwrap(), 80);
        assert_eq!(db.get_ui_content_preferences().unwrap().ui_zoom_percent, 80);
        assert!(db.set_ui_zoom_percent(85).is_err());
        assert!(db.set_ui_zoom_percent(200).is_err());
    }

    #[test]
    fn test_lyrics_sources_config_normalization_and_cache_invalidation() {
        use crate::models::{LyricsSourceConfig, CANONICAL_LYRICS_SOURCES};

        let db = Database::open_in_memory().unwrap();
        let defaults = db.get_lyrics_sources_config().unwrap();
        assert_eq!(defaults.sources.len(), 11);
        assert_eq!(defaults.sources[0].id, "LRC_RED");
        assert_eq!(defaults.sources[10].id, "GENIUS");
        assert!(defaults.sources.iter().all(|s| s.enabled));

        // Seed lyrics cache, then update config and ensure cache is invalidated.
        let doc = LyricDocument {
            provider: "lrc_red".to_string(),
            sync_type: LyricSyncType::WordSynced,
            lines: Vec::new(),
            raw_ttml: None,
        };
        db.put_cached_lyrics("test_key", &doc, 3600).unwrap();
        assert!(db.get_cached_lyrics("test_key").unwrap().is_some());

        let custom = LyricsSourcesConfig {
            sources: vec![
                LyricsSourceConfig {
                    id: "lrclib".to_string(),
                    enabled: true,
                },
                LyricsSourceConfig {
                    id: "LRC_RED".to_string(),
                    enabled: false,
                },
                LyricsSourceConfig {
                    id: "UNKNOWN_PROVIDER".to_string(),
                    enabled: true,
                },
            ],
        };
        let saved = db.set_lyrics_sources_config(&custom).unwrap();
        assert_eq!(saved.sources.len(), CANONICAL_LYRICS_SOURCES.len());
        assert_eq!(saved.sources[0].id, "LRCLIB");
        assert!(saved.sources[0].enabled);
        assert_eq!(saved.sources[1].id, "LRC_RED");
        assert!(!saved.sources[1].enabled);
        assert!(db.get_cached_lyrics("test_key").unwrap().is_none());
    }

    #[test]
    fn test_mood_cover_cache_roundtrip_and_ttl() {
        let db = Database::open_in_memory().unwrap();
        let key = "ggMPOg1uX1JOQWZFeDByc2Jm";
        let url = "https://lh3.googleusercontent.com/abc=w544-h544-l90-rj";

        assert_eq!(db.get_cached_mood_cover(key).unwrap(), None);

        db.put_cached_mood_cover(key, url, MOOD_COVER_CACHE_TTL_SECS)
            .unwrap();
        assert_eq!(
            db.get_cached_mood_cover(key).unwrap().as_deref(),
            Some(url)
        );

        let all = db.get_cached_mood_covers().unwrap();
        assert_eq!(all.get(key).map(String::as_str), Some(url));

        // Force expiry in the past and verify cache miss.
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "UPDATE mood_cover_cache SET expires_at = 1 WHERE params = ?1",
                params![key],
            )
            .unwrap();
        }
        assert_eq!(db.get_cached_mood_cover(key).unwrap(), None);
        assert!(db.get_cached_mood_covers().unwrap().is_empty());
    }

    fn sample_track(video_id: &str, title: &str, thumb: Option<&str>) -> Track {
        Track {
            video_id: video_id.to_string(),
            title: title.to_string(),
            artist: "Test Artist".to_string(),
            artists: vec![ArtistRef {
                name: "Test Artist".to_string(),
                browse_id: Some("UCtest123".to_string()),
            }],
            album_id: Some("MPREbtest".to_string()),
            album_name: Some("Test Album".to_string()),
            duration_ms: Some(210_000),
            thumbnail_url: thumb.map(ToString::to_string),
            is_video: false,
            is_explicit: Some(false),
            queue_tier: QueueTier::Context,
            queue_entry_id: None,
            playback_source: Some("YouTube Music".to_string()),
        }
    }

    #[test]
    fn test_create_local_playlist_and_add_tracks_with_dedup() {
        let db = Database::open_in_memory().unwrap();

        // Empty title should be rejected.
        assert!(db.create_local_playlist("   ", "", &[]).is_err());

        // Create an empty local playlist first.
        let empty_pl = db
            .create_local_playlist("Late Night Chill", "Ambient favorites", &[])
            .unwrap();
        assert!(empty_pl.id.starts_with("local:playlist:"));
        assert_eq!(empty_pl.title, "Late Night Chill");
        assert_eq!(empty_pl.description, "Ambient favorites");
        assert!(empty_pl.remote_browse_id.is_none());
        assert!(empty_pl.thumbnail_url.is_none());
        assert_eq!(empty_pl.track_count, 0);

        // Adding the first track populates thumbnail_url and increments track_count to 1.
        let t1 = sample_track("vid_aaa", "Midnight City", Some("https://img.example/1.jpg"));
        let after_t1 = db.add_track_to_local_playlist(&empty_pl.id, &t1).unwrap();
        assert_eq!(after_t1.track_count, 1);
        assert_eq!(
            after_t1.thumbnail_url.as_deref(),
            Some("https://img.example/1.jpg")
        );

        // Adding the exact same video_id again must be ignored (no duplicate).
        let after_dup = db.add_track_to_local_playlist(&empty_pl.id, &t1).unwrap();
        assert_eq!(after_dup.track_count, 1);

        // Adding a second distinct track appends at MAX(position) + 1 and preserves original thumbnail.
        let t2 = sample_track("vid_bbb", "Wait", Some("https://img.example/2.jpg"));
        let after_t2 = db.add_track_to_local_playlist(&empty_pl.id, &t2).unwrap();
        assert_eq!(after_t2.track_count, 2);
        assert_eq!(
            after_t2.thumbnail_url.as_deref(),
            Some("https://img.example/1.jpg")
        );

        let stored_tracks = db.get_local_playlist_tracks(&empty_pl.id).unwrap();
        assert_eq!(stored_tracks.len(), 2);
        assert_eq!(stored_tracks[0].video_id, "vid_aaa");
        assert_eq!(stored_tracks[1].video_id, "vid_bbb");

        // Creating a local playlist with initial tracks deduplicates initial_tracks and sets thumbnail.
        let seeded = db
            .create_local_playlist("Road Trip", "", &[t2.clone(), t2.clone(), t1.clone()])
            .unwrap();
        assert_eq!(seeded.track_count, 2);
        assert_eq!(
            seeded.thumbnail_url.as_deref(),
            Some("https://img.example/2.jpg")
        );
        let seeded_tracks = db.get_local_playlist_tracks(&seeded.id).unwrap();
        assert_eq!(seeded_tracks.len(), 2);
        assert_eq!(seeded_tracks[0].video_id, "vid_bbb");
        assert_eq!(seeded_tracks[1].video_id, "vid_aaa");

        // Adding a track to a Spotify-synced local playlist works seamlessly too.
        let spotify_pl = db
            .upsert_synced_playlist(
                "spotify:playlist:sp123",
                "Spotify Mix",
                "Imported",
                None,
                std::slice::from_ref(&t1),
            )
            .unwrap();
        assert_eq!(spotify_pl.track_count, 1);
        let updated_sp = db
            .add_track_to_local_playlist(&spotify_pl.id, &t2)
            .unwrap();
        assert_eq!(updated_sp.track_count, 2);
        assert_eq!(
            updated_sp.thumbnail_url.as_deref(),
            Some("https://img.example/2.jpg")
        );
        // Duplicate prevention also holds on synced playlists.
        let dup_sp = db
            .add_track_to_local_playlist(&spotify_pl.id, &t1)
            .unwrap();
        assert_eq!(dup_sp.track_count, 2);

        // Missing playlist returns error.
        assert!(db
            .add_track_to_local_playlist("local:playlist:does-not-exist", &t1)
            .is_err());
    }

    #[test]
    fn test_sensitive_columns_are_dpapi_encrypted_at_rest() {
        let db = Database::open_in_memory().unwrap();

        let session = StoredAuthSession {
            account_id: "youtube_music:sec@example.com:0".to_string(),
            provider: "youtube_music".to_string(),
            cookie_header: "SID=top-secret-sid; SAPISID=top-secret-sapisid".to_string(),
            sapisid: "top-secret-sapisid".to_string(),
            auth_user: "0".to_string(),
            display_name: Some("Sec User".to_string()),
            email: Some("sec@example.com".to_string()),
            avatar_url: None,
            is_active: true,
            updated_at: 1_700_000_000,
        };
        db.upsert_auth_session(&session).unwrap();

        let folder = LocalFolder {
            id: "folder-webdav-sec".to_string(),
            kind: LocalSourceKind::WebDav,
            name: "NAS Music".to_string(),
            path: "https://nas.local/music".to_string(),
            username: Some("nasuser".to_string()),
            password: Some("super-secret-nas-pass".to_string()),
            has_password: true,
            enabled: true,
            last_scanned_at: None,
            track_count: 0,
            created_at: 1_700_000_000,
            updated_at: 1_700_000_000,
        };
        let saved_folder = db.upsert_local_folder(&folder).unwrap();
        assert_eq!(saved_folder.password.as_deref(), Some("super-secret-nas-pass"));
        assert!(saved_folder.has_password);

        // Inspect raw SQLite columns directly to verify encryption at rest.
        {
            let conn = db.conn.lock().unwrap();
            let (raw_cookie, raw_sapisid): (String, String) = conn
                .query_row(
                    "SELECT cookie_header, sapisid FROM auth_sessions WHERE account_id = ?1",
                    params![session.account_id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .unwrap();
            let raw_password: String = conn
                .query_row(
                    "SELECT password FROM local_folders WHERE id = ?1",
                    params![folder.id],
                    |row| row.get(0),
                )
                .unwrap();

            #[cfg(windows)]
            {
                assert!(
                    raw_cookie.starts_with(dpapi::DPAPI_V1_PREFIX),
                    "raw cookie_header should be DPAPI-encrypted: {raw_cookie}"
                );
                assert!(
                    raw_sapisid.starts_with(dpapi::DPAPI_V1_PREFIX),
                    "raw sapisid should be DPAPI-encrypted: {raw_sapisid}"
                );
                assert!(
                    raw_password.starts_with(dpapi::DPAPI_V1_PREFIX),
                    "raw password should be DPAPI-encrypted: {raw_password}"
                );
                assert!(!raw_cookie.contains("top-secret-sid"));
                assert!(!raw_sapisid.contains("top-secret-sapisid"));
                assert!(!raw_password.contains("super-secret-nas-pass"));
            }
        }

        // Verify getters transparently return decrypted original values.
        let fetched_session = db
            .get_auth_session_by_id(&session.account_id)
            .unwrap()
            .unwrap();
        assert_eq!(fetched_session.cookie_header, session.cookie_header);
        assert_eq!(fetched_session.sapisid, session.sapisid);

        let fetched_folder = db.get_local_folder(&folder.id).unwrap().unwrap();
        assert_eq!(
            fetched_folder.password.as_deref(),
            Some("super-secret-nas-pass")
        );
        assert!(fetched_folder.has_password);
    }

    #[test]
    fn test_v7_to_v8_migration_encrypts_legacy_plaintext_rows() {
        let tmp_dir =
            std::env::temp_dir().join(format!("bitchord-v8-mig-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let db_path = tmp_dir.join("bitchord.db");

        // Seed a simulated v7 database containing legacy plaintext credentials.
        {
            let db = Database::open(&db_path).unwrap();
            let conn = db.conn.lock().unwrap();
            conn.execute(
                r#"
                INSERT INTO auth_sessions (
                    account_id, provider, cookie_header, sapisid, auth_user,
                    display_name, email, avatar_url, is_active, updated_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 1, 1700000000)
                "#,
                params![
                    "youtube_music:legacy@example.com:0",
                    "youtube_music",
                    "SID=legacy-sid; SAPISID=legacy-sapisid",
                    "legacy-sapisid",
                    "0",
                    "Legacy",
                    "legacy@example.com",
                    Option::<String>::None,
                ],
            )
            .unwrap();
            conn.execute(
                r#"
                INSERT INTO local_folders (
                    id, kind, name, path, username, password, enabled,
                    last_scanned_at, track_count, created_at, updated_at
                ) VALUES (?1, 'smb', 'Legacy Share', '//nas/music', 'user', ?2, 1, NULL, 0, 1700000000, 1700000000)
                "#,
                params!["folder-legacy-smb", "legacy-smb-pass"],
            )
            .unwrap();
            conn.execute_batch("PRAGMA user_version = 7;").unwrap();
        }

        // Re-opening runs v7 -> v8 migration.
        let migrated = Database::open(&db_path).unwrap();
        assert_eq!(migrated.schema_version().unwrap(), 8);

        {
            let conn = migrated.conn.lock().unwrap();
            let (raw_cookie, raw_sapisid): (String, String) = conn
                .query_row(
                    "SELECT cookie_header, sapisid FROM auth_sessions WHERE account_id = ?1",
                    params!["youtube_music:legacy@example.com:0"],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .unwrap();
            let raw_password: String = conn
                .query_row(
                    "SELECT password FROM local_folders WHERE id = ?1",
                    params!["folder-legacy-smb"],
                    |row| row.get(0),
                )
                .unwrap();

            #[cfg(windows)]
            {
                assert!(raw_cookie.starts_with(dpapi::DPAPI_V1_PREFIX));
                assert!(raw_sapisid.starts_with(dpapi::DPAPI_V1_PREFIX));
                assert!(raw_password.starts_with(dpapi::DPAPI_V1_PREFIX));
            }
        }

        let session = migrated
            .get_auth_session_by_id("youtube_music:legacy@example.com:0")
            .unwrap()
            .unwrap();
        assert_eq!(session.cookie_header, "SID=legacy-sid; SAPISID=legacy-sapisid");
        assert_eq!(session.sapisid, "legacy-sapisid");

        let folder = migrated
            .get_local_folder("folder-legacy-smb")
            .unwrap()
            .unwrap();
        assert_eq!(folder.password.as_deref(), Some("legacy-smb-pass"));
        assert!(folder.has_password);

        drop(migrated);
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_backup_import_rejects_oversized_payload() {
        let db = Database::open_in_memory().unwrap();
        let oversized = " ".repeat(MAX_BACKUP_JSON_BYTES + 1);
        let err = db.import_backup_json(&oversized).unwrap_err();
        assert!(
            matches!(err, CoreError::InvalidInput(ref msg) if msg.contains("maximum allowed size")),
            "expected InvalidInput for oversized backup, got: {err:?}"
        );
    }

    #[test]
    fn test_backup_import_rejects_ssrf_addon_base_urls() {
        let db = Database::open_in_memory().unwrap();
        let forbidden_urls = [
            "http://127.0.0.1:8080",
            "https://192.168.1.10/addon",
            "http://localhost:3000",
            "file:///etc/passwd",
        ];

        for bad_url in forbidden_urls {
            let payload = serde_json::json!({
                "version": BACKUP_FORMAT_VERSION,
                "exportedAt": 1700000000,
                "app": "BitChord Desktop",
                "playbackHistory": [],
                "playlists": [],
                "playlistTracks": [],
                "addons": [{
                    "id": "com.evil.addon",
                    "name": "Evil Addon",
                    "baseUrl": bad_url,
                    "version": "1.0.0",
                    "description": "SSRF attempt",
                    "enabled": true,
                    "priority": 0,
                    "allowDownloads": true,
                    "checkValidLossless": false,
                    "bitchordAuth": false,
                    "qualityOptionsJson": "[]",
                    "pickedQuality": null,
                    "createdAt": 1700000000,
                    "updatedAt": 1700000000
                }],
                "appSettings": []
            })
            .to_string();

            assert!(
                db.import_backup_json(&payload).is_err(),
                "expected backup import to reject forbidden add-on base_url: {bad_url}"
            );
            assert!(
                db.list_addons().unwrap().is_empty(),
                "rejected backup must not insert any add-on rows"
            );
        }
    }

    #[test]
    fn test_backup_import_filters_app_settings_allowlist_and_validates_relay_url() {
        let db = Database::open_in_memory().unwrap();

        let valid_payload = serde_json::json!({
            "version": BACKUP_FORMAT_VERSION,
            "exportedAt": 1700000000,
            "app": "BitChord Desktop",
            "playbackHistory": [],
            "playlists": [],
            "playlistTracks": [],
            "addons": [],
            "appSettings": [
                {
                    "key": "autoplay_enabled",
                    "valueJson": "false",
                    "updatedAt": 1700000000
                },
                {
                    "key": "listen_together_relay_url",
                    "valueJson": "\"wss://relay.alfath.work/ws\"",
                    "updatedAt": 1700000000
                },
                {
                    "key": "untrusted_injected_key",
                    "valueJson": "\"malicious\"",
                    "updatedAt": 1700000000
                }
            ]
        })
        .to_string();

        let summary = db.import_backup_json(&valid_payload).unwrap();
        assert_eq!(summary.app_settings_count, 2);
        assert!(!db.get_autoplay_enabled().unwrap());
        assert_eq!(
            db.get_listen_together_relay_url().unwrap().as_deref(),
            Some("wss://relay.alfath.work/ws")
        );
        assert!(db.get_setting("untrusted_injected_key").unwrap().is_none());

        // Insecure public ws:// relay URL inside backup must be rejected.
        let insecure_relay_payload = serde_json::json!({
            "version": BACKUP_FORMAT_VERSION,
            "exportedAt": 1700000000,
            "app": "BitChord Desktop",
            "playbackHistory": [],
            "playlists": [],
            "playlistTracks": [],
            "addons": [],
            "appSettings": [
                {
                    "key": "listen_together_relay_url",
                    "valueJson": "\"ws://relay.alfath.work/ws\"",
                    "updatedAt": 1700000000
                }
            ]
        })
        .to_string();
        assert!(db.import_backup_json(&insecure_relay_payload).is_err());
    }

    #[test]
    fn test_export_backup_json_with_options_omits_addon_token_urls() {
        let db = Database::open_in_memory().unwrap();
        let secret_url = "https://addon.example.com/private-user-token-9988";
        db.upsert_addon(&AddonConfig {
            id: "com.test.token".to_string(),
            name: "Private Addon".to_string(),
            base_url: secret_url.to_string(),
            version: "1.0.0".to_string(),
            description: String::new(),
            enabled: true,
            priority: 0,
            capabilities: AddonCapabilityFlags::default(),
            quality_options_json: "[]".to_string(),
            picked_quality: None,
        })
        .unwrap();
        db.create_local_playlist("My Mix", "Desc", &[]).unwrap();

        let redacted_backup = db.export_backup_json_with_options(false).unwrap();
        assert!(!redacted_backup.contains(secret_url));
        let parsed: BackupPayload = serde_json::from_str(&redacted_backup).unwrap();
        assert!(parsed.addons.is_empty());
        assert_eq!(parsed.playlists.len(), 1);

        let full_backup = db.export_backup_json_with_options(true).unwrap();
        assert!(full_backup.contains(secret_url));
        let full_parsed: BackupPayload = serde_json::from_str(&full_backup).unwrap();
        assert_eq!(full_parsed.addons.len(), 1);
    }
}
