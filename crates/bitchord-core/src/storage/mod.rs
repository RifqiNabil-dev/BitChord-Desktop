use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::error::CoreResult;
use crate::models::{
    AddonCapabilityFlags, AddonConfig, AddonResolutionMode, DiscordRpcSettings, LyricDocument,
    LyricSyncType, StoredAuthSession,
};

const CURRENT_SCHEMA_VERSION: i32 = 3;
pub const SETTING_ADDON_RESOLUTION_MODE: &str = "addon_resolution_mode";
pub const SETTING_DISCORD_RPC_ENABLED: &str = "discord_rpc_enabled";
pub const SETTING_DISCORD_SHOW_LOSSLESS_BADGE: &str = "discord_show_lossless_badge";
pub const SETTING_DISCORD_CLEAR_ON_PAUSE: &str = "discord_clear_on_pause";
pub const SETTING_DISCORD_CLIENT_ID: &str = "discord_client_id";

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
        let conn = self.conn.lock().expect("database mutex poisoned");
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
        if version < CURRENT_SCHEMA_VERSION {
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

    fn map_auth_session_row(row: &Row<'_>) -> rusqlite::Result<StoredAuthSession> {
        Ok(StoredAuthSession {
            account_id: row.get(0)?,
            provider: row.get(1)?,
            cookie_header: row.get(2)?,
            sapisid: row.get(3)?,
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
                session.cookie_header,
                session.sapisid,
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
}
