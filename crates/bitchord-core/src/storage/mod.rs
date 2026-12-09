use std::path::Path;
use std::sync::Mutex;

use chrono::Utc;
use rusqlite::{params, Connection};

use crate::error::CoreResult;
use crate::models::{AddonCapabilityFlags, AddonConfig};

const CURRENT_SCHEMA_VERSION: i32 = 1;

/// Thread-safe SQLite persistence layer backed by `rusqlite` (`bundled`).
pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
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
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        if enable_wal {
            conn.execute_batch("PRAGMA journal_mode = WAL;")?;
        }

        let version: i32 = conn.query_row("PRAGMA user_version;", [], |row| row.get(0))?;
        if version < CURRENT_SCHEMA_VERSION {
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
        Ok(())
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
        let rows = stmt.query_map([], |row| {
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
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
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

    /// Removes an add-on by ID.
    pub fn remove_addon(&self, addon_id: &str) -> CoreResult<bool> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let deleted = conn.execute("DELETE FROM addons WHERE id = ?1", params![addon_id])?;
        Ok(deleted > 0)
    }
}
