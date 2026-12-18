pub mod activity;
pub mod cipher;
pub mod parser;
pub mod stream;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use chrono::Utc;
use reqwest::header::{ACCEPT_LANGUAGE, AUTHORIZATION, COOKIE, ORIGIN, REFERER, USER_AGENT};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use crate::error::{CoreError, CoreResult};
use crate::models::Track;
use crate::storage::{Database, MOOD_COVER_CACHE_TTL_SECS};

pub use parser::{
    extract_first_category_thumbnail, normalize_category_thumbnail_url, parse_account_menu,
    parse_album_detail, parse_artist_detail, parse_browse_category, parse_explore_feed,
    parse_home_feed, parse_library_items, parse_library_tracks, parse_moods_and_genres,
    parse_search_catalog, parse_search_results, parse_search_suggestions, parse_watch_queue,
    AccountProfile, AlbumDetail, ArtistDetail, BrowseCategoryPage, CatalogItem, CatalogItemKind,
    CatalogShelf, HomeFeed, HomeShelf, MoodCategory, MoodCategoryGroup, SearchCatalogResult,
    SearchSuggestionQuery, SearchSuggestions, WatchQueue,
};
pub use stream::{
    compute_probe_range, has_any_audio_format, has_premium_audio_format, select_best_audio_format,
    PlayerClientKind, PremiumTierStatus, ResolvedInnerTubeStream, StreamResolver,
    WebRemixSolveRequest, WebRemixSolveResult, WebRemixSolver, AUTH_BOUNDARY_BYTES, EXCLUDE_TTL,
    PROBE_BYTES, UNPLAYABLE_TTL, URL_TTL,
};

/// YouTube Music InnerTube base URL.
pub const MUSIC_BASE: &str = "https://music.youtube.com/youtubei/v1";
/// YouTube Music origin used for `WEB_REMIX` headers and `SAPISIDHASH` signing.
pub const MUSIC_ORIGIN: &str = "https://music.youtube.com";
/// Standard `WEB_REMIX` InnerTube client name.
pub const WEB_REMIX_CLIENT_NAME: &str = "WEB_REMIX";
/// `X-YouTube-Client-Name` header ID for `WEB_REMIX`.
pub const WEB_REMIX_CLIENT_ID: &str = "67";
/// Fallback client version if live `music.youtube.com` shell scraping is skipped.
pub const WEB_REMIX_FALLBACK_VERSION: &str = "1.20250101.01.00";
/// Default Chrome desktop User-Agent matching `docs/INNERTUBE_ENDPOINTS.md`.
pub const WEB_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36";
/// Home feed browseId.
pub const BROWSE_HOME_ID: &str = "FEmusic_home";
/// Explore / New feed browseId.
pub const BROWSE_EXPLORE_ID: &str = "FEmusic_explore";
/// Moods & genres browseId.
pub const BROWSE_MOODS_AND_GENRES_ID: &str = "FEmusic_moods_and_genres";
/// Moods & genres single category browseId.
pub const BROWSE_MOODS_AND_GENRES_CATEGORY_ID: &str = "FEmusic_moods_and_genres_category";
/// Maximum number of concurrent InnerTube category browse requests when resolving covers.
pub const MOOD_COVER_MAX_CONCURRENT_REQUESTS: usize = 6;
/// Per-category timeout when resolving automatic cover artwork.
const MOOD_COVER_FETCH_TIMEOUT: Duration = Duration::from_secs(6);
/// Library liked songs browseId.
pub const BROWSE_LIKED_SONGS_ID: &str = "FEmusic_liked_videos";
/// Library user playlists browseId.
pub const BROWSE_LIKED_PLAYLISTS_ID: &str = "FEmusic_liked_playlists";
/// Library saved albums browseId.
pub const BROWSE_LIKED_ALBUMS_ID: &str = "FEmusic_liked_albums";
/// Library artists (from library songs) browseId.
pub const BROWSE_LIBRARY_ARTISTS_ID: &str = "FEmusic_library_corpus_track_artists";

/// Search filter scopes matching YouTube Music `SearchFilter` `params`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SearchFilter {
    All,
    Songs,
    Videos,
    Albums,
    Artists,
    Playlists,
    Library,
}

impl SearchFilter {
    /// Exact InnerTube `params` string verified from `reference/BitChord-android`.
    pub fn params(self) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::Songs => Some("EgWKAQIIAWoKEAkQChAFEAMQBA=="),
            Self::Videos => Some("EgWKAQIQAWoKEAkQChAFEAMQBA=="),
            Self::Albums => Some("EgWKAQIYAWoKEAkQChAFEAMQBA=="),
            Self::Artists => Some("EgWKAQIgAWoKEAkQChAFEAMQBA=="),
            Self::Playlists => Some("EgWKAQIoAWoKEAkQChAFEAMQBA=="),
            Self::Library => Some("agIYBA=="),
        }
    }

    pub fn requires_auth(self) -> bool {
        matches!(self, Self::Library)
    }
}

/// Optional authenticated session credentials for signed-in YouTube Music requests.
#[derive(Clone, Default)]
pub struct InnerTubeAuth {
    pub cookie: String,
    pub data_sync_id: Option<String>,
    pub page_id: Option<String>,
    pub auth_user: Option<String>,
}

impl std::fmt::Debug for InnerTubeAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let cookie = if self.cookie.is_empty() { "" } else { "[REDACTED]" };
        f.debug_struct("InnerTubeAuth")
            .field("cookie", &cookie)
            .field("data_sync_id", &self.data_sync_id)
            .field("page_id", &self.page_id)
            .field("auth_user", &self.auth_user)
            .finish()
    }
}

/// Computes `SAPISIDHASH <ts>_<sha1_hex("<ts> <sapisid> <origin>")>`.
pub fn compute_sapisid_hash(cookie_header: &str, origin: &str, timestamp_secs: i64) -> Option<String> {
    let sapisid = extract_sapisid(cookie_header)?;
    let input = format!("{timestamp_secs} {sapisid} {origin}");
    let mut hasher = Sha1::new();
    hasher.update(input.as_bytes());
    let digest = hex::encode(hasher.finalize());
    Some(format!("SAPISIDHASH {timestamp_secs}_{digest}"))
}

/// Extracts SAPISID in priority order: `SAPISID` -> `__Secure-3PAPISID` -> `__Secure-1PAPISID`.
pub fn extract_sapisid(cookie_header: &str) -> Option<&str> {
    let mut sapisid = None;
    let mut p3 = None;
    let mut p1 = None;

    for pair in cookie_header.split(';') {
        let Some((k, v)) = pair.trim().split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        if val.is_empty() {
            continue;
        }
        match key {
            "SAPISID" => sapisid = Some(val),
            "__Secure-3PAPISID" => p3 = Some(val),
            "__Secure-1PAPISID" => p1 = Some(val),
            _ => {}
        }
    }

    sapisid.or(p3).or(p1)
}

/// Pure Rust YouTube Music InnerTube HTTP client.
#[derive(Clone)]
pub struct InnerTubeClient {
    http: reqwest::Client,
    client_version: String,
    hl: String,
    gl: String,
    visitor_data: Arc<RwLock<Option<String>>>,
    auth: Arc<RwLock<Option<InnerTubeAuth>>>,
    pub stream_resolver: Arc<StreamResolver>,
}

impl InnerTubeClient {
    pub fn new() -> CoreResult<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(12))
            .user_agent(WEB_USER_AGENT)
            .build()?;
        let stream_resolver = Arc::new(StreamResolver::new()?);
        Ok(Self {
            http,
            client_version: WEB_REMIX_FALLBACK_VERSION.to_string(),
            hl: "en".to_string(),
            gl: "US".to_string(),
            visitor_data: Arc::new(RwLock::new(None)),
            auth: Arc::new(RwLock::new(None)),
            stream_resolver,
        })
    }

    pub fn client_version(&self) -> &str {
        &self.client_version
    }

    pub fn visitor_data(&self) -> Option<String> {
        self.visitor_data
            .read()
            .expect("visitor_data lock poisoned")
            .clone()
    }

    pub fn set_visitor_data(&self, visitor_data: Option<String>) {
        *self
            .visitor_data
            .write()
            .expect("visitor_data lock poisoned") = visitor_data;
    }

    pub fn set_auth(&self, auth: Option<InnerTubeAuth>) {
        *self.auth.write().expect("auth lock poisoned") = auth;
        self.stream_resolver.on_session_changed();
    }

    pub fn set_web_remix_solver(&self, solver: Option<Arc<dyn WebRemixSolver>>) {
        self.stream_resolver.set_web_remix_solver(solver);
    }

    pub fn has_auth(&self) -> bool {
        self.auth
            .read()
            .expect("auth lock poisoned")
            .as_ref()
            .is_some_and(|a| !a.cookie.trim().is_empty())
    }

    /// Builds the standard `WEB_REMIX` InnerTube `context` JSON object.
    fn build_web_remix_context(&self, omit_gl_for_search: bool) -> Value {
        let is_cjk = self.hl.starts_with("zh");
        let mut client = json!({
            "clientName": WEB_REMIX_CLIENT_NAME,
            "clientVersion": self.client_version,
            "hl": self.hl,
        });

        if !omit_gl_for_search || is_cjk {
            if let Some(obj) = client.as_object_mut() {
                obj.insert("gl".to_string(), json!(self.gl));
            }
        }

        if let Some(vd) = self.visitor_data() {
            if !vd.trim().is_empty() {
                if let Some(obj) = client.as_object_mut() {
                    obj.insert("visitorData".to_string(), json!(vd));
                }
            }
        }

        let mut user = json!({ "lockedSafetyMode": false });
        if let Some(auth) = self.auth.read().expect("auth lock poisoned").as_ref() {
            if let Some(dsid) = &auth.data_sync_id {
                if let Some(obj) = user.as_object_mut() {
                    obj.insert("onBehalfOfUser".to_string(), json!(dsid));
                }
            }
        }

        json!({
            "client": client,
            "user": user,
            "request": { "useSsl": true }
        })
    }

    /// Executes a `POST https://music.youtube.com/youtubei/v1/<endpoint>` request as `WEB_REMIX`.
    async fn post_music(
        &self,
        endpoint: &str,
        extra_body: serde_json::Map<String, Value>,
        anonymous: bool,
        omit_gl_for_search: bool,
    ) -> CoreResult<Value> {
        self.post_music_with_query(endpoint, &[], extra_body, anonymous, omit_gl_for_search)
            .await
    }

    /// Executes a `POST https://music.youtube.com/youtubei/v1/<endpoint>` request with optional
    /// additional URL query parameters (e.g. `ctoken`, `continuation`, `type=next`).
    async fn post_music_with_query(
        &self,
        endpoint: &str,
        extra_query: &[(&str, &str)],
        mut extra_body: serde_json::Map<String, Value>,
        anonymous: bool,
        omit_gl_for_search: bool,
    ) -> CoreResult<Value> {
        let url = format!("{MUSIC_BASE}/{endpoint}");
        extra_body.insert(
            "context".to_string(),
            self.build_web_remix_context(omit_gl_for_search),
        );

        let mut query_params: Vec<(&str, &str)> = Vec::with_capacity(2 + extra_query.len());
        query_params.push(("prettyPrint", "false"));
        query_params.push(("hl", self.hl.as_str()));
        query_params.extend_from_slice(extra_query);

        let mut req = self
            .http
            .post(&url)
            .query(&query_params)
            .header(USER_AGENT, WEB_USER_AGENT)
            .header("X-YouTube-Client-Name", WEB_REMIX_CLIENT_ID)
            .header("X-YouTube-Client-Version", &self.client_version)
            .header(ORIGIN, MUSIC_ORIGIN)
            .header("X-Origin", MUSIC_ORIGIN)
            .header(REFERER, format!("{MUSIC_ORIGIN}/"))
            .header(ACCEPT_LANGUAGE, "en-US,en;q=0.9");

        if let Some(vd) = self.visitor_data() {
            if !vd.trim().is_empty() {
                req = req.header("X-Goog-Visitor-Id", vd);
            }
        }

        if !anonymous {
            if let Some(auth) = self.auth.read().expect("auth lock poisoned").as_ref() {
                if !auth.cookie.trim().is_empty() {
                    req = req.header(COOKIE, &auth.cookie);
                    if let Some(sig) =
                        compute_sapisid_hash(&auth.cookie, MUSIC_ORIGIN, Utc::now().timestamp())
                    {
                        req = req.header(AUTHORIZATION, sig);
                    }
                    req = req.header(
                        "X-Goog-AuthUser",
                        auth.auth_user.as_deref().unwrap_or("0"),
                    );
                    if let Some(page_id) = &auth.page_id {
                        req = req.header("X-Goog-PageId", page_id);
                    }
                }
            }
        }

        let resp = req.json(&Value::Object(extra_body)).send().await?;
        if !resp.status().is_success() {
            return Err(CoreError::InnerTube(format!(
                "InnerTube {endpoint} returned HTTP {}",
                resp.status()
            )));
        }

        let json_val: Value = resp.json().await?;
        // Capture visitorData if server returned a fresh one and we don't have one yet.
        if self.visitor_data().is_none() {
            if let Some(vd) = json_val
                .pointer("/responseContext/visitorData")
                .and_then(Value::as_str)
            {
                self.set_visitor_data(Some(vd.to_string()));
            }
        }
        Ok(json_val)
    }

    /// Calls `POST /youtubei/v1/browse` with the given `browse_id` and optional `params`.
    pub async fn browse(&self, browse_id: &str, params: Option<&str>) -> CoreResult<Value> {
        let mut body = serde_json::Map::new();
        body.insert("browseId".to_string(), json!(browse_id));
        if let Some(p) = params {
            body.insert("params".to_string(), json!(p));
        }
        self.post_music("browse", body, false, false).await
    }

    /// Calls `POST /youtubei/v1/browse` for pagination continuations (`ctoken`, `continuation`, `type=next`).
    pub async fn browse_continuation(&self, continuation: &str) -> CoreResult<Value> {
        let trimmed = continuation.trim();
        if trimmed.is_empty() {
            return Err(CoreError::InvalidInput(
                "continuation token cannot be empty".to_string(),
            ));
        }
        let mut body = serde_json::Map::new();
        body.insert("continuation".to_string(), json!(trimmed));
        let extra_query = [
            ("ctoken", trimmed),
            ("continuation", trimmed),
            ("type", "next"),
        ];
        self.post_music_with_query("browse", &extra_query, body, false, false)
            .await
    }

    /// Calls `POST /youtubei/v1/account/account_menu` (signed-in `WEB_REMIX`).
    pub async fn account_menu(&self) -> CoreResult<Value> {
        self.post_music("account/account_menu", serde_json::Map::new(), false, false)
            .await
    }

    /// Verifies the active YouTube Music session and returns `(display_name, avatar_url)`.
    pub async fn get_account_profile(&self) -> CoreResult<Option<AccountProfile>> {
        let raw = self.account_menu().await?;
        Ok(parse_account_menu(&raw))
    }

    /// Fetches the signed-in user's liked/library songs (`FEmusic_liked_videos`).
    pub async fn browse_liked_songs(&self) -> CoreResult<Vec<Track>> {
        let raw = self.browse(BROWSE_LIKED_SONGS_ID, None).await?;
        Ok(parse_library_tracks(&raw))
    }

    /// Fetches the signed-in user's playlists (`FEmusic_liked_playlists`).
    pub async fn browse_user_playlists(&self) -> CoreResult<Vec<CatalogItem>> {
        let raw = self.browse(BROWSE_LIKED_PLAYLISTS_ID, None).await?;
        Ok(parse_library_items(&raw, CatalogItemKind::Playlist))
    }

    /// Fetches the signed-in user's library albums (`FEmusic_liked_albums`).
    pub async fn browse_library_albums(&self) -> CoreResult<Vec<CatalogItem>> {
        let raw = self.browse(BROWSE_LIKED_ALBUMS_ID, None).await?;
        Ok(parse_library_items(&raw, CatalogItemKind::Album))
    }

    /// Fetches the signed-in user's library artists (`FEmusic_library_corpus_track_artists`).
    pub async fn browse_library_artists(&self) -> CoreResult<Vec<CatalogItem>> {
        let raw = self.browse(BROWSE_LIBRARY_ARTISTS_ID, None).await?;
        Ok(parse_library_items(&raw, CatalogItemKind::Artist))
    }

    /// Fetches all tracks inside a YouTube Music playlist (`browseId`, e.g. `VLPL...` or `VLLM`).
    pub async fn browse_playlist_tracks(&self, browse_id: &str) -> CoreResult<Vec<Track>> {
        let trimmed = browse_id.trim();
        if trimmed.is_empty() {
            return Err(CoreError::InvalidInput(
                "playlist browse_id cannot be empty".to_string(),
            ));
        }
        let normalized = if trimmed.starts_with("VL")
            || trimmed.starts_with("FE")
            || trimmed.starts_with("MP")
        {
            trimmed.to_string()
        } else {
            format!("VL{trimmed}")
        };
        let raw = self.browse(&normalized, None).await?;
        Ok(parse_library_tracks(&raw))
    }

    /// Likes (`like/like`) or unlikes (`like/removelike`) a track on the signed-in YouTube Music account.
    pub async fn rate_track(&self, video_id: &str, liked: bool) -> CoreResult<()> {
        let trimmed = video_id.trim();
        if trimmed.is_empty() {
            return Err(CoreError::InvalidInput(
                "video_id cannot be empty".to_string(),
            ));
        }
        if !self.has_auth() {
            return Err(CoreError::InnerTube(
                "Sign in to YouTube Music to update Liked Music".to_string(),
            ));
        }
        let endpoint = if liked {
            "like/like"
        } else {
            "like/removelike"
        };
        let mut body = serde_json::Map::new();
        body.insert("target".to_string(), json!({ "videoId": trimmed }));
        let _ = self.post_music(endpoint, body, false, false).await?;
        Ok(())
    }

    /// Adds a single track (`video_id`) to a signed-in user's YouTube Music playlist
    /// via `POST /youtubei/v1/browse/edit_playlist` (`ACTION_ADD_VIDEO`).
    pub async fn add_track_to_playlist(&self, playlist_id: &str, video_id: &str) -> CoreResult<()> {
        let raw_playlist_id = playlist_id.trim();
        let clean_playlist_id = raw_playlist_id
            .strip_prefix("VL")
            .unwrap_or(raw_playlist_id)
            .trim();
        if clean_playlist_id.is_empty() {
            return Err(CoreError::InvalidInput(
                "playlist_id cannot be empty".to_string(),
            ));
        }
        let trimmed_video_id = video_id.trim();
        if trimmed_video_id.is_empty() {
            return Err(CoreError::InvalidInput(
                "video_id cannot be empty".to_string(),
            ));
        }
        if !self.has_auth() {
            return Err(CoreError::InnerTube(
                "Sign in to YouTube Music to edit playlists".to_string(),
            ));
        }

        let mut body = serde_json::Map::new();
        body.insert("playlistId".to_string(), json!(clean_playlist_id));
        body.insert(
            "actions".to_string(),
            json!([
                {
                    "action": "ACTION_ADD_VIDEO",
                    "addedVideoId": trimmed_video_id,
                }
            ]),
        );

        let raw = self
            .post_music("browse/edit_playlist", body, false, false)
            .await?;
        if let Some(status) = raw.get("status").and_then(Value::as_str) {
            if status != "STATUS_SUCCEEDED" {
                return Err(CoreError::InnerTube(format!(
                    "YouTube Music refused playlist edit ({status})"
                )));
            }
        }
        Ok(())
    }

    /// Creates a new YouTube Music playlist on the signed-in user's account via
    /// `POST /youtubei/v1/playlist/create` and returns the newly created `playlistId`.
    pub async fn create_playlist(
        &self,
        title: &str,
        description: &str,
        privacy_status: &str,
        initial_video_ids: &[String],
    ) -> CoreResult<String> {
        let trimmed_title = title.trim();
        if trimmed_title.is_empty() {
            return Err(CoreError::InvalidInput(
                "Playlist title cannot be empty".to_string(),
            ));
        }
        if !self.has_auth() {
            return Err(CoreError::InnerTube(
                "Sign in to YouTube Music to create playlists".to_string(),
            ));
        }

        let normalized_privacy = match privacy_status.trim().to_ascii_uppercase().as_str() {
            "PUBLIC" => "PUBLIC",
            "UNLISTED" => "UNLISTED",
            _ => "PRIVATE",
        };

        let mut body = serde_json::Map::new();
        body.insert("title".to_string(), json!(trimmed_title));
        body.insert("description".to_string(), json!(description.trim()));
        body.insert("privacyStatus".to_string(), json!(normalized_privacy));

        let clean_video_ids: Vec<&str> = initial_video_ids
            .iter()
            .map(|id| id.trim())
            .filter(|id| !id.is_empty())
            .collect();
        if !clean_video_ids.is_empty() {
            body.insert("videoIds".to_string(), json!(clean_video_ids));
        }

        let raw = self
            .post_music("playlist/create", body, false, false)
            .await?;

        raw.get("playlistId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .or_else(|| find_json_string_field(&raw, "playlistId"))
            .ok_or_else(|| {
                CoreError::InnerTube(
                    "YouTube Music created playlist but returned no playlistId".to_string(),
                )
            })
    }

    /// Fetches and parses YouTube Music's Home Feed (`FEmusic_home`).
    pub async fn browse_home(&self) -> CoreResult<HomeFeed> {
        let raw = self.browse(BROWSE_HOME_ID, None).await?;
        Ok(parse_home_feed(&raw))
    }

    /// Fetches and parses a continuation page of YouTube Music's Home Feed (`FEmusic_home`).
    pub async fn browse_home_continuation(&self, continuation: &str) -> CoreResult<HomeFeed> {
        let raw = self.browse_continuation(continuation).await?;
        Ok(parse_home_feed(&raw))
    }

    /// Fetches and parses YouTube Music's Moods & Genres (`FEmusic_moods_and_genres`),
    /// resolving category cover artwork in bounded parallel without persistent caching.
    pub async fn browse_moods_and_genres(&self) -> CoreResult<Vec<MoodCategoryGroup>> {
        self.browse_moods_and_genres_with_cache(None).await
    }

    /// Fetches and parses YouTube Music's Moods & Genres (`FEmusic_moods_and_genres`),
    /// resolving missing category cover artwork via bounded parallel requests
    /// (max `MOOD_COVER_MAX_CONCURRENT_REQUESTS` = 6) to `FEmusic_moods_and_genres_category`
    /// and caching `(params -> thumbnail_url)` in SQLite with a 24-hour TTL.
    pub async fn browse_moods_and_genres_with_cache(
        &self,
        db: Option<&Database>,
    ) -> CoreResult<Vec<MoodCategoryGroup>> {
        let raw = self.browse(BROWSE_MOODS_AND_GENRES_ID, None).await?;
        let mut groups = parse_moods_and_genres(&raw);

        let mut cover_map: HashMap<String, String> = db
            .and_then(|d| d.get_cached_mood_covers().ok())
            .unwrap_or_default();

        // Collect unique uncached category `(browse_id, params)` pairs.
        let mut pending: Vec<(String, String)> = Vec::new();
        let mut queued_params: HashSet<String> = HashSet::new();

        for group in &mut groups {
            for item in &mut group.items {
                let Some(params) = item.params.as_deref().map(str::trim).filter(|p| !p.is_empty())
                else {
                    continue;
                };
                if let Some(cached_url) = cover_map.get(params) {
                    item.thumbnail_url = Some(cached_url.clone());
                } else if queued_params.insert(params.to_string()) {
                    let browse_id = if item.browse_id.trim().is_empty() {
                        BROWSE_MOODS_AND_GENRES_CATEGORY_ID.to_string()
                    } else {
                        item.browse_id.clone()
                    };
                    pending.push((browse_id, params.to_string()));
                }
            }
        }

        if !pending.is_empty() {
            let semaphore = Arc::new(Semaphore::new(MOOD_COVER_MAX_CONCURRENT_REQUESTS));
            let mut join_set: JoinSet<(String, Option<String>)> = JoinSet::new();

            for (browse_id, params) in pending {
                let permit_sem = Arc::clone(&semaphore);
                let client = self.clone();
                join_set.spawn(async move {
                    let Ok(_permit) = permit_sem.acquire_owned().await else {
                        return (params, None);
                    };
                    let fetched = tokio::time::timeout(
                        MOOD_COVER_FETCH_TIMEOUT,
                        client.browse_category(&browse_id, Some(&params), None),
                    )
                    .await;
                    let thumb = match fetched {
                        Ok(Ok(page)) => extract_first_category_thumbnail(&page),
                        _ => None,
                    };
                    (params, thumb)
                });
            }

            while let Some(res) = join_set.join_next().await {
                if let Ok((params, Some(url))) = res {
                    if let Some(database) = db {
                        let _ = database.put_cached_mood_cover(
                            &params,
                            &url,
                            MOOD_COVER_CACHE_TTL_SECS,
                        );
                    }
                    cover_map.insert(params, url);
                }
            }

            for group in &mut groups {
                for item in &mut group.items {
                    if item.thumbnail_url.is_none() {
                        if let Some(params) =
                            item.params.as_deref().map(str::trim).filter(|p| !p.is_empty())
                        {
                            if let Some(url) = cover_map.get(params) {
                                item.thumbnail_url = Some(url.clone());
                            }
                        }
                    }
                }
            }
        }

        Ok(groups)
    }

    /// Fetches and parses YouTube Music's Explore / New feed (`FEmusic_explore`).
    pub async fn browse_explore(&self) -> CoreResult<Vec<CatalogShelf>> {
        let raw = self.browse(BROWSE_EXPLORE_ID, None).await?;
        Ok(parse_explore_feed(&raw))
    }

    /// Fetches and parses a Mood/Genre or See All category browse page.
    pub async fn browse_category(
        &self,
        browse_id: &str,
        params: Option<&str>,
        fallback_title: Option<&str>,
    ) -> CoreResult<BrowseCategoryPage> {
        let trimmed = browse_id.trim();
        if trimmed.is_empty() {
            return Err(CoreError::InvalidInput(
                "browse_id cannot be empty".to_string(),
            ));
        }
        let raw = self.browse(trimmed, params).await?;
        Ok(parse_browse_category(
            &raw,
            fallback_title.unwrap_or("Browse"),
        ))
    }

    /// Fetches autocomplete query completions and instant results (`music/get_search_suggestions`).
    pub async fn search_suggestions(&self, input: &str) -> CoreResult<SearchSuggestions> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Ok(SearchSuggestions::default());
        }
        let mut body = serde_json::Map::new();
        body.insert("input".to_string(), json!(trimmed));
        let raw = self
            .post_music("music/get_search_suggestions", body, true, false)
            .await?;
        Ok(parse_search_suggestions(&raw))
    }

    /// Fetches and parses an Album detail page (`browseId` starting with `MPREb...`).
    pub async fn browse_album(&self, browse_id: &str) -> CoreResult<AlbumDetail> {
        let trimmed = browse_id.trim();
        if trimmed.is_empty() {
            return Err(CoreError::InvalidInput(
                "album browse_id cannot be empty".to_string(),
            ));
        }
        let raw = self.browse(trimmed, None).await?;
        Ok(parse_album_detail(trimmed, &raw))
    }

    /// Fetches and parses an Artist detail page (`browseId` starting with `UC...`).
    pub async fn browse_artist(&self, browse_id: &str) -> CoreResult<ArtistDetail> {
        let trimmed = browse_id.trim();
        if trimmed.is_empty() {
            return Err(CoreError::InvalidInput(
                "artist browse_id cannot be empty".to_string(),
            ));
        }
        let raw = self.browse(trimmed, None).await?;
        Ok(parse_artist_detail(trimmed, &raw))
    }

    /// Searches YouTube Music catalog returning playable tracks alongside clickable albums and artists.
    pub async fn search_catalog(
        &self,
        query: &str,
        filter: SearchFilter,
    ) -> CoreResult<SearchCatalogResult> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(SearchCatalogResult {
                tracks: Vec::new(),
                albums: Vec::new(),
                artists: Vec::new(),
                playlists: Vec::new(),
            });
        }
        let effective_filter = if filter == SearchFilter::Videos {
            SearchFilter::Songs
        } else {
            filter
        };
        if effective_filter.requires_auth()
            && self.auth.read().expect("auth lock poisoned").is_none()
        {
            return Err(CoreError::InnerTube(
                "Library search requires YouTube Music authentication".to_string(),
            ));
        }

        let mut body = serde_json::Map::new();
        body.insert("query".to_string(), json!(trimmed));
        if let Some(params) = effective_filter.params() {
            body.insert("params".to_string(), json!(params));
        }

        let raw = self
            .post_music("search", body, !effective_filter.requires_auth(), true)
            .await?;
        Ok(parse_search_catalog(&raw))
    }

    /// Searches YouTube Music catalog (`POST /youtubei/v1/search`) with `SearchFilter`.
    /// Defaults to music-only results (YouTube Videos are filtered out).
    pub async fn search(&self, query: &str, filter: SearchFilter) -> CoreResult<Vec<Track>> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        // Always route music searches away from YouTube Videos.
        let effective_filter = if filter == SearchFilter::Videos {
            SearchFilter::Songs
        } else {
            filter
        };
        if effective_filter.requires_auth()
            && self.auth.read().expect("auth lock poisoned").is_none()
        {
            return Err(CoreError::InnerTube(
                "Library search requires YouTube Music authentication".to_string(),
            ));
        }

        let mut body = serde_json::Map::new();
        body.insert("query".to_string(), json!(trimmed));
        if let Some(params) = effective_filter.params() {
            body.insert("params".to_string(), json!(params));
        }

        let raw = self
            .post_music("search", body, !effective_filter.requires_auth(), true)
            .await?;
        let mut results = parse_search_results(&raw);
        results.retain(|t| !t.is_video);
        Ok(results)
    }

    /// Resolves the official Audio Track Video (ATV) counterpart for a music video track
    /// when `prefer_music_only` is enabled. Returns `Ok(None)` if no confident song match exists.
    ///
    /// Performs a two-pass search:
    /// 1. Full title (preserving `(feat. ...)` / `[feat. ...]`) + artist.
    /// 2. If pass 1 finds no matching ATV candidate and the title contains a `(feat. ...)` /
    ///    `[feat. ...]` / trailing `feat. ...` suffix, retries with the stripped core title
    ///    while still validating the primary artist.
    pub async fn resolve_official_audio_track(&self, video_track: &Track) -> CoreResult<Option<Track>> {
        if !video_track.is_video {
            return Ok(None);
        }
        let full_title = strip_video_tags_keeping_feat(&video_track.title);
        let clean_artist = crate::lyrics::parsers::clean_artist_name(&video_track.artist);
        let primary_artist = primary_artist_name(&clean_artist);

        let full_query = if clean_artist.is_empty() {
            full_title.clone()
        } else {
            format!("{full_title} {clean_artist}")
        };
        if full_query.trim().is_empty() {
            return Ok(None);
        }

        let candidates = self.search(&full_query, SearchFilter::Songs).await?;
        if let Some(matched) =
            select_best_atv_candidate(video_track, candidates, &full_title, &primary_artist)
        {
            return Ok(Some(matched));
        }

        // Second pass: strip `(feat. ...)` / `[feat. ...]` / trailing `feat. ...` suffix
        // to find the studio ATV release while still validating the primary artist.
        let core_title = strip_feat_suffix(&full_title);
        if !core_title.is_empty() && !core_title.eq_ignore_ascii_case(&full_title) {
            let core_query = if primary_artist.is_empty() {
                core_title.clone()
            } else {
                format!("{core_title} {primary_artist}")
            };
            let fallback_candidates = self.search(&core_query, SearchFilter::Songs).await?;
            if let Some(matched) = select_best_atv_candidate(
                video_track,
                fallback_candidates,
                &core_title,
                &primary_artist,
            ) {
                return Ok(Some(matched));
            }
        }

        Ok(None)
    }

    /// Fetches the watch queue / radio (`POST /youtubei/v1/next`) for `video_id`.
    pub async fn next(&self, video_id: &str) -> CoreResult<WatchQueue> {
        let raw = self.next_raw(video_id).await?;
        Ok(parse_watch_queue(&raw))
    }

    /// Raw `POST /youtubei/v1/next` response (used for watch queue and Lyrics tab discovery).
    pub async fn next_raw(&self, video_id: &str) -> CoreResult<Value> {
        let trimmed = video_id.trim();
        if trimmed.is_empty() {
            return Err(CoreError::InvalidInput(
                "video_id cannot be empty".to_string(),
            ));
        }

        let mut body = serde_json::Map::new();
        body.insert("videoId".to_string(), json!(trimmed));
        body.insert("playlistId".to_string(), json!(format!("RDAMVM{trimmed}")));
        body.insert("isAudioOnly".to_string(), json!(true));

        self.post_music("next", body, false, false).await
    }

    /// Anonymous `ANDROID_MUSIC` browse (`POST /youtubei/v1/browse`) used for synced lyrics (`MPLYt...`).
    pub async fn browse_mobile(&self, browse_id: &str, params: Option<&str>) -> CoreResult<Value> {
        let url = format!("{MUSIC_BASE}/browse?prettyPrint=false&hl={}", self.hl);
        let mut body = serde_json::Map::new();
        body.insert("browseId".to_string(), json!(browse_id));
        if let Some(p) = params {
            body.insert("params".to_string(), json!(p));
        }
        body.insert(
            "context".to_string(),
            json!({
                "client": {
                    "clientName": "ANDROID_MUSIC",
                    "clientVersion": "7.21.50",
                    "hl": self.hl,
                    "gl": self.gl,
                },
                "user": { "lockedSafetyMode": false },
                "request": { "useSsl": true }
            }),
        );

        let resp = self
            .http
            .post(&url)
            .header("X-YouTube-Client-Name", "21")
            .header("X-YouTube-Client-Version", "7.21.50")
            .header(ACCEPT_LANGUAGE, "en-US,en;q=0.9")
            .json(&Value::Object(body))
            .send()
            .await?;

        if !resp.status().is_success() {
            return Err(CoreError::InnerTube(format!(
                "InnerTube browse_mobile returned HTTP {}",
                resp.status()
            )));
        }
        Ok(resp.json().await?)
    }

    /// Calls `POST /youtubei/v1/get_transcript` with protobuf-encoded `videoId` params.
    pub async fn get_transcript(&self, video_id: &str) -> CoreResult<Value> {
        let trimmed = video_id.trim();
        if trimmed.is_empty() {
            return Err(CoreError::InvalidInput(
                "video_id cannot be empty".to_string(),
            ));
        }
        let mut proto = Vec::with_capacity(2 + trimmed.len());
        proto.push(10u8);
        proto.push(trimmed.len() as u8);
        proto.extend_from_slice(trimmed.as_bytes());
        let params_b64 = crate::lyrics::parsers::base64_encode(&proto);

        let mut body = serde_json::Map::new();
        body.insert("params".to_string(), json!(params_b64));
        self.post_music("get_transcript", body, true, false).await
    }

    /// Resolves and byte-probes a playable audio stream URL for `video_id`.
    pub async fn resolve_stream(&self, video_id: &str) -> CoreResult<String> {
        let resolved = self.resolve_stream_detailed(video_id).await?;
        Ok(resolved.url)
    }

    /// Resolves and byte-probes a playable audio stream with full telemetry and headers,
    /// including signed-in cookies & `SAPISIDHASH` when authenticated.
    pub async fn resolve_stream_detailed(&self, video_id: &str) -> CoreResult<ResolvedInnerTubeStream> {
        let vd = self.visitor_data();
        let auth = self.auth.read().expect("auth lock poisoned").clone();
        self.stream_resolver
            .resolve_with_auth(video_id, vd.as_deref(), auth.as_ref())
            .await
    }

    /// Resolves the highest-quality Symphonia-playable audio stream (AAC 256 kbps, Opus 48 kHz,
    /// or AAC 128 kbps fallback) for direct WASAPI playback.
    pub async fn resolve_stream_for_playback(
        &self,
        video_id: &str,
    ) -> CoreResult<ResolvedInnerTubeStream> {
        let vd = self.visitor_data();
        let auth = self.auth.read().expect("auth lock poisoned").clone();
        self.stream_resolver
            .resolve_for_symphonia(video_id, vd.as_deref(), auth.as_ref())
            .await
    }
}

/// Strips video-packaging tags (`[Official Music Video]`, `(Official Audio)`, `(HD)`, etc.)
/// while keeping `(feat. ...)` / `[feat. ...]` suffixes intact for the first ATV lookup pass.
fn strip_video_tags_keeping_feat(title: &str) -> String {
    let mut s = title.trim().to_string();
    let video_strip_markers = [
        "official video",
        "official music video",
        "official audio",
        "official lyric video",
        "lyric video",
        "lyrics",
        "music video",
        "visualizer",
        "audio",
        "hd",
        "4k",
        "hq",
        "explicit",
        "clean",
    ];
    let keep_markers = [
        "remix",
        "live",
        "acoustic",
        "instrumental",
        "unplugged",
        "sped up",
        "slowed",
        "demo",
        "cover",
        "feat.",
        "feat ",
        "ft.",
        "ft ",
        "featuring",
    ];

    for (open, close) in [('(', ')'), ('[', ']')] {
        let mut out = String::with_capacity(s.len());
        let mut rest = s.as_str();
        while let Some(start) = rest.find(open) {
            out.push_str(&rest[..start]);
            let after_open = &rest[start + 1..];
            if let Some(end) = after_open.find(close) {
                let inner = &after_open[..end];
                let lower = inner.to_ascii_lowercase();
                let should_keep = keep_markers.iter().any(|m| lower.contains(m));
                let should_strip =
                    !should_keep && video_strip_markers.iter().any(|m| lower.contains(m));
                if !should_strip {
                    out.push(open);
                    out.push_str(inner);
                    out.push(close);
                }
                rest = &after_open[end + 1..];
            } else {
                out.push_str(&rest[start..]);
                rest = "";
                break;
            }
        }
        out.push_str(rest);
        s = out;
    }

    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Strips `(feat. ...)`, `[feat. ...]`, `(ft. ...)`, `[ft. ...]`, `(featuring ...)`,
/// and unbracketed trailing `feat. ...` / `ft. ...` / `featuring ...` suffixes from a track title.
fn strip_feat_suffix(title: &str) -> String {
    let mut s = crate::lyrics::parsers::clean_track_title(title);
    let lower = s.to_ascii_lowercase();
    for marker in [" feat. ", " feat ", " ft. ", " ft ", " featuring "] {
        if let Some(idx) = lower.find(marker) {
            s = s[..idx].trim().to_string();
            break;
        }
    }
    s.trim_end_matches(['-', '–', '—', '|', ' '])
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Extracts the primary artist name for ATV candidate validation.
fn primary_artist_name(clean_artist: &str) -> String {
    let parts = crate::addons::matcher::split_artists(clean_artist);
    parts
        .into_iter()
        .next()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| clean_artist.trim().to_string())
}

/// Picks the best studio ATV candidate matching `target_title` and `primary_artist`.
fn select_best_atv_candidate(
    video_track: &Track,
    mut candidates: Vec<Track>,
    target_title: &str,
    primary_artist: &str,
) -> Option<Track> {
    candidates.sort_by_key(|c| u8::from(c.album_id.is_none() && c.album_name.is_none()));
    let target_title_tokens: Vec<String> = target_title
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .collect();
    let target_artist_tokens: Vec<String> = primary_artist
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| s.len() >= 2)
        .map(ToString::to_string)
        .collect();

    for mut cand in candidates {
        if cand.is_video || cand.video_id == video_track.video_id {
            continue;
        }
        let cand_title_tokens: Vec<String> =
            crate::lyrics::parsers::clean_track_title(&cand.title)
                .to_lowercase()
                .split(|c: char| !c.is_alphanumeric())
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .collect();

        if !target_title_tokens.is_empty() && !cand_title_tokens.is_empty() {
            let overlap = target_title_tokens
                .iter()
                .filter(|t| cand_title_tokens.contains(t))
                .count();
            let min_len = target_title_tokens.len().min(cand_title_tokens.len());
            if overlap == 0 || (min_len >= 2 && overlap * 2 < min_len) {
                continue;
            }
        }

        if !target_artist_tokens.is_empty() {
            let mut cand_artist_lower =
                crate::lyrics::parsers::clean_artist_name(&cand.artist).to_lowercase();
            for a in &cand.artists {
                cand_artist_lower.push(' ');
                cand_artist_lower.push_str(&a.name.to_lowercase());
            }
            if !target_artist_tokens
                .iter()
                .any(|tok| cand_artist_lower.contains(tok))
            {
                continue;
            }
        }

        if let (Some(v_dur), Some(c_dur)) = (video_track.duration_ms, cand.duration_ms) {
            // Music videos may include intros/outros, so allow a wider 60s tolerance.
            if v_dur.abs_diff(c_dur) > 60_000 {
                continue;
            }
        }

        cand.is_video = false;
        cand.queue_tier = video_track.queue_tier;
        cand.queue_entry_id = video_track.queue_entry_id.clone();
        cand.playback_source = video_track.playback_source.clone();
        return Some(cand);
    }

    None
}

/// Recursively locates the first non-empty string value for `target_key` in a JSON tree.
fn find_json_string_field(val: &Value, target_key: &str) -> Option<String> {
    match val {
        Value::Object(map) => {
            if let Some(s) = map
                .get(target_key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return Some(s.to_string());
            }
            for child in map.values() {
                if let Some(found) = find_json_string_field(child, target_key) {
                    return Some(found);
                }
            }
            None
        }
        Value::Array(arr) => {
            for child in arr {
                if let Some(found) = find_json_string_field(child, target_key) {
                    return Some(found);
                }
            }
            None
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_innertube_auth_debug_redacts_cookie() {
        let auth = InnerTubeAuth {
            cookie: "SAPISID=super-secret-value; SID=abc".to_string(),
            auth_user: Some("0".to_string()),
            ..Default::default()
        };
        let dbg = format!("{auth:?}");
        assert!(dbg.contains("[REDACTED]"));
        assert!(!dbg.contains("super-secret-value"));
        assert!(!dbg.contains("SID=abc"));

        let empty = format!("{:?}", InnerTubeAuth::default());
        assert!(!empty.contains("[REDACTED]"));
    }

    #[test]
    fn test_sapisid_extraction_and_hash() {
        let cookie = "FOO=bar; __Secure-1PAPISID=p1val; SAPISID=mainval; __Secure-3PAPISID=p3val";
        assert_eq!(extract_sapisid(cookie), Some("mainval"));

        let cookie_fallback = "__Secure-1PAPISID=p1val; __Secure-3PAPISID=p3val";
        assert_eq!(extract_sapisid(cookie_fallback), Some("p3val"));

        let hash = compute_sapisid_hash(cookie, MUSIC_ORIGIN, 1_700_000_000).unwrap();
        assert!(hash.starts_with("SAPISIDHASH 1700000000_"));
        assert_eq!(hash.len(), "SAPISIDHASH 1700000000_".len() + 40);
    }

    #[test]
    fn test_search_filter_params() {
        assert_eq!(SearchFilter::All.params(), None);
        assert_eq!(
            SearchFilter::Songs.params(),
            Some("EgWKAQIIAWoKEAkQChAFEAMQBA==")
        );
        assert_eq!(
            SearchFilter::Videos.params(),
            Some("EgWKAQIQAWoKEAkQChAFEAMQBA==")
        );
        assert_eq!(
            SearchFilter::Albums.params(),
            Some("EgWKAQIYAWoKEAkQChAFEAMQBA==")
        );
        assert_eq!(
            SearchFilter::Artists.params(),
            Some("EgWKAQIgAWoKEAkQChAFEAMQBA==")
        );
        assert_eq!(
            SearchFilter::Playlists.params(),
            Some("EgWKAQIoAWoKEAkQChAFEAMQBA==")
        );
        assert_eq!(SearchFilter::Library.params(), Some("agIYBA=="));
        assert!(SearchFilter::Library.requires_auth());
    }

    #[test]
    fn test_atv_feat_suffix_stripping_and_candidate_selection() {
        use crate::models::QueueTier;

        let raw_title = "Jalaraning Tresna (feat. Yesa Oktavia) [Official Music Video]";
        let full = strip_video_tags_keeping_feat(raw_title);
        assert_eq!(full, "Jalaraning Tresna (feat. Yesa Oktavia)");

        let core = strip_feat_suffix(&full);
        assert_eq!(core, "Jalaraning Tresna");
        assert_eq!(
            strip_feat_suffix("Jalaraning Tresna [feat. Yesa Oktavia]"),
            "Jalaraning Tresna"
        );
        assert_eq!(
            strip_feat_suffix("Jalaraning Tresna feat. Yesa Oktavia"),
            "Jalaraning Tresna"
        );

        let video_track = Track {
            video_id: "mv_123".to_string(),
            title: raw_title.to_string(),
            artist: "Ndarboy Genk, Yesa Oktavia".to_string(),
            artists: Vec::new(),
            album_id: None,
            album_name: None,
            duration_ms: Some(255_000),
            thumbnail_url: None,
            is_video: true,
            is_explicit: None,
            queue_tier: QueueTier::Context,
            queue_entry_id: Some("entry-1".to_string()),
            playback_source: Some("Home".to_string()),
        };

        let wrong_artist_cand = Track {
            video_id: "atv_wrong".to_string(),
            title: "Jalaraning Tresna".to_string(),
            artist: "Random Cover Band".to_string(),
            artists: Vec::new(),
            album_id: Some("MPREb_1".to_string()),
            album_name: Some("Covers".to_string()),
            duration_ms: Some(240_000),
            thumbnail_url: None,
            is_video: false,
            is_explicit: None,
            queue_tier: QueueTier::Context,
            queue_entry_id: None,
            playback_source: None,
        };
        let studio_atv_cand = Track {
            video_id: "atv_studio".to_string(),
            title: "Jalaraning Tresna".to_string(),
            artist: "Ndarboy Genk".to_string(),
            artists: Vec::new(),
            album_id: Some("MPREb_2".to_string()),
            album_name: Some("Jalaraning Tresna".to_string()),
            duration_ms: Some(242_000),
            thumbnail_url: None,
            is_video: false,
            is_explicit: None,
            queue_tier: QueueTier::Context,
            queue_entry_id: None,
            playback_source: None,
        };

        let primary = primary_artist_name(&crate::lyrics::parsers::clean_artist_name(
            &video_track.artist,
        ));
        let picked = select_best_atv_candidate(
            &video_track,
            vec![wrong_artist_cand, studio_atv_cand],
            &core,
            &primary,
        )
        .expect("should match studio ATV by core title + primary artist");
        assert_eq!(picked.video_id, "atv_studio");
        assert!(!picked.is_video);
        assert_eq!(picked.queue_entry_id.as_deref(), Some("entry-1"));
        assert_eq!(picked.playback_source.as_deref(), Some("Home"));
    }
}
