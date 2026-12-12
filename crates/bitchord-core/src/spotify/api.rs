use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, ORIGIN, REFERER, USER_AGENT};
use reqwest::StatusCode;
use serde_json::{json, Value};

use crate::error::{CoreError, CoreResult};
use crate::innertube::WEB_USER_AGENT;
use crate::models::{SpotifyPlaylist, SpotifyTrack, SpotifyUserProfile};
use crate::spotify::auth::{SpotifyAuthClient, SpotifyAuthTokens, SPOTIFY_OPEN_ORIGIN};

pub const SPOTIFY_WEB_API_BASE: &str = "https://api.spotify.com/v1";
pub const SPOTIFY_PATHFINDER_GQL_URL: &str = "https://api-partner.spotify.com/pathfinder/v2/query";

pub const SPOTIFY_LIKED_ID: &str = "liked";
pub const SPOTIFY_LIKED_REMOTE_ID: &str = "spotify:liked";
pub const SPOTIFY_PLAYLIST_REMOTE_PREFIX: &str = "spotify:playlist:";
pub const SPOTIFY_LIKED_COVER_URL: &str = "https://misc.scdn.co/liked-songs/liked-songs-640.png";

const PATHFINDER_LIBRARY_HASH: &str =
    "973e511ca44261fda7eebac8b653155e7caee3675abb4fb110cc1b8c78b091c3";
const PATHFINDER_PLAYLIST_HASH: &str =
    "346811f856fb0b7e4f6c59f8ebea78dd081c6e2fb01b77c954b26259d5fc6763";
const PATHFINDER_LIKED_HASH: &str =
    "087278b20b743578a6262c2b0b4bcd20d879c503cc359a2285baf083ef944240";

const MAX_PAGINATION_PAGES: usize = 200;

/// Normalizes a Spotify playlist identifier (stripping `spotify:playlist:` prefix, or returning `"liked"`).
pub fn normalize_spotify_playlist_id(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case(SPOTIFY_LIKED_ID)
        || trimmed.eq_ignore_ascii_case(SPOTIFY_LIKED_REMOTE_ID)
    {
        return SPOTIFY_LIKED_ID.to_string();
    }
    if let Some(stripped) = trimmed.strip_prefix(SPOTIFY_PLAYLIST_REMOTE_PREFIX) {
        return stripped.trim().to_string();
    }
    trimmed.to_string()
}

/// Builds the canonical SQLite `playlists.remote_browse_id` (`"spotify:liked"` or `"spotify:playlist:<id>"`).
pub fn remote_browse_id_for_spotify_playlist(spotify_playlist_id: &str) -> String {
    let normalized = normalize_spotify_playlist_id(spotify_playlist_id);
    if normalized == SPOTIFY_LIKED_ID {
        SPOTIFY_LIKED_REMOTE_ID.to_string()
    } else {
        format!("{SPOTIFY_PLAYLIST_REMOTE_PREFIX}{normalized}")
    }
}

/// Picks the widest image URL from a standard Spotify Web API `images` array.
fn pick_largest_web_image(images: Option<&Value>) -> Option<String> {
    let arr = images?.as_array()?;
    let mut best: Option<(i64, String)> = None;
    for entry in arr {
        let Some(url) = entry
            .get("url")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let width = entry.get("width").and_then(Value::as_i64).unwrap_or(0);
        if best.as_ref().is_none_or(|(best_w, _)| width > *best_w) {
            best = Some((width, url.to_string()));
        }
    }
    best.map(|(_, url)| url)
}

/// Picks the widest image URL from a Pathfinder GraphQL `images.items[0].sources[]` object.
fn pick_largest_pathfinder_image(images: Option<&Value>) -> Option<String> {
    let sources = images?
        .get("items")?
        .as_array()?
        .first()?
        .get("sources")?
        .as_array()?;
    let mut best: Option<(i64, String)> = None;
    for src in sources {
        let Some(url) = src
            .get("url")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let width = src.get("width").and_then(Value::as_i64).unwrap_or(0);
        if best.as_ref().is_none_or(|(best_w, _)| width >= *best_w) {
            best = Some((width, url.to_string()));
        }
    }
    best.map(|(_, url)| url)
}

/// Parses `GET https://api.spotify.com/v1/me` into `SpotifyUserProfile`.
pub fn parse_user_profile_json(val: &Value) -> CoreResult<SpotifyUserProfile> {
    let obj = val.as_object().ok_or_else(|| {
        CoreError::Spotify("Spotify /v1/me response was not a JSON object".to_string())
    })?;

    let id = obj
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let display_name = obj
        .get("display_name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or_else(|| id.clone());
    let email = obj
        .get("email")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let avatar_url = pick_largest_web_image(obj.get("images"));

    Ok(SpotifyUserProfile {
        id,
        display_name,
        email,
        avatar_url,
    })
}

/// Parses one page of `GET https://api.spotify.com/v1/me/playlists`.
/// Returns `(playlists, total_count, raw_item_count, has_next)`.
pub fn parse_web_api_playlists_page(
    val: &Value,
) -> CoreResult<(Vec<SpotifyPlaylist>, usize, usize, bool)> {
    let items_arr = val
        .get("items")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            CoreError::Spotify("Spotify playlists response missing items array".to_string())
        })?;
    let total = val
        .get("total")
        .and_then(Value::as_u64)
        .map(|v| v as usize)
        .unwrap_or(items_arr.len());
    let has_next = val
        .get("next")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty());

    let mut playlists = Vec::with_capacity(items_arr.len());
    for item in items_arr {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let Some(id) = obj
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let name = obj
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Untitled Playlist")
            .to_string();
        let description = obj
            .get("description")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default()
            .to_string();
        let owner = obj
            .get("owner")
            .and_then(Value::as_object)
            .and_then(|o| o.get("display_name").or_else(|| o.get("id")))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let image_url = pick_largest_web_image(obj.get("images"));
        let track_count = obj
            .get("tracks")
            .and_then(Value::as_object)
            .and_then(|t| t.get("total"))
            .and_then(Value::as_u64)
            .map(|v| v as usize);

        playlists.push(SpotifyPlaylist {
            id: id.to_string(),
            remote_browse_id: remote_browse_id_for_spotify_playlist(id),
            name,
            description,
            owner,
            image_url,
            track_count,
            is_liked_songs: false,
            synced_local_playlist_id: None,
            synced_track_count: None,
            last_synced_at: None,
        });
    }

    Ok((playlists, total, items_arr.len(), has_next))
}

/// Parses one page of `GET /v1/playlists/{id}/tracks` or `GET /v1/me/tracks`.
/// Returns `(tracks, total_count, raw_item_count, has_next)`.
pub fn parse_web_api_tracks_page(
    val: &Value,
) -> CoreResult<(Vec<SpotifyTrack>, usize, usize, bool)> {
    let items_arr = val
        .get("items")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            CoreError::Spotify("Spotify tracks response missing items array".to_string())
        })?;
    let total = val
        .get("total")
        .and_then(Value::as_u64)
        .map(|v| v as usize)
        .unwrap_or(items_arr.len());
    let has_next = val
        .get("next")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty());

    let mut tracks = Vec::with_capacity(items_arr.len());
    for entry in items_arr {
        if entry
            .get("is_local")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            continue;
        }
        let Some(track_obj) = entry.get("track").and_then(Value::as_object) else {
            continue;
        };
        if track_obj
            .get("is_local")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            continue;
        }
        if let Some(track_type) = track_obj.get("type").and_then(Value::as_str) {
            if track_type != "track" {
                continue;
            }
        }
        let title = track_obj
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default()
            .to_string();
        if title.is_empty() {
            continue;
        }
        let id = track_obj
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .or_else(|| {
                track_obj
                    .get("uri")
                    .and_then(Value::as_str)
                    .and_then(|u| u.rsplit(':').next())
                    .map(ToString::to_string)
            })
            .unwrap_or_else(|| format!("sp_{}", tracks.len()));

        let artists: Vec<String> = track_obj
            .get("artists")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|a| {
                        a.get("name")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(ToString::to_string)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let artist = artists.join(", ");

        let album_obj = track_obj.get("album").and_then(Value::as_object);
        let album = album_obj
            .and_then(|a| a.get("name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let thumbnail_url = album_obj.and_then(|a| pick_largest_web_image(a.get("images")));
        let duration_ms = track_obj
            .get("duration_ms")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let isrc = track_obj
            .get("external_ids")
            .and_then(Value::as_object)
            .and_then(|e| e.get("isrc"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let is_explicit = track_obj.get("explicit").and_then(Value::as_bool);

        tracks.push(SpotifyTrack {
            id,
            title,
            artist,
            artists,
            album,
            duration_ms,
            isrc,
            thumbnail_url,
            is_explicit,
        });
    }

    Ok((tracks, total, items_arr.len(), has_next))
}

/// Parses one page of Spotify Pathfinder GraphQL `libraryV3` (fallback when Web API is gated).
pub fn parse_pathfinder_playlists_page(
    val: &Value,
) -> CoreResult<(Vec<SpotifyPlaylist>, usize, usize)> {
    let library = val
        .pointer("/data/me/libraryV3")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            CoreError::Spotify("Spotify Pathfinder libraryV3 response was empty".to_string())
        })?;
    let raw_items = library
        .get("items")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let total = library
        .get("totalCount")
        .and_then(Value::as_u64)
        .map(|v| v as usize)
        .unwrap_or(raw_items.len());

    let mut playlists = Vec::new();
    for entry in raw_items {
        let Some(wrapper) = entry.get("item").and_then(Value::as_object) else {
            continue;
        };
        let type_name = wrapper
            .get("__typename")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if !type_name.to_ascii_lowercase().contains("playlist") {
            continue;
        }
        let Some(data) = wrapper.get("data").filter(|v| v.is_object()) else {
            continue;
        };
        if data.get("__typename").and_then(Value::as_str) != Some("Playlist") {
            continue;
        }
        let Some(uri) = wrapper.get("_uri").and_then(Value::as_str) else {
            continue;
        };
        let id = uri.rsplit(':').next().unwrap_or_default().trim();
        let name = data
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default();
        if id.is_empty() || name.is_empty() {
            continue;
        }
        let owner = data
            .pointer("/ownerV2/data/name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let description = data
            .get("description")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default()
            .to_string();
        let image_url = pick_largest_pathfinder_image(data.get("images"));

        playlists.push(SpotifyPlaylist {
            id: id.to_string(),
            remote_browse_id: remote_browse_id_for_spotify_playlist(id),
            name: name.to_string(),
            description,
            owner,
            image_url,
            track_count: None,
            is_liked_songs: false,
            synced_local_playlist_id: None,
            synced_track_count: None,
            last_synced_at: None,
        });
    }

    Ok((playlists, total, raw_items.len()))
}

/// Parses one page of Spotify Pathfinder GraphQL `fetchPlaylist`.
pub fn parse_pathfinder_tracks_page(val: &Value) -> CoreResult<(Vec<SpotifyTrack>, usize, usize)> {
    let content = val
        .pointer("/data/playlistV2/content")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            CoreError::Spotify("Spotify Pathfinder fetchPlaylist response was empty".to_string())
        })?;
    let raw_items = content
        .get("items")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let total = content
        .get("totalCount")
        .and_then(Value::as_u64)
        .map(|v| v as usize)
        .unwrap_or(raw_items.len());

    let mut tracks = Vec::new();
    for entry in raw_items {
        let Some(data) = entry.pointer("/itemV2/data").filter(|v| v.is_object()) else {
            continue;
        };
        let title = data
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default()
            .to_string();
        if title.is_empty() {
            continue;
        }
        let Some(uri) = data
            .get("uri")
            .or_else(|| data.get("_uri"))
            .and_then(Value::as_str)
        else {
            continue;
        };
        let id = uri.rsplit(':').next().unwrap_or_default().to_string();
        let artists: Vec<String> = data
            .pointer("/artists/items")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|a| {
                        a.pointer("/profile/name")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(ToString::to_string)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let artist = artists.join(", ");
        let album_val = data.get("albumOfTrack").filter(|v| v.is_object());
        let album = album_val
            .and_then(|a| a.get("name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let thumbnail_url = album_val
            .and_then(|a| a.pointer("/coverArt/sources"))
            .and_then(Value::as_array)
            .and_then(|sources| {
                sources
                    .iter()
                    .filter_map(|s| s.get("url").and_then(Value::as_str))
                    .next_back()
                    .map(ToString::to_string)
            });
        let duration_ms = data
            .pointer("/duration/totalMilliseconds")
            .or_else(|| data.pointer("/trackDuration/totalMilliseconds"))
            .and_then(Value::as_u64)
            .unwrap_or(0);

        tracks.push(SpotifyTrack {
            id,
            title,
            artist,
            artists,
            album,
            duration_ms,
            isrc: None,
            thumbnail_url,
            is_explicit: None,
        });
    }

    Ok((tracks, total, raw_items.len()))
}

/// Parses one page of Spotify Pathfinder GraphQL `fetchLibraryTracks` (Liked Songs).
pub fn parse_pathfinder_liked_page(val: &Value) -> CoreResult<(Vec<SpotifyTrack>, usize, usize)> {
    let tracks_obj = val
        .pointer("/data/me/library/tracks")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            CoreError::Spotify(
                "Spotify Pathfinder fetchLibraryTracks response was empty".to_string(),
            )
        })?;
    let raw_items = tracks_obj
        .get("items")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let total = tracks_obj
        .get("totalCount")
        .and_then(Value::as_u64)
        .map(|v| v as usize)
        .unwrap_or(raw_items.len());

    let mut tracks = Vec::new();
    for entry in raw_items {
        let Some(wrapper) = entry.get("track").filter(|v| v.is_object()) else {
            continue;
        };
        let Some(data) = wrapper.get("data").filter(|v| v.is_object()) else {
            continue;
        };
        let title = data
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default()
            .to_string();
        if title.is_empty() {
            continue;
        }
        let Some(uri) = wrapper
            .get("_uri")
            .or_else(|| data.get("uri"))
            .and_then(Value::as_str)
        else {
            continue;
        };
        let id = uri.rsplit(':').next().unwrap_or_default().to_string();
        let artists: Vec<String> = data
            .pointer("/artists/items")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|a| {
                        a.pointer("/profile/name")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(ToString::to_string)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let artist = artists.join(", ");
        let album_val = data.get("albumOfTrack").filter(|v| v.is_object());
        let album = album_val
            .and_then(|a| a.get("name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let thumbnail_url = album_val
            .and_then(|a| a.pointer("/coverArt/sources"))
            .and_then(Value::as_array)
            .and_then(|sources| {
                sources
                    .iter()
                    .filter_map(|s| s.get("url").and_then(Value::as_str))
                    .next_back()
                    .map(ToString::to_string)
            });
        let duration_ms = data
            .pointer("/trackDuration/totalMilliseconds")
            .or_else(|| data.pointer("/duration/totalMilliseconds"))
            .and_then(Value::as_u64)
            .unwrap_or(0);

        tracks.push(SpotifyTrack {
            id,
            title,
            artist,
            artists,
            album,
            duration_ms,
            isrc: None,
            thumbnail_url,
            is_explicit: None,
        });
    }

    Ok((tracks, total, raw_items.len()))
}

/// Pure-Rust Spotify client for authenticated profile, playlist listing, and track fetching.
#[derive(Clone)]
pub struct SpotifyClient {
    auth: SpotifyAuthClient,
}

impl SpotifyClient {
    pub fn new() -> CoreResult<Self> {
        Ok(Self {
            auth: SpotifyAuthClient::new()?,
        })
    }

    pub fn set_sp_dc(&self, sp_dc: Option<String>) {
        self.auth.set_sp_dc(sp_dc);
    }

    pub fn sp_dc(&self) -> Option<String> {
        self.auth.sp_dc()
    }

    pub fn has_auth(&self) -> bool {
        self.auth.has_sp_dc()
    }

    pub fn invalidate_tokens(&self) {
        self.auth.invalidate();
    }

    /// Exchanges `sp_dc` to verify session validity and warm token caches.
    pub async fn verify_tokens(&self) -> CoreResult<SpotifyAuthTokens> {
        self.auth.get_tokens().await
    }

    async fn web_api_get(&self, path: &str, query: &[(&str, String)]) -> CoreResult<Value> {
        let mut attempt = 0;
        loop {
            let tokens = self.auth.get_tokens().await?;
            let url = if path.starts_with("http://") || path.starts_with("https://") {
                path.to_string()
            } else {
                format!("{SPOTIFY_WEB_API_BASE}/{path}")
            };

            let mut req = self
                .auth
                .http()
                .get(&url)
                .query(query)
                .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
                .header(ACCEPT, "application/json")
                .header("app-platform", "WebPlayer")
                .header(ORIGIN, SPOTIFY_OPEN_ORIGIN)
                .header(REFERER, format!("{SPOTIFY_OPEN_ORIGIN}/"))
                .header(USER_AGENT, WEB_USER_AGENT);

            if let Some(ct) = tokens.client_token.as_deref() {
                req = req.header("Client-Token", ct);
            }

            let resp = req.send().await?;
            if resp.status() == StatusCode::UNAUTHORIZED && attempt == 0 {
                attempt += 1;
                self.auth.invalidate();
                continue;
            }
            if !resp.status().is_success() {
                return Err(CoreError::Spotify(format!(
                    "Spotify Web API GET {path} returned HTTP {}",
                    resp.status()
                )));
            }
            let val: Value = resp.json().await?;
            return Ok(val);
        }
    }

    async fn pathfinder_gql(
        &self,
        operation_name: &str,
        sha256_hash: &str,
        variables: Value,
    ) -> CoreResult<Value> {
        let mut attempt = 0;
        loop {
            let tokens = self.auth.get_tokens().await?;
            let body = json!({
                "variables": variables,
                "operationName": operation_name,
                "extensions": {
                    "persistedQuery": {
                        "version": 1,
                        "sha256Hash": sha256_hash
                    }
                }
            });

            let mut req = self
                .auth
                .http()
                .post(SPOTIFY_PATHFINDER_GQL_URL)
                .header(AUTHORIZATION, format!("Bearer {}", tokens.access_token))
                .header(CONTENT_TYPE, "application/json; charset=utf-8")
                .header(ACCEPT, "application/json")
                .header("app-platform", "WebPlayer")
                .header(ORIGIN, SPOTIFY_OPEN_ORIGIN)
                .header(REFERER, format!("{SPOTIFY_OPEN_ORIGIN}/"))
                .header(USER_AGENT, WEB_USER_AGENT)
                .json(&body);

            if let Some(ct) = tokens.client_token.as_deref() {
                req = req.header("Client-Token", ct);
            }

            let resp = req.send().await?;
            if resp.status() == StatusCode::UNAUTHORIZED && attempt == 0 {
                attempt += 1;
                self.auth.invalidate();
                continue;
            }
            if !resp.status().is_success() {
                return Err(CoreError::Spotify(format!(
                    "Spotify Pathfinder {operation_name} returned HTTP {}",
                    resp.status()
                )));
            }
            let root: Value = resp.json().await?;
            if let Some(msg) = root
                .pointer("/errors/0/message")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
            {
                return Err(CoreError::Spotify(format!(
                    "Spotify Pathfinder {operation_name} error: {msg}"
                )));
            }
            return Ok(root);
        }
    }

    /// Fetches the signed-in Spotify user's profile (`display_name`, `email`, `avatar_url`).
    pub async fn fetch_user_profile(&self) -> CoreResult<SpotifyUserProfile> {
        let raw = self.web_api_get("me", &[]).await?;
        parse_user_profile_json(&raw)
    }

    /// Fetches all playlists in the signed-in user's Spotify library with full pagination,
    /// always offering Liked Songs first.
    pub async fn fetch_playlists(&self) -> CoreResult<Vec<SpotifyPlaylist>> {
        let mut liked_total: Option<usize> = None;

        // Primary path: Spotify Web API `/v1/me/playlists` (50 per page, full pagination).
        let collected = match self.fetch_playlists_web_api().await {
            Ok(list) => {
                if let Ok(liked_meta) = self
                    .web_api_get("me/tracks", &[("limit", "1".to_string())])
                    .await
                {
                    liked_total = liked_meta
                        .get("total")
                        .and_then(Value::as_u64)
                        .map(|v| v as usize);
                }
                list
            }
            Err(web_err) => {
                tracing::debug!(
                    %web_err,
                    "Spotify Web API /v1/me/playlists failed; falling back to Pathfinder libraryV3"
                );
                self.fetch_playlists_pathfinder().await?
            }
        };

        let mut out = Vec::with_capacity(collected.len() + 1);
        out.push(SpotifyPlaylist {
            id: SPOTIFY_LIKED_ID.to_string(),
            remote_browse_id: SPOTIFY_LIKED_REMOTE_ID.to_string(),
            name: "Liked Songs".to_string(),
            description: "Spotify Liked Songs".to_string(),
            owner: None,
            image_url: Some(SPOTIFY_LIKED_COVER_URL.to_string()),
            track_count: liked_total,
            is_liked_songs: true,
            synced_local_playlist_id: None,
            synced_track_count: None,
            last_synced_at: None,
        });
        out.extend(collected);
        Ok(out)
    }

    async fn fetch_playlists_web_api(&self) -> CoreResult<Vec<SpotifyPlaylist>> {
        let mut all = Vec::new();
        let mut offset = 0usize;
        for _ in 0..MAX_PAGINATION_PAGES {
            let raw = self
                .web_api_get(
                    "me/playlists",
                    &[("limit", "50".to_string()), ("offset", offset.to_string())],
                )
                .await?;
            let (items, total, raw_count, has_next) = parse_web_api_playlists_page(&raw)?;
            all.extend(items);
            offset += raw_count;
            if raw_count == 0 || (!has_next && offset >= total) || offset >= total {
                break;
            }
        }
        Ok(all)
    }

    async fn fetch_playlists_pathfinder(&self) -> CoreResult<Vec<SpotifyPlaylist>> {
        let mut all = Vec::new();
        let mut offset = 0usize;
        for _ in 0..MAX_PAGINATION_PAGES {
            let variables = json!({
                "filters": ["Playlists"],
                "order": Value::Null,
                "textFilter": "",
                "features": ["LIKED_SONGS", "YOUR_EPISODES_V2", "PRERELEASES", "EVENTS"],
                "limit": 50,
                "offset": offset,
                "flatten": true,
                "expandedFolders": [],
                "folderUri": Value::Null,
                "includeFoldersWhenFlattening": false,
            });
            let raw = self
                .pathfinder_gql("libraryV3", PATHFINDER_LIBRARY_HASH, variables)
                .await?;
            let (items, total, raw_count) = parse_pathfinder_playlists_page(&raw)?;
            all.extend(items);
            offset += raw_count;
            if raw_count == 0 || offset >= total {
                break;
            }
        }
        Ok(all)
    }

    /// Fetches playlist header metadata (name, description, cover art) for a Spotify playlist ID.
    pub async fn fetch_playlist_metadata(
        &self,
        spotify_playlist_id: &str,
    ) -> CoreResult<SpotifyPlaylist> {
        let id = normalize_spotify_playlist_id(spotify_playlist_id);
        if id == SPOTIFY_LIKED_ID {
            return Ok(SpotifyPlaylist {
                id: SPOTIFY_LIKED_ID.to_string(),
                remote_browse_id: SPOTIFY_LIKED_REMOTE_ID.to_string(),
                name: "Liked Songs".to_string(),
                description: "Spotify Liked Songs".to_string(),
                owner: None,
                image_url: Some(SPOTIFY_LIKED_COVER_URL.to_string()),
                track_count: None,
                is_liked_songs: true,
                synced_local_playlist_id: None,
                synced_track_count: None,
                last_synced_at: None,
            });
        }

        if let Ok(raw) = self
            .web_api_get(
                &format!("playlists/{id}"),
                &[(
                    "fields",
                    "id,name,description,images,owner(display_name,id),tracks(total)".to_string(),
                )],
            )
            .await
        {
            let name = raw
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Spotify Playlist")
                .to_string();
            let description = raw
                .get("description")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or_default()
                .to_string();
            let owner = raw
                .get("owner")
                .and_then(Value::as_object)
                .and_then(|o| o.get("display_name").or_else(|| o.get("id")))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            let image_url = pick_largest_web_image(raw.get("images"));
            let track_count = raw
                .pointer("/tracks/total")
                .and_then(Value::as_u64)
                .map(|v| v as usize);

            return Ok(SpotifyPlaylist {
                id: id.clone(),
                remote_browse_id: remote_browse_id_for_spotify_playlist(&id),
                name,
                description,
                owner,
                image_url,
                track_count,
                is_liked_songs: false,
                synced_local_playlist_id: None,
                synced_track_count: None,
                last_synced_at: None,
            });
        }

        // Pathfinder fallback
        let variables = json!({
            "uri": format!("{SPOTIFY_PLAYLIST_REMOTE_PREFIX}{id}"),
            "offset": 0,
            "limit": 1,
            "enableWatchFeedEntrypoint": false,
        });
        let raw = self
            .pathfinder_gql("fetchPlaylist", PATHFINDER_PLAYLIST_HASH, variables)
            .await?;
        let pl = raw.pointer("/data/playlistV2").filter(|v| v.is_object());
        let name = pl
            .and_then(|o| o.get("name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Spotify Playlist")
            .to_string();
        let description = pl
            .and_then(|o| o.get("description"))
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default()
            .to_string();
        let owner = pl
            .and_then(|o| o.pointer("/ownerV2/data/name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let image_url = pick_largest_pathfinder_image(pl.and_then(|o| o.get("images")));
        let track_count = pl
            .and_then(|o| o.pointer("/content/totalCount"))
            .and_then(Value::as_u64)
            .map(|v| v as usize);

        Ok(SpotifyPlaylist {
            id: id.clone(),
            remote_browse_id: remote_browse_id_for_spotify_playlist(&id),
            name,
            description,
            owner,
            image_url,
            track_count,
            is_liked_songs: false,
            synced_local_playlist_id: None,
            synced_track_count: None,
            last_synced_at: None,
        })
    }

    /// Fetches every track in a Spotify playlist or Liked Songs collection (with full pagination).
    pub async fn fetch_playlist_tracks(
        &self,
        spotify_playlist_id: &str,
    ) -> CoreResult<Vec<SpotifyTrack>> {
        let id = normalize_spotify_playlist_id(spotify_playlist_id);
        if id.is_empty() {
            return Err(CoreError::InvalidInput(
                "spotify_playlist_id cannot be empty".to_string(),
            ));
        }
        if id == SPOTIFY_LIKED_ID {
            return self.fetch_liked_songs().await;
        }

        match self.fetch_playlist_tracks_web_api(&id).await {
            Ok(tracks) => Ok(tracks),
            Err(web_err) => {
                tracing::debug!(
                    %web_err,
                    playlist_id = %id,
                    "Spotify Web API playlist tracks failed; falling back to Pathfinder fetchPlaylist"
                );
                self.fetch_playlist_tracks_pathfinder(&id).await
            }
        }
    }

    async fn fetch_playlist_tracks_web_api(
        &self,
        playlist_id: &str,
    ) -> CoreResult<Vec<SpotifyTrack>> {
        let mut all = Vec::new();
        let mut offset = 0usize;
        let path = format!("playlists/{playlist_id}/tracks");
        for _ in 0..MAX_PAGINATION_PAGES {
            let raw = self
                .web_api_get(
                    &path,
                    &[
                        ("limit", "100".to_string()),
                        ("offset", offset.to_string()),
                        ("additional_types", "track".to_string()),
                    ],
                )
                .await?;
            let (items, total, raw_count, has_next) = parse_web_api_tracks_page(&raw)?;
            all.extend(items);
            offset += raw_count;
            if raw_count == 0 || (!has_next && offset >= total) || offset >= total {
                break;
            }
        }
        Ok(all)
    }

    async fn fetch_playlist_tracks_pathfinder(
        &self,
        playlist_id: &str,
    ) -> CoreResult<Vec<SpotifyTrack>> {
        let mut all = Vec::new();
        let mut offset = 0usize;
        let uri = format!("{SPOTIFY_PLAYLIST_REMOTE_PREFIX}{playlist_id}");
        for _ in 0..MAX_PAGINATION_PAGES {
            let variables = json!({
                "uri": uri,
                "offset": offset,
                "limit": 100,
                "enableWatchFeedEntrypoint": false,
            });
            let raw = self
                .pathfinder_gql("fetchPlaylist", PATHFINDER_PLAYLIST_HASH, variables)
                .await?;
            let (items, total, raw_count) = parse_pathfinder_tracks_page(&raw)?;
            all.extend(items);
            offset += raw_count;
            if raw_count == 0 || offset >= total {
                break;
            }
        }
        Ok(all)
    }

    /// Fetches all Liked Songs for the signed-in Spotify user with full pagination.
    pub async fn fetch_liked_songs(&self) -> CoreResult<Vec<SpotifyTrack>> {
        match self.fetch_liked_songs_web_api().await {
            Ok(tracks) => Ok(tracks),
            Err(web_err) => {
                tracing::debug!(
                    %web_err,
                    "Spotify Web API /v1/me/tracks failed; falling back to Pathfinder fetchLibraryTracks"
                );
                self.fetch_liked_songs_pathfinder().await
            }
        }
    }

    async fn fetch_liked_songs_web_api(&self) -> CoreResult<Vec<SpotifyTrack>> {
        let mut all = Vec::new();
        let mut offset = 0usize;
        for _ in 0..MAX_PAGINATION_PAGES {
            let raw = self
                .web_api_get(
                    "me/tracks",
                    &[("limit", "50".to_string()), ("offset", offset.to_string())],
                )
                .await?;
            let (items, total, raw_count, has_next) = parse_web_api_tracks_page(&raw)?;
            all.extend(items);
            offset += raw_count;
            if raw_count == 0 || (!has_next && offset >= total) || offset >= total {
                break;
            }
        }
        Ok(all)
    }

    async fn fetch_liked_songs_pathfinder(&self) -> CoreResult<Vec<SpotifyTrack>> {
        let mut all = Vec::new();
        let mut offset = 0usize;
        for _ in 0..MAX_PAGINATION_PAGES {
            let variables = json!({
                "offset": offset,
                "limit": 100,
            });
            let raw = self
                .pathfinder_gql("fetchLibraryTracks", PATHFINDER_LIKED_HASH, variables)
                .await?;
            let (items, total, raw_count) = parse_pathfinder_liked_page(&raw)?;
            all.extend(items);
            offset += raw_count;
            if raw_count == 0 || offset >= total {
                break;
            }
        }
        Ok(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_remote_browse_id_normalization() {
        assert_eq!(remote_browse_id_for_spotify_playlist("liked"), "spotify:liked");
        assert_eq!(
            remote_browse_id_for_spotify_playlist("spotify:liked"),
            "spotify:liked"
        );
        assert_eq!(
            remote_browse_id_for_spotify_playlist("37i9dQZF1DXcBWIGoYBM5M"),
            "spotify:playlist:37i9dQZF1DXcBWIGoYBM5M"
        );
        assert_eq!(
            remote_browse_id_for_spotify_playlist("spotify:playlist:37i9dQZF1DXcBWIGoYBM5M"),
            "spotify:playlist:37i9dQZF1DXcBWIGoYBM5M"
        );
    }

    #[test]
    fn test_parse_user_profile_json() {
        let raw = json!({
            "id": "al_user_99",
            "display_name": "Alfatih",
            "email": "alfatih@example.com",
            "images": [
                { "url": "https://i.scdn.co/small.jpg", "width": 64, "height": 64 },
                { "url": "https://i.scdn.co/large.jpg", "width": 300, "height": 300 }
            ]
        });
        let profile = parse_user_profile_json(&raw).unwrap();
        assert_eq!(profile.id.as_deref(), Some("al_user_99"));
        assert_eq!(profile.display_name.as_deref(), Some("Alfatih"));
        assert_eq!(profile.email.as_deref(), Some("alfatih@example.com"));
        assert_eq!(
            profile.avatar_url.as_deref(),
            Some("https://i.scdn.co/large.jpg")
        );
    }

    #[test]
    fn test_parse_web_api_playlists_page_and_pagination_flags() {
        let raw = json!({
            "total": 75,
            "next": "https://api.spotify.com/v1/me/playlists?offset=50&limit=50",
            "items": [
                {
                    "id": "pl_abc123",
                    "name": "Late Night Drives",
                    "description": "Synthwave & chill",
                    "owner": { "display_name": "Alfatih", "id": "u1" },
                    "images": [
                        { "url": "https://i.scdn.co/pl64.jpg", "width": 64 },
                        { "url": "https://i.scdn.co/pl640.jpg", "width": 640 }
                    ],
                    "tracks": { "total": 42 }
                }
            ]
        });

        let (items, total, raw_count, has_next) = parse_web_api_playlists_page(&raw).unwrap();
        assert_eq!(total, 75);
        assert_eq!(raw_count, 1);
        assert!(has_next);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "pl_abc123");
        assert_eq!(items[0].remote_browse_id, "spotify:playlist:pl_abc123");
        assert_eq!(items[0].name, "Late Night Drives");
        assert_eq!(items[0].owner.as_deref(), Some("Alfatih"));
        assert_eq!(items[0].track_count, Some(42));
        assert_eq!(
            items[0].image_url.as_deref(),
            Some("https://i.scdn.co/pl640.jpg")
        );
    }

    #[test]
    fn test_parse_web_api_tracks_page_extracts_featured_artists_and_isrc() {
        let raw = json!({
            "total": 2,
            "next": null,
            "items": [
                {
                    "is_local": false,
                    "track": {
                        "id": "trk_1",
                        "type": "track",
                        "name": "Starboy",
                        "duration_ms": 230453,
                        "explicit": true,
                        "artists": [
                            { "name": "The Weeknd" },
                            { "name": "Daft Punk" }
                        ],
                        "album": {
                            "name": "Starboy",
                            "images": [
                                { "url": "https://i.scdn.co/sb640.jpg", "width": 640 }
                            ]
                        },
                        "external_ids": {
                            "isrc": "USUG11600976"
                        }
                    }
                },
                {
                    "is_local": true,
                    "track": {
                        "id": "local_skip",
                        "name": "Local Only File"
                    }
                }
            ]
        });

        let (tracks, total, raw_count, has_next) = parse_web_api_tracks_page(&raw).unwrap();
        assert_eq!(total, 2);
        assert_eq!(raw_count, 2);
        assert!(!has_next);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].title, "Starboy");
        assert_eq!(tracks[0].artist, "The Weeknd, Daft Punk");
        assert_eq!(tracks[0].artists, vec!["The Weeknd", "Daft Punk"]);
        assert_eq!(tracks[0].album.as_deref(), Some("Starboy"));
        assert_eq!(tracks[0].duration_ms, 230_453);
        assert_eq!(tracks[0].isrc.as_deref(), Some("USUG11600976"));
        assert_eq!(tracks[0].is_explicit, Some(true));
    }

    #[test]
    fn test_parse_pathfinder_playlists_and_tracks_fallback() {
        let pl_raw = json!({
            "data": {
                "me": {
                    "libraryV3": {
                        "totalCount": 1,
                        "items": [{
                            "item": {
                                "__typename": "PlaylistResponseWrapper",
                                "_uri": "spotify:playlist:pf123",
                                "data": {
                                    "__typename": "Playlist",
                                    "name": "Roadtrip",
                                    "ownerV2": { "data": { "name": "Alice" } },
                                    "images": { "items": [{ "sources": [{ "url": "https://i.scdn.co/r.jpg", "width": 300 }] }] }
                                }
                            }
                        }]
                    }
                }
            }
        });
        let (playlists, total, _) = parse_pathfinder_playlists_page(&pl_raw).unwrap();
        assert_eq!(total, 1);
        assert_eq!(playlists[0].id, "pf123");
        assert_eq!(playlists[0].remote_browse_id, "spotify:playlist:pf123");
        assert_eq!(playlists[0].name, "Roadtrip");
        assert_eq!(playlists[0].owner.as_deref(), Some("Alice"));
    }
}
