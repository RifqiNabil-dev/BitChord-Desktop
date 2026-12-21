use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::RwLock;

use serde::Serialize;

use bitchord_core::models::Track;
use bitchord_core::{CoreError, PlayerEngine};

/// Favorite status for a single track.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteStatusPayload {
    pub video_id: String,
    pub liked: bool,
    pub signed_in: bool,
}

/// Broadcast payload emitted whenever a track's liked/favorite status changes.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteChangedPayload {
    pub video_id: String,
    pub liked: bool,
    pub signed_in: bool,
    pub track: Option<Track>,
}

/// Full local favorites resync payload pushed to windows after wake or local update.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FavoritesResyncPayload {
    pub signed_in: bool,
    pub local_favorites: Vec<Track>,
}

/// Synchronizes liked/favorite track state across the Main Window, Miniplayer,
/// and Windows Taskbar Thumbnail Toolbar without modifying `bitchord-core`.
pub struct FavoriteTracker {
    remote_liked_ids: RwLock<HashSet<String>>,
    local_favorites: RwLock<Vec<Track>>,
    local_storage_path: Option<PathBuf>,
}

impl FavoriteTracker {
    pub fn new(local_storage_path: Option<PathBuf>) -> Self {
        let initial_local = local_storage_path
            .as_ref()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|raw| serde_json::from_str::<Vec<Track>>(&raw).ok())
            .unwrap_or_default();

        Self {
            remote_liked_ids: RwLock::new(HashSet::new()),
            local_favorites: RwLock::new(initial_local),
            local_storage_path,
        }
    }

    /// Returns `true` when favorite state for `video_id` is backed by YouTube Music's remote Likes.
    pub fn uses_remote_likes(engine: &PlayerEngine, video_id: &str) -> bool {
        engine.innertube.has_auth() && !video_id.starts_with("local:")
    }

    /// Returns whether `video_id` is currently liked/favorited in the active mode.
    pub fn is_liked(&self, engine: &PlayerEngine, video_id: &str) -> bool {
        if Self::uses_remote_likes(engine, video_id) {
            self.remote_liked_ids
                .read()
                .map(|set| set.contains(video_id))
                .unwrap_or(false)
        } else {
            self.local_favorites
                .read()
                .map(|list| list.iter().any(|t| t.video_id == video_id))
                .unwrap_or(false)
        }
    }

    pub fn set_remote_liked_tracks(&self, tracks: &[Track]) {
        if let Ok(mut set) = self.remote_liked_ids.write() {
            set.clear();
            for track in tracks {
                set.insert(track.video_id.clone());
            }
        }
    }

    pub fn clear_remote_liked(&self) {
        if let Ok(mut set) = self.remote_liked_ids.write() {
            set.clear();
        }
    }

    pub fn mark_remote_liked(&self, video_id: &str, liked: bool) {
        if let Ok(mut set) = self.remote_liked_ids.write() {
            if liked {
                set.insert(video_id.to_string());
            } else {
                set.remove(video_id);
            }
        }
    }

    pub fn local_favorites(&self) -> Vec<Track> {
        self.local_favorites
            .read()
            .map(|list| list.clone())
            .unwrap_or_default()
    }

    /// Synchronizes local favorites on startup: if `incoming` is empty while persisted local
    /// favorites already exist on disk, keeps the persisted list; otherwise updates and saves.
    pub fn sync_local_favorites(&self, incoming: Vec<Track>) -> Vec<Track> {
        let saved = {
            let mut list = self
                .local_favorites
                .write()
                .expect("local_favorites lock poisoned");
            if incoming.is_empty() && !list.is_empty() {
                return list.clone();
            }
            *list = incoming;
            list.clone()
        };
        self.persist_local(&saved);
        saved
    }

    /// Explicitly replaces the local favorites list (including clearing to empty) and persists it.
    pub fn replace_local_favorites(&self, tracks: Vec<Track>) -> Vec<Track> {
        let saved = {
            let mut list = self
                .local_favorites
                .write()
                .expect("local_favorites lock poisoned");
            *list = tracks;
            list.clone()
        };
        self.persist_local(&saved);
        saved
    }

    /// Toggles liked/favorite status for `track`, routing to YouTube Music when signed in
    /// (for non-local tracks) or persisting to local favorites when signed out.
    pub async fn toggle_track(
        &self,
        engine: &PlayerEngine,
        track: Track,
    ) -> Result<FavoriteChangedPayload, CoreError> {
        let video_id = track.video_id.trim().to_string();
        if video_id.is_empty() {
            return Err(CoreError::InvalidInput("Track video_id is empty".to_string()));
        }

        if Self::uses_remote_likes(engine, &video_id) {
            let next_liked = !self.is_liked(engine, &video_id);
            self.mark_remote_liked(&video_id, next_liked);
            if let Err(err) = engine.set_track_liked(&video_id, next_liked).await {
                self.mark_remote_liked(&video_id, !next_liked);
                return Err(err);
            }
            Ok(FavoriteChangedPayload {
                video_id,
                liked: next_liked,
                signed_in: true,
                track: Some(track),
            })
        } else {
            let (next_liked, snapshot) = {
                let mut list = self
                    .local_favorites
                    .write()
                    .expect("local_favorites lock poisoned");
                let exists = list.iter().any(|t| t.video_id == video_id);
                if exists {
                    list.retain(|t| t.video_id != video_id);
                    (false, list.clone())
                } else {
                    list.insert(0, track.clone());
                    (true, list.clone())
                }
            };
            self.persist_local(&snapshot);
            Ok(FavoriteChangedPayload {
                video_id,
                liked: next_liked,
                signed_in: false,
                track: Some(track),
            })
        }
    }

    fn persist_local(&self, tracks: &[Track]) {
        let Some(path) = self.local_storage_path.as_ref() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        match serde_json::to_string(tracks) {
            Ok(json) => {
                if let Err(err) = std::fs::write(path, json) {
                    tracing::warn!(%err, path = %path.display(), "Failed to persist local_favorites.json");
                }
            }
            Err(err) => {
                tracing::warn!(%err, "Failed to serialize local favorites");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bitchord_core::models::QueueTier;

    fn sample_track(id: &str, title: &str) -> Track {
        Track {
            video_id: id.to_string(),
            title: title.to_string(),
            artist: "Daft Punk".to_string(),
            artists: Vec::new(),
            album_id: None,
            album_name: Some("Discovery".to_string()),
            duration_ms: Some(240_000),
            thumbnail_url: None,
            is_video: false,
            is_explicit: None,
            queue_tier: QueueTier::Context,
            queue_entry_id: None,
            playback_source: None,
        }
    }

    #[tokio::test]
    async fn local_favorite_toggle_and_persistence_round_trip() {
        let temp_path = std::env::temp_dir().join(format!(
            "bitchord_favorites_test_{}.json",
            uuid::Uuid::new_v4()
        ));
        let engine = PlayerEngine::new_in_memory().expect("in-memory engine");
        let tracker = FavoriteTracker::new(Some(temp_path.clone()));
        let t1 = sample_track("vid_1", "Aerodynamic");

        assert!(!tracker.is_liked(&engine, "vid_1"));

        let added = tracker.toggle_track(&engine, t1.clone()).await.unwrap();
        assert!(added.liked);
        assert!(!added.signed_in);
        assert!(tracker.is_liked(&engine, "vid_1"));

        // Reload from disk to verify persistence round-trip.
        let reloaded = FavoriteTracker::new(Some(temp_path.clone()));
        assert!(reloaded.is_liked(&engine, "vid_1"));
        assert_eq!(reloaded.local_favorites().len(), 1);

        // Toggle again removes it and persists empty list.
        let removed = reloaded.toggle_track(&engine, t1).await.unwrap();
        assert!(!removed.liked);
        assert!(!reloaded.is_liked(&engine, "vid_1"));
        assert!(reloaded.local_favorites().is_empty());

        let _ = std::fs::remove_file(&temp_path);
    }

    #[test]
    fn remote_like_tracking_updates_independently() {
        let tracker = FavoriteTracker::new(None);
        tracker.mark_remote_liked("abc123", true);
        assert!(tracker.remote_liked_ids.read().unwrap().contains("abc123"));
        tracker.mark_remote_liked("abc123", false);
        assert!(!tracker.remote_liked_ids.read().unwrap().contains("abc123"));
    }
}
