use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::{ArtistRef, QueueTier, Track};

/// Item kind for browseable and playable catalog entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CatalogItemKind {
    Song,
    Album,
    Artist,
    Playlist,
}

/// Unified catalog card item (song, album, artist, or playlist) used in shelves and search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogItem {
    pub kind: CatalogItemKind,
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub artists: Vec<ArtistRef>,
    pub album_id: Option<String>,
    pub album_name: Option<String>,
    pub thumbnail_url: Option<String>,
    pub duration_ms: Option<u64>,
    pub is_explicit: bool,
    #[serde(default)]
    pub is_video: bool,
}

/// A titled shelf of catalog items (used on Artist pages, Album "More By", etc.).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogShelf {
    pub title: String,
    pub layout: String,
    pub items: Vec<CatalogItem>,
}

/// Parsed response for `browse(<album_browse_id>)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumDetail {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub meta: String,
    pub description: Option<String>,
    pub thumbnail_url: Option<String>,
    pub artists: Vec<ArtistRef>,
    pub is_explicit: bool,
    pub tracks: Vec<Track>,
    pub more_shelves: Vec<CatalogShelf>,
}

/// Parsed response for `browse(<artist_browse_id>)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistDetail {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub hero_image: Option<String>,
    pub audience: Option<String>,
    pub top_songs: Vec<Track>,
    pub shelves: Vec<CatalogShelf>,
}

/// Rich search response returning songs alongside clickable albums, artists, and playlists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchCatalogResult {
    pub tracks: Vec<Track>,
    pub albums: Vec<CatalogItem>,
    pub artists: Vec<CatalogItem>,
    #[serde(default)]
    pub playlists: Vec<CatalogItem>,
}

/// A single autocomplete query completion from `music/get_search_suggestions`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchSuggestionQuery {
    pub text: String,
    pub typed: String,
    pub rest: String,
}

/// Parsed response for `POST /youtubei/v1/music/get_search_suggestions`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchSuggestions {
    pub queries: Vec<SearchSuggestionQuery>,
    pub items: Vec<CatalogItem>,
}

/// Parsed response for a Mood/Genre or See All browse page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowseCategoryPage {
    pub title: String,
    pub shelves: Vec<CatalogShelf>,
    pub tracks: Vec<Track>,
}

/// A single horizontal or vertical shelf on YouTube Music's Home Feed (`FEmusic_home`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeShelf {
    pub title: String,
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub items: Vec<CatalogItem>,
    #[serde(default)]
    pub layout: String,
}

/// A single Mood or Genre category tile from `FEmusic_moods_and_genres`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoodCategory {
    pub title: String,
    pub color: String,
    pub browse_id: String,
    pub params: Option<String>,
    #[serde(default)]
    pub thumbnail_url: Option<String>,
}

/// A titled group of Mood or Genre tiles (e.g. "Moods & moments", "Genres").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoodCategoryGroup {
    pub title: String,
    pub items: Vec<MoodCategory>,
}

/// Parsed response for `browse("FEmusic_home")`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeFeed {
    pub shelves: Vec<HomeShelf>,
    pub continuation: Option<String>,
}

/// Parsed response for `next(video_id)` (Watch Queue / Radio).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchQueue {
    pub playlist_id: Option<String>,
    pub tracks: Vec<Track>,
    pub lyrics_browse_id: Option<String>,
    pub lyrics_params: Option<String>,
    pub continuation: Option<String>,
}

/// Parses a `mm:ss` or `hh:mm:ss` duration string into milliseconds.
pub fn parse_duration_ms(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parts: Vec<&str> = trimmed.split(':').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return None;
    }
    let mut total_secs: u64 = 0;
    for part in parts {
        let num: u64 = part.trim().parse().ok()?;
        total_secs = total_secs.checked_mul(60)?.checked_add(num)?;
    }
    Some(total_secs * 1000)
}

/// Extracts concatenated text from a YouTube `runs` array or `simpleText` object.
pub fn extract_text(node: &Value) -> Option<String> {
    if let Some(s) = node.get("simpleText").and_then(Value::as_str) {
        let trimmed = s.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    if let Some(runs) = node.get("runs").and_then(Value::as_array) {
        let joined: String = runs
            .iter()
            .filter_map(|r| r.get("text").and_then(Value::as_str))
            .collect();
        let trimmed = joined.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    None
}

/// Extracts the highest-resolution thumbnail URL from a `thumbnails` array.
pub fn extract_best_thumbnail(node: &Value) -> Option<String> {
    let thumbs = node
        .get("musicThumbnailRenderer")
        .and_then(|r| r.get("thumbnail"))
        .and_then(|t| t.get("thumbnails"))
        .or_else(|| node.get("thumbnails"))
        .and_then(Value::as_array)?;

    thumbs
        .iter()
        .filter_map(|t| {
            let url = t.get("url").and_then(Value::as_str)?;
            let width = t.get("width").and_then(Value::as_u64).unwrap_or(0);
            Some((width, url))
        })
        .max_by_key(|(w, _)| *w)
        .map(|(_, u)| u.to_string())
}

fn has_explicit_badge(renderer: &Value) -> Option<bool> {
    let badges = renderer.get("badges").and_then(Value::as_array)?;
    for badge in badges {
        let icon = badge
            .pointer("/musicInlineBadgeRenderer/icon/iconType")
            .and_then(Value::as_str);
        if icon == Some("MUSIC_EXPLICIT_BADGE") {
            return Some(true);
        }
    }
    None
}

fn is_non_atv_video_type(video_type: Option<&str>) -> bool {
    video_type
        .map(str::trim)
        .is_some_and(|vt| !vt.is_empty() && vt != "MUSIC_VIDEO_TYPE_ATV")
}

fn has_widescreen_thumbnail(node: &Value) -> bool {
    let Some(thumbs) = node
        .get("musicThumbnailRenderer")
        .and_then(|r| r.get("thumbnail"))
        .and_then(|t| t.get("thumbnails"))
        .or_else(|| node.get("thumbnails"))
        .and_then(Value::as_array)
    else {
        return false;
    };

    thumbs.iter().any(|t| {
        let width = t.get("width").and_then(Value::as_u64).unwrap_or(0);
        let height = t.get("height").and_then(Value::as_u64).unwrap_or(0);
        width > 0 && height > 0 && width > height.saturating_add(4)
    })
}

/// Parses a `musicResponsiveListItemRenderer` (used in Search, Home shelves, Playlists).
pub fn parse_responsive_list_item(item: &Value) -> Option<Track> {
    let video_id = item
        .pointer("/playlistItemData/videoId")
        .or_else(|| {
            item.pointer("/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId")
        })
        .or_else(|| item.pointer("/navigationEndpoint/watchEndpoint/videoId"))
        .or_else(|| {
            item.pointer("/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text/runs/0/navigationEndpoint/watchEndpoint/videoId")
        })
        .and_then(Value::as_str)?
        .trim()
        .to_string();

    if video_id.is_empty() {
        return None;
    }

    let flex_columns = item.get("flexColumns").and_then(Value::as_array);
    let title = flex_columns
        .and_then(|cols| cols.first())
        .and_then(|c| c.pointer("/musicResponsiveListItemFlexColumnRenderer/text"))
        .and_then(extract_text)
        .unwrap_or_else(|| video_id.clone());

    let mut artists: Vec<ArtistRef> = Vec::new();
    let mut album_id: Option<String> = None;
    let mut album_name: Option<String> = None;
    let mut duration_ms: Option<u64> = None;
    let mut is_video = false;

    if let Some(cols) = flex_columns {
        for col in cols.iter().skip(1) {
            if let Some(runs) = col
                .pointer("/musicResponsiveListItemFlexColumnRenderer/text/runs")
                .and_then(Value::as_array)
            {
                for run in runs {
                    let text = run.get("text").and_then(Value::as_str).unwrap_or("").trim();
                    if text.is_empty() || text == "•" || text == "·" || text == "," || text == "&" {
                        continue;
                    }
                    let browse_id = run
                        .pointer("/navigationEndpoint/browseEndpoint/browseId")
                        .and_then(Value::as_str);
                    let page_type = run
                        .pointer("/navigationEndpoint/browseEndpoint/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType")
                        .and_then(Value::as_str);

                    if page_type == Some("MUSIC_PAGE_TYPE_ALBUM")
                        || browse_id.is_some_and(|id| id.starts_with("MPREb"))
                    {
                        album_name = Some(text.to_string());
                        album_id = browse_id.map(str::to_string);
                    } else if page_type == Some("MUSIC_PAGE_TYPE_ARTIST")
                        || page_type == Some("MUSIC_PAGE_TYPE_USER_CHANNEL")
                        || browse_id.is_some_and(|id| id.starts_with("UC"))
                    {
                        artists.push(ArtistRef {
                            name: text.to_string(),
                            browse_id: browse_id.map(str::to_string),
                        });
                    } else if let Some(ms) = parse_duration_ms(text) {
                        duration_ms = Some(ms);
                    } else if text.eq_ignore_ascii_case("Video") {
                        is_video = true;
                    } else if artists.is_empty()
                        && !text.eq_ignore_ascii_case("Song")
                        && !text.eq_ignore_ascii_case("Album")
                        && !text.eq_ignore_ascii_case("Single")
                        && !text.eq_ignore_ascii_case("EP")
                        && !text.contains("plays")
                        && !text.contains("views")
                    {
                        artists.push(ArtistRef {
                            name: text.to_string(),
                            browse_id: None,
                        });
                    }
                }
            }
        }
    }

    if duration_ms.is_none() {
        if let Some(fixed_cols) = item.get("fixedColumns").and_then(Value::as_array) {
            for col in fixed_cols {
                if let Some(text) = col
                    .pointer("/musicResponsiveListItemFixedColumnRenderer/text")
                    .and_then(extract_text)
                {
                    if let Some(ms) = parse_duration_ms(&text) {
                        duration_ms = Some(ms);
                        break;
                    }
                }
            }
        }
    }

    let video_type = item
        .pointer("/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/watchEndpointMusicSupportedConfigs/watchEndpointMusicConfig/musicVideoType")
        .or_else(|| {
            item.pointer("/navigationEndpoint/watchEndpoint/watchEndpointMusicSupportedConfigs/watchEndpointMusicConfig/musicVideoType")
        })
        .or_else(|| {
            item.pointer("/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text/runs/0/navigationEndpoint/watchEndpoint/watchEndpointMusicSupportedConfigs/watchEndpointMusicConfig/musicVideoType")
        })
        .and_then(Value::as_str);
    if is_non_atv_video_type(video_type)
        || item.get("thumbnail").is_some_and(has_widescreen_thumbnail)
    {
        is_video = true;
    }

    let artist = if artists.is_empty() {
        String::new()
    } else {
        artists
            .iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };

    let thumbnail_url = item.get("thumbnail").and_then(extract_best_thumbnail);

    Some(Track {
        video_id,
        title,
        artist,
        artists,
        album_id,
        album_name,
        duration_ms,
        thumbnail_url,
        is_video,
        is_explicit: has_explicit_badge(item),
        queue_tier: QueueTier::Context,
        queue_entry_id: None,
        playback_source: Some("YouTube Music".to_string()),
    })
}

/// Parses a `musicTwoRowItemRenderer` (used in Home Feed carousels).
pub fn parse_two_row_item(item: &Value) -> Option<Track> {
    let video_id = item
        .pointer("/navigationEndpoint/watchEndpoint/videoId")
        .or_else(|| {
            item.pointer("/thumbnailOverlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId")
        })
        .and_then(Value::as_str)?
        .trim()
        .to_string();

    if video_id.is_empty() {
        return None;
    }

    let title = item
        .get("title")
        .and_then(extract_text)
        .unwrap_or_else(|| video_id.clone());

    let mut artists = Vec::new();
    if let Some(runs) = item.pointer("/subtitle/runs").and_then(Value::as_array) {
        for run in runs {
            let text = run.get("text").and_then(Value::as_str).unwrap_or("").trim();
            if text.is_empty() || text == "•" || text == "·" || text == "," || text == "&" {
                continue;
            }
            if text.eq_ignore_ascii_case("Song")
                || text.eq_ignore_ascii_case("Video")
                || text.contains("views")
                || text.contains("plays")
            {
                continue;
            }
            let browse_id = run
                .pointer("/navigationEndpoint/browseEndpoint/browseId")
                .and_then(Value::as_str)
                .map(str::to_string);
            artists.push(ArtistRef {
                name: text.to_string(),
                browse_id,
            });
        }
    }

    let artist = artists
        .iter()
        .map(|a| a.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");

    let video_type = item
        .pointer("/navigationEndpoint/watchEndpoint/watchEndpointMusicSupportedConfigs/watchEndpointMusicConfig/musicVideoType")
        .or_else(|| {
            item.pointer("/thumbnailOverlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/watchEndpointMusicSupportedConfigs/watchEndpointMusicConfig/musicVideoType")
        })
        .and_then(Value::as_str);
    let is_video = is_non_atv_video_type(video_type)
        || item
            .get("thumbnailRenderer")
            .is_some_and(has_widescreen_thumbnail)
        || item.get("thumbnail").is_some_and(has_widescreen_thumbnail)
        || item
            .pointer("/subtitle/runs")
            .and_then(Value::as_array)
            .is_some_and(|runs| {
                runs.iter().any(|r| {
                    r.get("text")
                        .and_then(Value::as_str)
                        .is_some_and(|t| t.trim().eq_ignore_ascii_case("Video"))
                })
            });

    let thumbnail_url = item
        .get("thumbnailRenderer")
        .and_then(extract_best_thumbnail);

    Some(Track {
        video_id,
        title,
        artist,
        artists,
        album_id: None,
        album_name: None,
        duration_ms: None,
        thumbnail_url,
        is_video,
        is_explicit: has_explicit_badge(item),
        queue_tier: QueueTier::Context,
        queue_entry_id: None,
        playback_source: Some("YouTube Music".to_string()),
    })
}

/// Parses a `musicCardShelfRenderer` top result into a playable `Track` if it has a `videoId`.
fn parse_card_shelf(card: &Value) -> Option<Track> {
    let video_id = card
        .pointer("/title/runs/0/navigationEndpoint/watchEndpoint/videoId")
        .or_else(|| {
            card.pointer("/onTap/watchEndpoint/videoId")
        })
        .or_else(|| {
            card.pointer("/thumbnailOverlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId")
        })
        .and_then(Value::as_str)?
        .trim()
        .to_string();

    if video_id.is_empty() {
        return None;
    }

    let title = card
        .get("title")
        .and_then(extract_text)
        .unwrap_or_else(|| video_id.clone());

    let mut artists = Vec::new();
    let mut duration_ms = None;
    if let Some(runs) = card.pointer("/subtitle/runs").and_then(Value::as_array) {
        for run in runs {
            let text = run.get("text").and_then(Value::as_str).unwrap_or("").trim();
            if text.is_empty() || text == "•" || text == "·" || text == "," || text == "&" {
                continue;
            }
            if let Some(ms) = parse_duration_ms(text) {
                duration_ms = Some(ms);
                continue;
            }
            if text.eq_ignore_ascii_case("Song") || text.eq_ignore_ascii_case("Video") {
                continue;
            }
            let browse_id = run
                .pointer("/navigationEndpoint/browseEndpoint/browseId")
                .and_then(Value::as_str)
                .map(str::to_string);
            artists.push(ArtistRef {
                name: text.to_string(),
                browse_id,
            });
        }
    }

    let artist = artists
        .iter()
        .map(|a| a.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");

    let thumbnail_url = card.get("thumbnail").and_then(extract_best_thumbnail);

    Some(Track {
        video_id,
        title,
        artist,
        artists,
        album_id: None,
        album_name: None,
        duration_ms,
        thumbnail_url,
        is_video: false,
        is_explicit: has_explicit_badge(card),
        queue_tier: QueueTier::Context,
        queue_entry_id: None,
        playback_source: Some("YouTube Music".to_string()),
    })
}

fn extract_continuation(container: &Value) -> Option<String> {
    container
        .pointer("/continuations/0/nextContinuationData/continuation")
        .or_else(|| container.pointer("/continuations/0/nextRadioContinuationData/continuation"))
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn track_to_catalog_item(t: &Track) -> CatalogItem {
    CatalogItem {
        kind: CatalogItemKind::Song,
        id: t.video_id.clone(),
        title: t.title.clone(),
        subtitle: if t.artist.is_empty() {
            t.album_name.clone().unwrap_or_default()
        } else {
            t.artist.clone()
        },
        artists: t.artists.clone(),
        album_id: t.album_id.clone(),
        album_name: t.album_name.clone(),
        thumbnail_url: t.thumbnail_url.clone(),
        duration_ms: t.duration_ms,
        is_explicit: t.is_explicit.unwrap_or(false),
        is_video: t.is_video,
    }
}

fn classify_browse_kind(page_type: Option<&str>, browse_id: &str) -> Option<CatalogItemKind> {
    match page_type {
        Some("MUSIC_PAGE_TYPE_ALBUM") => Some(CatalogItemKind::Album),
        Some(
            "MUSIC_PAGE_TYPE_ARTIST"
            | "MUSIC_PAGE_TYPE_USER_CHANNEL"
            | "MUSIC_PAGE_TYPE_LIBRARY_ARTIST",
        ) => Some(CatalogItemKind::Artist),
        Some("MUSIC_PAGE_TYPE_PLAYLIST") => Some(CatalogItemKind::Playlist),
        _ => {
            if browse_id.starts_with("MPREb") {
                Some(CatalogItemKind::Album)
            } else if browse_id.starts_with("UC") {
                Some(CatalogItemKind::Artist)
            } else if browse_id.starts_with("VL")
                || browse_id.starts_with("PL")
                || browse_id.starts_with("RD")
            {
                Some(CatalogItemKind::Playlist)
            } else {
                None
            }
        }
    }
}

/// Parses a `musicTwoRowItemRenderer` into a `CatalogItem` (song, album, artist, or playlist).
pub fn parse_two_row_catalog_item(item: &Value) -> Option<CatalogItem> {
    if let Some(track) = parse_two_row_item(item) {
        if !track.is_video {
            return Some(track_to_catalog_item(&track));
        }
        return None;
    }

    let browse_ep = item.pointer("/navigationEndpoint/browseEndpoint")?;
    let browse_id = browse_ep.get("browseId").and_then(Value::as_str)?.trim();
    if browse_id.is_empty() {
        return None;
    }
    let page_type = browse_ep
        .pointer("/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType")
        .and_then(Value::as_str);
    let kind = classify_browse_kind(page_type, browse_id)?;

    let title = item
        .get("title")
        .and_then(extract_text)
        .unwrap_or_else(|| browse_id.to_string());
    let subtitle = item
        .get("subtitle")
        .and_then(extract_text)
        .unwrap_or_default();

    let mut artists = Vec::new();
    if let Some(runs) = item.pointer("/subtitle/runs").and_then(Value::as_array) {
        for run in runs {
            let text = run.get("text").and_then(Value::as_str).unwrap_or("").trim();
            if text.is_empty() || text == "•" || text == "·" || text == "," || text == "&" {
                continue;
            }
            let artist_id = run
                .pointer("/navigationEndpoint/browseEndpoint/browseId")
                .and_then(Value::as_str);
            let run_page_type = run
                .pointer("/navigationEndpoint/browseEndpoint/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType")
                .and_then(Value::as_str);
            if run_page_type == Some("MUSIC_PAGE_TYPE_ARTIST")
                || artist_id.is_some_and(|id| id.starts_with("UC"))
            {
                artists.push(ArtistRef {
                    name: text.to_string(),
                    browse_id: artist_id.map(str::to_string),
                });
            }
        }
    }

    let thumbnail_url = item
        .get("thumbnailRenderer")
        .or_else(|| item.get("thumbnail"))
        .and_then(extract_best_thumbnail);

    Some(CatalogItem {
        kind,
        id: browse_id.to_string(),
        title,
        subtitle,
        artists,
        album_id: if kind == CatalogItemKind::Album {
            Some(browse_id.to_string())
        } else {
            None
        },
        album_name: None,
        thumbnail_url,
        duration_ms: None,
        is_explicit: has_explicit_badge(item).unwrap_or(false),
        is_video: false,
    })
}

/// Parses a `musicResponsiveListItemRenderer` that represents an Album or Artist (e.g. in Search).
pub fn parse_responsive_catalog_item(item: &Value) -> Option<CatalogItem> {
    let browse_ep = item.pointer("/navigationEndpoint/browseEndpoint")?;
    let raw_id = browse_ep.get("browseId").and_then(Value::as_str)?.trim();
    if raw_id.is_empty() {
        return None;
    }
    let browse_id = raw_id.strip_prefix("MPLA").unwrap_or(raw_id);
    let page_type = browse_ep
        .pointer("/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType")
        .and_then(Value::as_str);
    let kind = classify_browse_kind(page_type, browse_id)?;

    let flex_columns = item.get("flexColumns").and_then(Value::as_array);
    let title = flex_columns
        .and_then(|cols| cols.first())
        .and_then(|c| c.pointer("/musicResponsiveListItemFlexColumnRenderer/text"))
        .and_then(extract_text)
        .unwrap_or_else(|| browse_id.to_string());

    let subtitle = flex_columns
        .and_then(|cols| cols.get(1))
        .and_then(|c| c.pointer("/musicResponsiveListItemFlexColumnRenderer/text"))
        .and_then(extract_text)
        .unwrap_or_default();

    let mut artists = Vec::new();
    if let Some(runs) = flex_columns
        .and_then(|cols| cols.get(1))
        .and_then(|c| c.pointer("/musicResponsiveListItemFlexColumnRenderer/text/runs"))
        .and_then(Value::as_array)
    {
        for run in runs {
            let text = run.get("text").and_then(Value::as_str).unwrap_or("").trim();
            if text.is_empty() || text == "•" || text == "·" || text == "," || text == "&" {
                continue;
            }
            let artist_id = run
                .pointer("/navigationEndpoint/browseEndpoint/browseId")
                .and_then(Value::as_str);
            let run_page_type = run
                .pointer("/navigationEndpoint/browseEndpoint/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType")
                .and_then(Value::as_str);
            if run_page_type == Some("MUSIC_PAGE_TYPE_ARTIST")
                || artist_id.is_some_and(|id| id.starts_with("UC"))
            {
                artists.push(ArtistRef {
                    name: text.to_string(),
                    browse_id: artist_id.map(str::to_string),
                });
            }
        }
    }

    let thumbnail_url = item.get("thumbnail").and_then(extract_best_thumbnail);

    Some(CatalogItem {
        kind,
        id: browse_id.to_string(),
        title,
        subtitle,
        artists,
        album_id: if kind == CatalogItemKind::Album {
            Some(browse_id.to_string())
        } else {
            None
        },
        album_name: None,
        thumbnail_url,
        duration_ms: None,
        is_explicit: has_explicit_badge(item).unwrap_or(false),
        is_video: false,
    })
}

fn infer_shelf_layout(items: &[CatalogItem], from_list: bool) -> String {
    if items.is_empty() {
        return "square".to_string();
    }
    if from_list && items.iter().all(|i| i.kind == CatalogItemKind::Song) {
        return "tracks".to_string();
    }
    if items.iter().all(|i| i.kind == CatalogItemKind::Artist) {
        return "circle".to_string();
    }
    "square".to_string()
}

/// Parses YouTube Music `browse` (`FEmusic_home`) JSON response into shelves and continuation token.
pub fn parse_home_feed(root: &Value) -> HomeFeed {
    let section_list = root
        .pointer("/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer")
        .or_else(|| root.pointer("/continuationContents/sectionListContinuation"));

    let mut shelves = Vec::new();
    let continuation = section_list.and_then(extract_continuation);

    if let Some(sections) = section_list
        .and_then(|s| s.get("contents"))
        .and_then(Value::as_array)
    {
        for section in sections {
            if let Some(carousel) = section.get("musicCarouselShelfRenderer") {
                let title = carousel
                    .pointer("/header/musicCarouselShelfBasicHeaderRenderer/title")
                    .and_then(extract_text)
                    .unwrap_or_else(|| "Recommended".to_string());
                let lower = title.to_ascii_lowercase();
                if lower.contains("podcast") {
                    continue;
                }
                let mut tracks = Vec::new();
                let mut catalog_items = Vec::new();
                let mut from_list = false;
                if let Some(items) = carousel.get("contents").and_then(Value::as_array) {
                    from_list = items
                        .first()
                        .is_some_and(|i| i.get("musicResponsiveListItemRenderer").is_some());
                    for item in items {
                        if let Some(resp) = item.get("musicResponsiveListItemRenderer") {
                            if let Some(t) = parse_responsive_list_item(resp) {
                                catalog_items.push(track_to_catalog_item(&t));
                                tracks.push(t);
                            } else if let Some(ci) = parse_responsive_catalog_item(resp) {
                                if matches!(
                                    ci.kind,
                                    CatalogItemKind::Album
                                        | CatalogItemKind::Artist
                                        | CatalogItemKind::Playlist
                                ) {
                                    catalog_items.push(ci);
                                }
                            }
                        } else if let Some(two_row) = item.get("musicTwoRowItemRenderer") {
                            if let Some(t) = parse_two_row_item(two_row) {
                                catalog_items.push(track_to_catalog_item(&t));
                                tracks.push(t);
                            } else if let Some(ci) = parse_two_row_catalog_item(two_row) {
                                if matches!(
                                    ci.kind,
                                    CatalogItemKind::Album
                                        | CatalogItemKind::Artist
                                        | CatalogItemKind::Playlist
                                ) {
                                    catalog_items.push(ci);
                                }
                            }
                        }
                    }
                }
                if !tracks.is_empty() || !catalog_items.is_empty() {
                    let layout = infer_shelf_layout(&catalog_items, from_list);
                    shelves.push(HomeShelf {
                        title,
                        tracks,
                        items: catalog_items,
                        layout,
                    });
                }
            } else if let Some(shelf) = section.get("musicShelfRenderer") {
                let title = shelf
                    .get("title")
                    .and_then(extract_text)
                    .unwrap_or_else(|| "Tracks".to_string());
                if title.to_ascii_lowercase().contains("podcast") {
                    continue;
                }
                let mut tracks = Vec::new();
                let mut catalog_items = Vec::new();
                if let Some(items) = shelf.get("contents").and_then(Value::as_array) {
                    for item in items {
                        if let Some(resp) = item.get("musicResponsiveListItemRenderer") {
                            if let Some(t) = parse_responsive_list_item(resp) {
                                catalog_items.push(track_to_catalog_item(&t));
                                tracks.push(t);
                            } else if let Some(ci) = parse_responsive_catalog_item(resp) {
                                if matches!(
                                    ci.kind,
                                    CatalogItemKind::Album
                                        | CatalogItemKind::Artist
                                        | CatalogItemKind::Playlist
                                ) {
                                    catalog_items.push(ci);
                                }
                            }
                        }
                    }
                }
                if !tracks.is_empty() || !catalog_items.is_empty() {
                    let layout = infer_shelf_layout(&catalog_items, true);
                    shelves.push(HomeShelf {
                        title,
                        tracks,
                        items: catalog_items,
                        layout,
                    });
                }
            }
        }
    }

    HomeFeed {
        shelves,
        continuation,
    }
}

/// Parses a `musicCarouselShelfRenderer` into a `CatalogShelf` (used on Album & Artist pages).
fn parse_carousel_catalog_shelf(carousel: &Value) -> Option<CatalogShelf> {
    let title = carousel
        .pointer("/header/musicCarouselShelfBasicHeaderRenderer/title")
        .and_then(extract_text)?;
    let lower = title.to_ascii_lowercase();
    if lower.contains("video") || lower.contains("live performance") || lower.contains("podcast") {
        return None;
    }

    let mut items = Vec::new();
    let mut from_list = false;
    if let Some(raw_items) = carousel.get("contents").and_then(Value::as_array) {
        from_list = raw_items
            .first()
            .is_some_and(|i| i.get("musicResponsiveListItemRenderer").is_some());
        for entry in raw_items {
            if let Some(two_row) = entry.get("musicTwoRowItemRenderer") {
                if let Some(ci) = parse_two_row_catalog_item(two_row) {
                    items.push(ci);
                }
            } else if let Some(resp) = entry.get("musicResponsiveListItemRenderer") {
                if let Some(t) = parse_responsive_list_item(resp) {
                    if !t.is_video {
                        items.push(track_to_catalog_item(&t));
                    }
                } else if let Some(ci) = parse_responsive_catalog_item(resp) {
                    items.push(ci);
                }
            }
        }
    }

    if items.is_empty() {
        return None;
    }

    let layout = infer_shelf_layout(&items, from_list);
    Some(CatalogShelf {
        title,
        layout,
        items,
    })
}

/// Parses YouTube Music `browse(<album_browse_id>)` into an `AlbumDetail`.
pub fn parse_album_detail(browse_id: &str, root: &Value) -> AlbumDetail {
    let header = root
        .pointer("/contents/twoColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents/0/musicResponsiveHeaderRenderer")
        .or_else(|| root.pointer("/header/musicDetailHeaderRenderer"))
        .or_else(|| root.pointer("/header/musicResponsiveHeaderRenderer"));

    let title = header
        .and_then(|h| h.get("title"))
        .and_then(extract_text)
        .unwrap_or_else(|| "Album".to_string());
    let subtitle = header
        .and_then(|h| h.get("subtitle"))
        .and_then(extract_text)
        .unwrap_or_default();
    let meta = header
        .and_then(|h| h.get("secondSubtitle"))
        .and_then(extract_text)
        .unwrap_or_default();
    let description = header
        .and_then(|h| {
            h.pointer("/description/musicDescriptionShelfRenderer/description")
                .or_else(|| h.get("description"))
        })
        .and_then(extract_text);
    let thumbnail_url = header
        .and_then(|h| h.get("thumbnail"))
        .and_then(extract_best_thumbnail);

    let is_explicit = header
        .and_then(|h| h.get("subtitleBadge").or_else(|| h.get("badges")))
        .and_then(Value::as_array)
        .is_some_and(|badges| {
            badges.iter().any(|b| {
                b.pointer("/musicInlineBadgeRenderer/icon/iconType")
                    .and_then(Value::as_str)
                    == Some("MUSIC_EXPLICIT_BADGE")
            })
        });

    let mut artists = Vec::new();
    if let Some(runs) = header
        .and_then(|h| {
            h.pointer("/straplineTextOne/runs")
                .or_else(|| h.pointer("/subtitle/runs"))
        })
        .and_then(Value::as_array)
    {
        for run in runs {
            let text = run.get("text").and_then(Value::as_str).unwrap_or("").trim();
            if text.is_empty()
                || text == "•"
                || text == "·"
                || text == ","
                || text == "&"
                || text.eq_ignore_ascii_case("Album")
                || text.eq_ignore_ascii_case("Single")
                || text.eq_ignore_ascii_case("EP")
                || text.parse::<u32>().is_ok()
            {
                continue;
            }
            let artist_id = run
                .pointer("/navigationEndpoint/browseEndpoint/browseId")
                .and_then(Value::as_str)
                .map(str::to_string);
            artists.push(ArtistRef {
                name: text.to_string(),
                browse_id: artist_id,
            });
        }
    }

    let artist_display = artists
        .iter()
        .map(|a| a.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");

    let sections = root
        .pointer("/contents/twoColumnBrowseResultsRenderer/secondaryContents/sectionListRenderer/contents")
        .or_else(|| {
            root.pointer("/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents")
        })
        .and_then(Value::as_array);

    let mut tracks = Vec::new();
    let mut more_shelves = Vec::new();

    if let Some(sections) = sections {
        for section in sections {
            if let Some(shelf) = section.get("musicShelfRenderer") {
                if let Some(items) = shelf.get("contents").and_then(Value::as_array) {
                    for item in items {
                        if let Some(resp) = item.get("musicResponsiveListItemRenderer") {
                            if let Some(mut t) = parse_responsive_list_item(resp) {
                                // Album tracks often omit their own artwork, album metadata, and primary artist.
                                if t.thumbnail_url.is_none() {
                                    t.thumbnail_url = thumbnail_url.clone();
                                }
                                if t.album_id.is_none() {
                                    t.album_id = Some(browse_id.to_string());
                                }
                                if t.album_name.is_none() {
                                    t.album_name = Some(title.clone());
                                }
                                if t.artists.is_empty() && !artists.is_empty() {
                                    t.artists = artists.clone();
                                    t.artist = artist_display.clone();
                                }
                                t.playback_source = Some(title.clone());
                                tracks.push(t);
                            }
                        }
                    }
                }
            } else if let Some(carousel) = section.get("musicCarouselShelfRenderer") {
                if let Some(shelf) = parse_carousel_catalog_shelf(carousel) {
                    more_shelves.push(shelf);
                }
            }
        }
    }

    AlbumDetail {
        id: browse_id.to_string(),
        title,
        subtitle,
        meta,
        description,
        thumbnail_url,
        artists,
        is_explicit,
        tracks,
        more_shelves,
    }
}

/// Parses YouTube Music `browse(<artist_browse_id>)` into an `ArtistDetail`.
pub fn parse_artist_detail(browse_id: &str, root: &Value) -> ArtistDetail {
    let header = root
        .pointer("/header/musicImmersiveHeaderRenderer")
        .or_else(|| root.pointer("/header/musicVisualHeaderRenderer"));

    let name = header
        .and_then(|h| h.get("title"))
        .and_then(extract_text)
        .unwrap_or_else(|| "Artist".to_string());
    let description = header
        .and_then(|h| h.get("description"))
        .and_then(extract_text);
    let hero_image = header
        .and_then(|h| h.get("thumbnail").or_else(|| h.get("foregroundThumbnail")))
        .and_then(extract_best_thumbnail);
    let audience = header
        .and_then(|h| {
            h.get("monthlyListenerCount")
                .or_else(|| {
                    h.pointer(
                        "/subscriptionButton/subscribeButtonRenderer/longSubscriberCountText",
                    )
                })
                .or_else(|| {
                    h.pointer("/subscriptionButton/subscribeButtonRenderer/subscriberCountText")
                })
        })
        .and_then(extract_text);

    let sections = root
        .pointer("/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents")
        .and_then(Value::as_array);

    let mut top_songs = Vec::new();
    let mut shelves = Vec::new();
    let mut fallback_description = description;

    if let Some(sections) = sections {
        for section in sections {
            if let Some(shelf) = section.get("musicShelfRenderer") {
                if let Some(items) = shelf.get("contents").and_then(Value::as_array) {
                    for item in items {
                        if let Some(resp) = item.get("musicResponsiveListItemRenderer") {
                            if let Some(mut t) = parse_responsive_list_item(resp) {
                                if !t.is_video {
                                    if t.artists.is_empty() {
                                        t.artists.push(ArtistRef {
                                            name: name.clone(),
                                            browse_id: Some(browse_id.to_string()),
                                        });
                                        t.artist = name.clone();
                                    }
                                    t.playback_source = Some(format!("{name}: Top Songs"));
                                    top_songs.push(t);
                                }
                            }
                        }
                    }
                }
            } else if let Some(carousel) = section.get("musicCarouselShelfRenderer") {
                if let Some(shelf) = parse_carousel_catalog_shelf(carousel) {
                    shelves.push(shelf);
                }
            } else if fallback_description.is_none() {
                if let Some(desc) = section
                    .pointer("/musicDescriptionShelfRenderer/description")
                    .and_then(extract_text)
                {
                    fallback_description = Some(desc);
                }
            }
        }
    }

    ArtistDetail {
        id: browse_id.to_string(),
        name,
        description: fallback_description,
        hero_image,
        audience,
        top_songs,
        shelves,
    }
}

/// Parses YouTube Music `search` JSON response into songs, albums, artists, and playlists.
pub fn parse_search_catalog(root: &Value) -> SearchCatalogResult {
    let tracks = parse_search_results(root);
    let mut albums = Vec::new();
    let mut artists = Vec::new();
    let mut playlists = Vec::new();
    let mut seen_albums = std::collections::HashSet::new();
    let mut seen_artists = std::collections::HashSet::new();
    let mut seen_playlists = std::collections::HashSet::new();

    let sections = root
        .pointer("/contents/tabbedSearchResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents")
        .or_else(|| root.pointer("/contents/sectionListRenderer/contents"))
        .or_else(|| root.pointer("/continuationContents/musicShelfContinuation/contents"))
        .and_then(Value::as_array);

    if let Some(sections) = sections {
        for section in sections {
            if let Some(card) = section.get("musicCardShelfRenderer") {
                // Top result card can be an artist, album, or playlist.
                if let Some(ep) = card
                    .pointer("/title/runs/0/navigationEndpoint/browseEndpoint")
                    .or_else(|| card.pointer("/onTap/browseEndpoint"))
                {
                    if let Some(browse_id) = ep.get("browseId").and_then(Value::as_str) {
                        let page_type = ep
                            .pointer("/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType")
                            .and_then(Value::as_str);
                        if let Some(kind) = classify_browse_kind(page_type, browse_id) {
                            let ci = CatalogItem {
                                kind,
                                id: browse_id.to_string(),
                                title: card
                                    .get("title")
                                    .and_then(extract_text)
                                    .unwrap_or_else(|| browse_id.to_string()),
                                subtitle: card
                                    .get("subtitle")
                                    .and_then(extract_text)
                                    .unwrap_or_default(),
                                artists: Vec::new(),
                                album_id: if kind == CatalogItemKind::Album {
                                    Some(browse_id.to_string())
                                } else {
                                    None
                                },
                                album_name: None,
                                thumbnail_url: card
                                    .get("thumbnail")
                                    .and_then(extract_best_thumbnail),
                                duration_ms: None,
                                is_explicit: has_explicit_badge(card).unwrap_or(false),
                                is_video: false,
                            };
                            match kind {
                                CatalogItemKind::Album if seen_albums.insert(ci.id.clone()) => {
                                    albums.push(ci)
                                }
                                CatalogItemKind::Artist if seen_artists.insert(ci.id.clone()) => {
                                    artists.push(ci)
                                }
                                CatalogItemKind::Playlist
                                    if seen_playlists.insert(ci.id.clone()) =>
                                {
                                    playlists.push(ci)
                                }
                                _ => {}
                            }
                        }
                    }
                }
            } else if let Some(shelf) = section.get("musicShelfRenderer") {
                if let Some(contents) = shelf.get("contents").and_then(Value::as_array) {
                    for item in contents {
                        if let Some(resp) = item.get("musicResponsiveListItemRenderer") {
                            if let Some(ci) = parse_responsive_catalog_item(resp) {
                                match ci.kind {
                                    CatalogItemKind::Album
                                        if seen_albums.insert(ci.id.clone()) =>
                                    {
                                        albums.push(ci)
                                    }
                                    CatalogItemKind::Artist
                                        if seen_artists.insert(ci.id.clone()) =>
                                    {
                                        artists.push(ci)
                                    }
                                    CatalogItemKind::Playlist
                                        if seen_playlists.insert(ci.id.clone()) =>
                                    {
                                        playlists.push(ci)
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    SearchCatalogResult {
        tracks,
        albums,
        artists,
        playlists,
    }
}

/// Parses YouTube Music `music/get_search_suggestions` response into query completions and instant items.
pub fn parse_search_suggestions(root: &Value) -> SearchSuggestions {
    let mut queries = Vec::new();
    let mut items = Vec::new();
    let mut seen_queries = std::collections::HashSet::new();
    let mut seen_items = std::collections::HashSet::new();

    let Some(sections) = root.get("contents").and_then(Value::as_array) else {
        return SearchSuggestions::default();
    };

    for section in sections {
        let Some(contents) = section
            .pointer("/searchSuggestionsSectionRenderer/contents")
            .and_then(Value::as_array)
        else {
            continue;
        };

        for entry in contents {
            if let Some(sug) = entry.get("searchSuggestionRenderer") {
                let mut typed = String::new();
                let mut rest = String::new();
                if let Some(runs) = sug.pointer("/suggestion/runs").and_then(Value::as_array) {
                    for run in runs {
                        let text_part = run.get("text").and_then(Value::as_str).unwrap_or("");
                        if run.get("bold").and_then(Value::as_bool).unwrap_or(false) {
                            typed.push_str(text_part);
                        } else {
                            rest.push_str(text_part);
                        }
                    }
                }
                let fallback_query = sug
                    .pointer("/navigationEndpoint/searchEndpoint/query")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let combined = format!("{typed}{rest}");
                let full_text = if !combined.trim().is_empty() {
                    combined
                } else {
                    fallback_query.to_string()
                };
                if !full_text.is_empty() && seen_queries.insert(full_text.to_lowercase()) {
                    queries.push(SearchSuggestionQuery {
                        text: full_text,
                        typed,
                        rest,
                    });
                }
            } else if let Some(resp) = entry.get("musicResponsiveListItemRenderer") {
                if let Some(track) = parse_responsive_list_item(resp) {
                    if !track.is_video && seen_items.insert(track.video_id.clone()) {
                        items.push(track_to_catalog_item(&track));
                    }
                } else if let Some(ci) = parse_responsive_catalog_item(resp) {
                    if seen_items.insert(ci.id.clone()) {
                        items.push(ci);
                    }
                }
            }
        }
    }

    SearchSuggestions { queries, items }
}

/// Parses a `musicTwoRowItemRenderer` inside the Explore feed (`FEmusic_explore`),
/// preserving music video items instead of filtering them out.
fn parse_explore_two_row_item(item: &Value, force_video: bool) -> Option<CatalogItem> {
    if let Some(mut track) = parse_two_row_item(item) {
        if force_video {
            track.is_video = true;
        }
        return Some(track_to_catalog_item(&track));
    }
    parse_two_row_catalog_item(item)
}

/// Parses a `musicCarouselShelfRenderer` inside `FEmusic_explore`.
/// Unlike `parse_carousel_catalog_shelf`, this retains Trending video/live entries
/// and parses "New music videos" shelves with `layout: "video"`.
fn parse_explore_carousel_shelf(carousel: &Value) -> Option<CatalogShelf> {
    let title = carousel
        .pointer("/header/musicCarouselShelfBasicHeaderRenderer/title")
        .and_then(extract_text)?;
    let lower = title.to_ascii_lowercase();
    if lower.contains("podcast") || lower.contains("episode") {
        return None;
    }

    let is_video_shelf = lower.contains("video");
    let mut items = Vec::new();
    let mut from_list = false;
    if let Some(raw_items) = carousel.get("contents").and_then(Value::as_array) {
        from_list = raw_items
            .first()
            .is_some_and(|i| i.get("musicResponsiveListItemRenderer").is_some());
        for entry in raw_items {
            if let Some(two_row) = entry.get("musicTwoRowItemRenderer") {
                if let Some(ci) = parse_explore_two_row_item(two_row, is_video_shelf) {
                    items.push(ci);
                }
            } else if let Some(resp) = entry.get("musicResponsiveListItemRenderer") {
                if let Some(mut t) = parse_responsive_list_item(resp) {
                    if is_video_shelf {
                        t.is_video = true;
                    }
                    items.push(track_to_catalog_item(&t));
                } else if let Some(ci) = parse_responsive_catalog_item(resp) {
                    items.push(ci);
                }
            }
        }
    }

    if items.is_empty() {
        return None;
    }

    let layout = if is_video_shelf
        || (!from_list
            && items
                .iter()
                .all(|i| i.kind == CatalogItemKind::Song && i.is_video))
    {
        "video".to_string()
    } else {
        infer_shelf_layout(&items, from_list)
    };

    Some(CatalogShelf {
        title,
        layout,
        items,
    })
}

/// Parses YouTube Music `browse("FEmusic_explore")` into music discovery shelves
/// (New albums & singles, Trending, New music videos, etc.).
pub fn parse_explore_feed(root: &Value) -> Vec<CatalogShelf> {
    let sections = root
        .pointer("/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents")
        .and_then(Value::as_array);

    let Some(sections) = sections else {
        return Vec::new();
    };

    let mut shelves = Vec::new();
    for section in sections {
        if let Some(carousel) = section.get("musicCarouselShelfRenderer") {
            if let Some(shelf) = parse_explore_carousel_shelf(carousel) {
                shelves.push(shelf);
            }
        } else if let Some(shelf) = section.get("musicShelfRenderer") {
            let title = shelf
                .get("title")
                .and_then(extract_text)
                .unwrap_or_else(|| "Trending".to_string());
            let lower = title.to_ascii_lowercase();
            if lower.contains("podcast") || lower.contains("episode") {
                continue;
            }
            let is_video_shelf = lower.contains("video");
            let mut items = Vec::new();
            if let Some(contents) = shelf.get("contents").and_then(Value::as_array) {
                for entry in contents {
                    if let Some(resp) = entry.get("musicResponsiveListItemRenderer") {
                        if let Some(mut t) = parse_responsive_list_item(resp) {
                            if is_video_shelf {
                                t.is_video = true;
                            }
                            items.push(track_to_catalog_item(&t));
                        } else if let Some(ci) = parse_responsive_catalog_item(resp) {
                            items.push(ci);
                        }
                    }
                }
            }
            if !items.is_empty() {
                let layout = if is_video_shelf {
                    "video".to_string()
                } else {
                    infer_shelf_layout(&items, true)
                };
                shelves.push(CatalogShelf {
                    title,
                    layout,
                    items,
                });
            }
        }
    }

    shelves
}

/// Parses a Mood/Genre or general browse page (`FEmusic_moods_and_genres_category`, etc.).
pub fn parse_browse_category(root: &Value, fallback_title: &str) -> BrowseCategoryPage {
    let title = root
        .pointer("/header/musicHeaderRenderer/title")
        .or_else(|| root.pointer("/header/musicDetailHeaderRenderer/title"))
        .and_then(extract_text)
        .unwrap_or_else(|| fallback_title.to_string());

    let sections = root
        .pointer("/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents")
        .or_else(|| root.pointer("/contents/twoColumnBrowseResultsRenderer/secondaryContents/sectionListRenderer/contents"))
        .and_then(Value::as_array);

    let mut shelves = Vec::new();
    let mut tracks = Vec::new();

    if let Some(sections) = sections {
        for section in sections {
            if let Some(carousel) = section.get("musicCarouselShelfRenderer") {
                if let Some(shelf) = parse_carousel_catalog_shelf(carousel) {
                    shelves.push(shelf);
                }
            } else if let Some(grid) = section.get("gridRenderer") {
                let grid_title = grid
                    .pointer("/header/gridHeaderRenderer/title")
                    .and_then(extract_text)
                    .unwrap_or_else(|| title.clone());
                let mut items = Vec::new();
                if let Some(raw_items) = grid.get("items").and_then(Value::as_array) {
                    for entry in raw_items {
                        if let Some(two_row) = entry.get("musicTwoRowItemRenderer") {
                            if let Some(ci) = parse_two_row_catalog_item(two_row) {
                                items.push(ci);
                            }
                        }
                    }
                }
                if !items.is_empty() {
                    let layout = infer_shelf_layout(&items, false);
                    shelves.push(CatalogShelf {
                        title: grid_title,
                        layout,
                        items,
                    });
                }
            } else if let Some(shelf) = section
                .get("musicShelfRenderer")
                .or_else(|| section.get("musicPlaylistShelfRenderer"))
            {
                if let Some(contents) = shelf.get("contents").and_then(Value::as_array) {
                    for entry in contents {
                        if let Some(resp) = entry.get("musicResponsiveListItemRenderer") {
                            if let Some(t) = parse_responsive_list_item(resp) {
                                if !t.is_video {
                                    tracks.push(t);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    BrowseCategoryPage {
        title,
        shelves,
        tracks,
    }
}

/// Converts YouTube Music's ARGB 32-bit `leftStripeColor` integer into `#RRGGBB`.
fn stripe_color_to_hex(argb: u64) -> String {
    let r = (argb >> 16) & 0xFF;
    let g = (argb >> 8) & 0xFF;
    let b = argb & 0xFF;
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Parses YouTube Music `browse("FEmusic_moods_and_genres")` into category groups.
pub fn parse_moods_and_genres(root: &Value) -> Vec<MoodCategoryGroup> {
    let sections = root
        .pointer("/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents")
        .and_then(Value::as_array);

    let Some(sections) = sections else {
        return Vec::new();
    };

    let mut groups = Vec::new();
    for section in sections {
        let Some(grid) = section.get("gridRenderer") else {
            continue;
        };
        let title = grid
            .pointer("/header/gridHeaderRenderer/title")
            .and_then(extract_text)
            .unwrap_or_else(|| "Browse Categories".to_string());

        let normalized_title = title.trim();
        if normalized_title.eq_ignore_ascii_case("for you")
            || normalized_title.eq_ignore_ascii_case("untuk anda")
        {
            continue;
        }

        let mut items = Vec::new();
        if let Some(raw_items) = grid.get("items").and_then(Value::as_array) {
            for item in raw_items {
                let Some(btn) = item.get("musicNavigationButtonRenderer") else {
                    continue;
                };
                let Some(label) = btn.get("buttonText").and_then(extract_text) else {
                    continue;
                };
                let color = btn
                    .pointer("/solid/leftStripeColor")
                    .and_then(Value::as_u64)
                    .map(stripe_color_to_hex)
                    .unwrap_or_else(|| "#5e5ce6".to_string());
                let browse_id = btn
                    .pointer("/clickCommand/browseEndpoint/browseId")
                    .and_then(Value::as_str)
                    .unwrap_or("FEmusic_moods_and_genres_category")
                    .to_string();
                let params = btn
                    .pointer("/clickCommand/browseEndpoint/params")
                    .and_then(Value::as_str)
                    .map(str::to_string);

                items.push(MoodCategory {
                    title: label,
                    color,
                    browse_id,
                    params,
                    thumbnail_url: None,
                });
            }
        }

        if !items.is_empty() {
            groups.push(MoodCategoryGroup { title, items });
        }
    }

    groups
}

/// Normalizes a Google CDN thumbnail URL (`googleusercontent.com` / `ggpht.com`) to a crisp
/// `=w544-h544-l90-rj` square cover for Moods & Genres tiles. Non-Google URLs (such as wide
/// `i.ytimg.com` stills) are returned unchanged.
pub fn normalize_category_thumbnail_url(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let is_google_cdn = trimmed.contains("googleusercontent.com") || trimmed.contains("ggpht.com");
    if !is_google_cdn {
        return trimmed.to_string();
    }
    let last_slash = trimmed.rfind('/').unwrap_or(0);
    if let Some(eq_offset) = trimmed[last_slash..].rfind('=') {
        let eq_pos = last_slash + eq_offset;
        format!("{}=w544-h544-l90-rj", &trimmed[..eq_pos])
    } else {
        format!("{trimmed}=w544-h544-l90-rj")
    }
}

/// Extracts the first usable high-resolution cover artwork from a parsed Mood/Genre category
/// browse page (`FEmusic_moods_and_genres_category`), checking shelves/playlists first and
/// falling back to tracks (matching upstream `firstBrowseArtwork`).
pub fn extract_first_category_thumbnail(page: &BrowseCategoryPage) -> Option<String> {
    for shelf in &page.shelves {
        for item in &shelf.items {
            if let Some(url) = item.thumbnail_url.as_deref() {
                let normalized = normalize_category_thumbnail_url(url);
                if !normalized.is_empty() {
                    return Some(normalized);
                }
            }
        }
    }
    for track in &page.tracks {
        if let Some(url) = track.thumbnail_url.as_deref() {
            let normalized = normalize_category_thumbnail_url(url);
            if !normalized.is_empty() {
                return Some(normalized);
            }
        }
    }
    None
}

/// Parses YouTube Music `search` JSON response into playable audio tracks (excluding YouTube Videos).
pub fn parse_search_results(root: &Value) -> Vec<Track> {
    let mut tracks = Vec::new();
    let mut seen_ids = std::collections::HashSet::new();

    let sections = root
        .pointer("/contents/tabbedSearchResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents")
        .or_else(|| root.pointer("/contents/sectionListRenderer/contents"))
        .or_else(|| root.pointer("/continuationContents/musicShelfContinuation/contents"))
        .and_then(Value::as_array);

    let Some(sections) = sections else {
        return tracks;
    };

    for section in sections {
        if let Some(card) = section.get("musicCardShelfRenderer") {
            if let Some(t) = parse_card_shelf(card) {
                if !t.is_video && seen_ids.insert(t.video_id.clone()) {
                    tracks.push(t);
                }
            }
            if let Some(contents) = card.get("contents").and_then(Value::as_array) {
                for item in contents {
                    if let Some(resp) = item.get("musicResponsiveListItemRenderer") {
                        if let Some(t) = parse_responsive_list_item(resp) {
                            if !t.is_video && seen_ids.insert(t.video_id.clone()) {
                                tracks.push(t);
                            }
                        }
                    }
                }
            }
        } else if let Some(shelf) = section.get("musicShelfRenderer") {
            // Skip non-music shelves such as YouTube Videos, Podcasts, or Episodes.
            let shelf_title = shelf
                .get("title")
                .and_then(extract_text)
                .unwrap_or_default()
                .to_ascii_lowercase();
            if shelf_title.contains("video")
                || shelf_title.contains("podcast")
                || shelf_title.contains("episode")
            {
                continue;
            }
            if let Some(contents) = shelf.get("contents").and_then(Value::as_array) {
                for item in contents {
                    if let Some(resp) = item.get("musicResponsiveListItemRenderer") {
                        if let Some(t) = parse_responsive_list_item(resp) {
                            if !t.is_video && seen_ids.insert(t.video_id.clone()) {
                                tracks.push(t);
                            }
                        }
                    }
                }
            }
        } else if let Some(resp) = section.get("musicResponsiveListItemRenderer") {
            if let Some(t) = parse_responsive_list_item(resp) {
                if !t.is_video && seen_ids.insert(t.video_id.clone()) {
                    tracks.push(t);
                }
            }
        }
    }

    tracks
}

/// Parses a `playlistPanelVideoRenderer` from a `next` watch queue response.
fn parse_playlist_panel_video(item: &Value) -> Option<Track> {
    let video_id = item
        .get("videoId")
        .and_then(Value::as_str)?
        .trim()
        .to_string();
    if video_id.is_empty() {
        return None;
    }

    let title = item
        .get("title")
        .and_then(extract_text)
        .unwrap_or_else(|| video_id.clone());

    let mut artists = Vec::new();
    let mut album_id = None;
    let mut album_name = None;

    if let Some(runs) = item
        .pointer("/longBylineText/runs")
        .or_else(|| item.pointer("/shortBylineText/runs"))
        .and_then(Value::as_array)
    {
        for run in runs {
            let text = run.get("text").and_then(Value::as_str).unwrap_or("").trim();
            if text.is_empty() || text == "•" || text == "·" || text == "," || text == "&" {
                continue;
            }
            let browse_id = run
                .pointer("/navigationEndpoint/browseEndpoint/browseId")
                .and_then(Value::as_str);
            let page_type = run
                .pointer("/navigationEndpoint/browseEndpoint/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType")
                .and_then(Value::as_str);

            if page_type == Some("MUSIC_PAGE_TYPE_ALBUM")
                || browse_id.is_some_and(|id| id.starts_with("MPREb"))
            {
                album_name = Some(text.to_string());
                album_id = browse_id.map(str::to_string);
            } else if page_type == Some("MUSIC_PAGE_TYPE_ARTIST")
                || browse_id.is_some_and(|id| id.starts_with("UC"))
                || (artists.is_empty() && text.parse::<u32>().is_err())
            {
                artists.push(ArtistRef {
                    name: text.to_string(),
                    browse_id: browse_id.map(str::to_string),
                });
            }
        }
    }

    let artist = artists
        .iter()
        .map(|a| a.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");

    let duration_ms = item
        .get("lengthText")
        .and_then(extract_text)
        .and_then(|s| parse_duration_ms(&s));

    let thumbnail_url = item.get("thumbnail").and_then(extract_best_thumbnail);

    Some(Track {
        video_id,
        title,
        artist,
        artists,
        album_id,
        album_name,
        duration_ms,
        thumbnail_url,
        is_video: false,
        is_explicit: has_explicit_badge(item),
        queue_tier: QueueTier::Autoplay,
        queue_entry_id: None,
        playback_source: Some("YouTube Music".to_string()),
    })
}

/// Parses YouTube Music `next` JSON response into a `WatchQueue` (radio/up-next + lyrics tab).
pub fn parse_watch_queue(root: &Value) -> WatchQueue {
    let tabs = root
        .pointer("/contents/singleColumnMusicWatchNextResultsRenderer/tabbedRenderer/watchNextTabbedResultsRenderer/tabs")
        .and_then(Value::as_array);

    let mut playlist_id = None;
    let mut tracks = Vec::new();
    let mut lyrics_browse_id = None;
    let mut lyrics_params = None;
    let mut continuation = None;

    if let Some(tabs) = tabs {
        for tab in tabs {
            let Some(tr) = tab.get("tabRenderer") else {
                continue;
            };
            let title = tr.get("title").and_then(Value::as_str).unwrap_or("");
            if title.eq_ignore_ascii_case("Lyrics") {
                if let Some(ep) = tr.pointer("/endpoint/browseEndpoint") {
                    lyrics_browse_id = ep
                        .get("browseId")
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    lyrics_params = ep
                        .get("params")
                        .and_then(Value::as_str)
                        .map(str::to_string);
                }
            }

            if let Some(panel) = tr.pointer("/content/musicQueueRenderer/content/playlistPanelRenderer") {
                playlist_id = panel
                    .get("playlistId")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                continuation = extract_continuation(panel);

                if let Some(contents) = panel.get("contents").and_then(Value::as_array) {
                    for entry in contents {
                        if let Some(video) = entry.get("playlistPanelVideoRenderer") {
                            if let Some(t) = parse_playlist_panel_video(video) {
                                tracks.push(t);
                            }
                        } else if let Some(primary) = entry.pointer(
                            "/playlistPanelVideoWrapperRenderer/primaryRenderer/playlistPanelVideoRenderer",
                        ) {
                            if let Some(t) = parse_playlist_panel_video(primary) {
                                tracks.push(t);
                            }
                        }
                    }
                }
            }
        }
    }

    WatchQueue {
        playlist_id,
        tracks,
        lyrics_browse_id,
        lyrics_params,
        continuation,
    }
}

/// Parsed account profile metadata from `POST /youtubei/v1/account/account_menu`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountProfile {
    pub display_name: Option<String>,
    pub email: Option<String>,
    pub avatar_url: Option<String>,
}

/// Parses `POST /youtubei/v1/account/account_menu` to verify an active signed-in session
/// and extract the account's `display_name`, `email` / handle, and `avatar_url`.
///
/// Returns `None` if `activeAccountHeaderRenderer` is absent (session expired / anonymous).
pub fn parse_account_menu(root: &Value) -> Option<AccountProfile> {
    let header = root
        .get("actions")
        .and_then(Value::as_array)
        .and_then(|actions| {
            actions.iter().find_map(|action| {
                action.pointer(
                    "/openPopupAction/popup/multiPageMenuRenderer/header/activeAccountHeaderRenderer",
                )
            })
        })
        .or_else(|| {
            root.pointer(
                "/actions/0/openPopupAction/popup/multiPageMenuRenderer/header/activeAccountHeaderRenderer",
            )
        })?;

    let display_name = header.get("accountName").and_then(extract_text);
    let email = header
        .get("email")
        .or_else(|| header.get("channelHandle"))
        .and_then(extract_text);
    let avatar_url = header.get("accountPhoto").and_then(extract_best_thumbnail);

    Some(AccountProfile {
        display_name,
        email,
        avatar_url,
    })
}

/// Parses track lists from library / playlist browse responses (`FEmusic_liked_videos`, `VL...`).
pub fn parse_library_tracks(root: &Value) -> Vec<Track> {
    let mut tracks = Vec::new();
    let mut seen_ids = std::collections::HashSet::new();

    let candidate_section_lists = [
        root.pointer("/contents/twoColumnBrowseResultsRenderer/secondaryContents/sectionListRenderer/contents"),
        root.pointer("/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents"),
        root.pointer("/contents/twoColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents"),
        root.pointer("/continuationContents/musicPlaylistShelfContinuation/contents"),
        root.pointer("/continuationContents/musicShelfContinuation/contents"),
    ];

    for sections in candidate_section_lists
        .into_iter()
        .flatten()
        .filter_map(Value::as_array)
    {
        for section in sections {
            if let Some(shelf) = section
                .get("musicPlaylistShelfRenderer")
                .or_else(|| section.get("musicShelfRenderer"))
            {
                if let Some(contents) = shelf.get("contents").and_then(Value::as_array) {
                    for entry in contents {
                        if let Some(resp) = entry.get("musicResponsiveListItemRenderer") {
                            if let Some(track) = parse_responsive_list_item(resp) {
                                if seen_ids.insert(track.video_id.clone()) {
                                    tracks.push(track);
                                }
                            }
                        }
                    }
                }
            } else if let Some(resp) = section.get("musicResponsiveListItemRenderer") {
                if let Some(track) = parse_responsive_list_item(resp) {
                    if seen_ids.insert(track.video_id.clone()) {
                        tracks.push(track);
                    }
                }
            }
        }
    }

    tracks
}

/// Parses library collections (`FEmusic_liked_playlists`, `FEmusic_liked_albums`,
/// `FEmusic_library_corpus_track_artists`) into `CatalogItem` entries.
pub fn parse_library_items(root: &Value, expected_kind: CatalogItemKind) -> Vec<CatalogItem> {
    let mut items = Vec::new();
    let mut seen_ids = std::collections::HashSet::new();

    let candidate_section_lists = [
        root.pointer("/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents"),
        root.pointer("/contents/twoColumnBrowseResultsRenderer/secondaryContents/sectionListRenderer/contents"),
        root.pointer("/contents/twoColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents"),
    ];

    let mut push_item = |ci: CatalogItem| {
        if ci.kind == expected_kind && !ci.id.is_empty() && seen_ids.insert(ci.id.clone()) {
            items.push(ci);
        }
    };

    for sections in candidate_section_lists
        .into_iter()
        .flatten()
        .filter_map(Value::as_array)
    {
        for section in sections {
            if let Some(grid) = section.get("gridRenderer") {
                if let Some(raw_items) = grid.get("items").and_then(Value::as_array) {
                    for entry in raw_items {
                        if let Some(two_row) = entry.get("musicTwoRowItemRenderer") {
                            if let Some(ci) = parse_two_row_catalog_item(two_row) {
                                push_item(ci);
                            }
                        } else if let Some(resp) = entry.get("musicResponsiveListItemRenderer") {
                            if let Some(ci) = parse_responsive_catalog_item(resp) {
                                push_item(ci);
                            }
                        }
                    }
                }
            } else if let Some(shelf) = section.get("musicShelfRenderer") {
                if let Some(contents) = shelf.get("contents").and_then(Value::as_array) {
                    for entry in contents {
                        if let Some(resp) = entry.get("musicResponsiveListItemRenderer") {
                            if let Some(ci) = parse_responsive_catalog_item(resp) {
                                push_item(ci);
                            }
                        } else if let Some(two_row) = entry.get("musicTwoRowItemRenderer") {
                            if let Some(ci) = parse_two_row_catalog_item(two_row) {
                                push_item(ci);
                            }
                        }
                    }
                }
            } else if let Some(carousel) = section.get("musicCarouselShelfRenderer") {
                if let Some(contents) = carousel.get("contents").and_then(Value::as_array) {
                    for entry in contents {
                        if let Some(two_row) = entry.get("musicTwoRowItemRenderer") {
                            if let Some(ci) = parse_two_row_catalog_item(two_row) {
                                push_item(ci);
                            }
                        } else if let Some(resp) = entry.get("musicResponsiveListItemRenderer") {
                            if let Some(ci) = parse_responsive_catalog_item(resp) {
                                push_item(ci);
                            }
                        }
                    }
                }
            }
        }
    }

    items
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn test_parse_duration_ms() {
        assert_eq!(parse_duration_ms("3:45"), Some(225_000));
        assert_eq!(parse_duration_ms("1:02:03"), Some(3_723_000));
        assert_eq!(parse_duration_ms("invalid"), None);
    }

    #[test]
    fn test_parse_search_results() {
        let payload = json!({
            "contents": {
                "tabbedSearchResultsRenderer": {
                    "tabs": [{
                        "tabRenderer": {
                            "content": {
                                "sectionListRenderer": {
                                    "contents": [{
                                        "musicShelfRenderer": {
                                            "contents": [{
                                                "musicResponsiveListItemRenderer": {
                                                    "playlistItemData": { "videoId": "dQw4w9WgXcQ" },
                                                    "flexColumns": [
                                                        {
                                                            "musicResponsiveListItemFlexColumnRenderer": {
                                                                "text": { "runs": [{ "text": "Let Down" }] }
                                                            }
                                                        },
                                                        {
                                                            "musicResponsiveListItemFlexColumnRenderer": {
                                                                "text": {
                                                                    "runs": [
                                                                        { "text": "Song" },
                                                                        { "text": " • " },
                                                                        {
                                                                            "text": "Radiohead",
                                                                            "navigationEndpoint": {
                                                                                "browseEndpoint": { "browseId": "UCq19-LqvG35A-30oyAiPiqA" }
                                                                            }
                                                                        },
                                                                        { "text": " • " },
                                                                        {
                                                                            "text": "OK Computer",
                                                                            "navigationEndpoint": {
                                                                                "browseEndpoint": { "browseId": "MPREb_12345" }
                                                                            }
                                                                        },
                                                                        { "text": " • " },
                                                                        { "text": "4:59" }
                                                                    ]
                                                                }
                                                            }
                                                        }
                                                    ],
                                                    "thumbnail": {
                                                        "musicThumbnailRenderer": {
                                                            "thumbnail": {
                                                                "thumbnails": [
                                                                    { "url": "https://lh3.googleusercontent.com/a=w120-h120", "width": 120 },
                                                                    { "url": "https://lh3.googleusercontent.com/a=w480-h480", "width": 480 }
                                                                ]
                                                            }
                                                        }
                                                    }
                                                }
                                            }]
                                        }
                                    }]
                                }
                            }
                        }
                    }]
                }
            }
        });

        let tracks = parse_search_results(&payload);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].video_id, "dQw4w9WgXcQ");
        assert_eq!(tracks[0].title, "Let Down");
        assert_eq!(tracks[0].artist, "Radiohead");
        assert_eq!(tracks[0].album_name.as_deref(), Some("OK Computer"));
        assert_eq!(tracks[0].album_id.as_deref(), Some("MPREb_12345"));
        assert_eq!(tracks[0].duration_ms, Some(299_000));
        assert_eq!(
            tracks[0].thumbnail_url.as_deref(),
            Some("https://lh3.googleusercontent.com/a=w480-h480")
        );
    }

    #[test]
    fn test_parse_home_feed_and_watch_queue() {
        let home = json!({
            "contents": {
                "singleColumnBrowseResultsRenderer": {
                    "tabs": [{
                        "tabRenderer": {
                            "content": {
                                "sectionListRenderer": {
                                    "contents": [{
                                        "musicCarouselShelfRenderer": {
                                            "header": {
                                                "musicCarouselShelfBasicHeaderRenderer": {
                                                    "title": { "runs": [{ "text": "Quick picks" }] }
                                                }
                                            },
                                            "contents": [{
                                                "musicTwoRowItemRenderer": {
                                                    "title": { "runs": [{ "text": "Nude" }] },
                                                    "subtitle": { "runs": [{ "text": "Radiohead" }] },
                                                    "navigationEndpoint": {
                                                        "watchEndpoint": { "videoId": "BbWBRnDK_AE" }
                                                    }
                                                }
                                            }]
                                        }
                                    }],
                                    "continuations": [{
                                        "nextContinuationData": { "continuation": "CONT_TOKEN_1" }
                                    }]
                                }
                            }
                        }
                    }]
                }
            }
        });

        let feed = parse_home_feed(&home);
        assert_eq!(feed.shelves.len(), 1);
        assert_eq!(feed.shelves[0].title, "Quick picks");
        assert_eq!(feed.shelves[0].tracks[0].video_id, "BbWBRnDK_AE");
        assert_eq!(feed.continuation.as_deref(), Some("CONT_TOKEN_1"));

        let next_resp = json!({
            "contents": {
                "singleColumnMusicWatchNextResultsRenderer": {
                    "tabbedRenderer": {
                        "watchNextTabbedResultsRenderer": {
                            "tabs": [
                                {
                                    "tabRenderer": {
                                        "title": "Up next",
                                        "content": {
                                            "musicQueueRenderer": {
                                                "content": {
                                                    "playlistPanelRenderer": {
                                                        "playlistId": "RDAMVMBbWBRnDK_AE",
                                                        "contents": [{
                                                            "playlistPanelVideoRenderer": {
                                                                "videoId": "BbWBRnDK_AE",
                                                                "title": { "runs": [{ "text": "Nude" }] },
                                                                "longBylineText": { "runs": [{ "text": "Radiohead" }] },
                                                                "lengthText": { "runs": [{ "text": "4:15" }] }
                                                            }
                                                        }]
                                                    }
                                                }
                                            }
                                        }
                                    }
                                },
                                {
                                    "tabRenderer": {
                                        "title": "Lyrics",
                                        "endpoint": {
                                            "browseEndpoint": {
                                                "browseId": "MPLYt_123",
                                                "params": "LYRICS_PARAMS"
                                            }
                                        }
                                    }
                                }
                            ]
                        }
                    }
                }
            }
        });

        let queue = parse_watch_queue(&next_resp);
        assert_eq!(queue.playlist_id.as_deref(), Some("RDAMVMBbWBRnDK_AE"));
        assert_eq!(queue.tracks.len(), 1);
        assert_eq!(queue.tracks[0].duration_ms, Some(255_000));
        assert_eq!(queue.lyrics_browse_id.as_deref(), Some("MPLYt_123"));
        assert_eq!(queue.lyrics_params.as_deref(), Some("LYRICS_PARAMS"));
    }

    #[test]
    fn test_parse_search_suggestions_and_explore() {
        let sug_resp = json!({
            "contents": [
                {
                    "searchSuggestionsSectionRenderer": {
                        "contents": [
                            {
                                "searchSuggestionRenderer": {
                                    "suggestion": {
                                        "runs": [
                                            { "text": "radioh", "bold": true },
                                            { "text": "ead" }
                                        ]
                                    },
                                    "navigationEndpoint": {
                                        "searchEndpoint": { "query": "radiohead" }
                                    }
                                }
                            }
                        ]
                    }
                },
                {
                    "searchSuggestionsSectionRenderer": {
                        "contents": [
                            {
                                "musicResponsiveListItemRenderer": {
                                    "flexColumns": [
                                        { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Radiohead" }] } } },
                                        { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "206M monthly audience" }] } } }
                                    ],
                                    "navigationEndpoint": {
                                        "browseEndpoint": {
                                            "browseId": "UCr_iyUANcn9OX_yy9piYoLw",
                                            "browseEndpointContextSupportedConfigs": {
                                                "browseEndpointContextMusicConfig": { "pageType": "MUSIC_PAGE_TYPE_ARTIST" }
                                            }
                                        }
                                    }
                                }
                            },
                            {
                                "musicResponsiveListItemRenderer": {
                                    "overlay": {
                                        "musicItemThumbnailOverlayRenderer": {
                                            "content": {
                                                "musicPlayButtonRenderer": {
                                                    "playNavigationEndpoint": {
                                                        "watchEndpoint": { "videoId": "ZVgHPSyEIqk" }
                                                    }
                                                }
                                            }
                                        }
                                    },
                                    "flexColumns": [
                                        { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Let Down" }] } } },
                                        { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Song" }, { "text": " • " }, { "text": "Radiohead" }] } } }
                                    ]
                                }
                            }
                        ]
                    }
                }
            ]
        });

        let parsed = parse_search_suggestions(&sug_resp);
        assert_eq!(parsed.queries.len(), 1);
        assert_eq!(parsed.queries[0].text, "radiohead");
        assert_eq!(parsed.queries[0].typed, "radioh");
        assert_eq!(parsed.queries[0].rest, "ead");
        assert_eq!(parsed.items.len(), 2);
        assert_eq!(parsed.items[0].kind, CatalogItemKind::Artist);
        assert_eq!(parsed.items[1].kind, CatalogItemKind::Song);

        let explore_resp = json!({
            "contents": {
                "singleColumnBrowseResultsRenderer": {
                    "tabs": [{
                        "tabRenderer": {
                            "content": {
                                "sectionListRenderer": {
                                    "contents": [
                                        {
                                            "musicCarouselShelfRenderer": {
                                                "header": {
                                                    "musicCarouselShelfBasicHeaderRenderer": {
                                                        "title": { "runs": [{ "text": "New albums & singles" }] }
                                                    }
                                                },
                                                "contents": [{
                                                    "musicTwoRowItemRenderer": {
                                                        "title": { "runs": [{ "text": "In Rainbows" }] },
                                                        "subtitle": { "runs": [{ "text": "Album • Radiohead" }] },
                                                        "navigationEndpoint": {
                                                            "browseEndpoint": {
                                                                "browseId": "MPREb_test",
                                                                "browseEndpointContextSupportedConfigs": {
                                                                    "browseEndpointContextMusicConfig": { "pageType": "MUSIC_PAGE_TYPE_ALBUM" }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }]
                                            }
                                        },
                                        {
                                            "musicCarouselShelfRenderer": {
                                                "header": {
                                                    "musicCarouselShelfBasicHeaderRenderer": {
                                                        "title": { "runs": [{ "text": "Trending" }] }
                                                    }
                                                },
                                                "contents": [
                                                    {
                                                        "musicResponsiveListItemRenderer": {
                                                            "playlistItemData": { "videoId": "atv_trend_1" },
                                                            "flexColumns": [
                                                                {
                                                                    "musicResponsiveListItemFlexColumnRenderer": {
                                                                        "text": { "runs": [{ "text": "Official Song" }] }
                                                                    }
                                                                },
                                                                {
                                                                    "musicResponsiveListItemFlexColumnRenderer": {
                                                                        "text": {
                                                                            "runs": [{
                                                                                "text": "Artist A",
                                                                                "navigationEndpoint": {
                                                                                    "browseEndpoint": { "browseId": "UC_artist_a" }
                                                                                }
                                                                            }]
                                                                        }
                                                                    }
                                                                }
                                                            ],
                                                            "navigationEndpoint": {
                                                                "watchEndpoint": {
                                                                    "videoId": "atv_trend_1",
                                                                    "watchEndpointMusicSupportedConfigs": {
                                                                        "watchEndpointMusicConfig": { "musicVideoType": "MUSIC_VIDEO_TYPE_ATV" }
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    },
                                                    {
                                                        "musicResponsiveListItemRenderer": {
                                                            "playlistItemData": { "videoId": "omv_trend_live" },
                                                            "flexColumns": [
                                                                {
                                                                    "musicResponsiveListItemFlexColumnRenderer": {
                                                                        "text": { "runs": [{ "text": "Live Performance (Official Video)" }] }
                                                                    }
                                                                },
                                                                {
                                                                    "musicResponsiveListItemFlexColumnRenderer": {
                                                                        "text": {
                                                                            "runs": [{
                                                                                "text": "Artist B",
                                                                                "navigationEndpoint": {
                                                                                    "browseEndpoint": { "browseId": "UC_artist_b" }
                                                                                }
                                                                            }]
                                                                        }
                                                                    }
                                                                }
                                                            ],
                                                            "navigationEndpoint": {
                                                                "watchEndpoint": {
                                                                    "videoId": "omv_trend_live",
                                                                    "watchEndpointMusicSupportedConfigs": {
                                                                        "watchEndpointMusicConfig": { "musicVideoType": "MUSIC_VIDEO_TYPE_OMV" }
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                ]
                                            }
                                        },
                                        {
                                            "musicCarouselShelfRenderer": {
                                                "header": {
                                                    "musicCarouselShelfBasicHeaderRenderer": {
                                                        "title": { "runs": [{ "text": "New music videos" }] }
                                                    }
                                                },
                                                "contents": [{
                                                    "musicTwoRowItemRenderer": {
                                                        "title": { "runs": [{ "text": "Midnight City (Official Video)" }] },
                                                        "subtitle": {
                                                            "runs": [
                                                                {
                                                                    "text": "M83",
                                                                    "navigationEndpoint": {
                                                                        "browseEndpoint": { "browseId": "UC_m83" }
                                                                    }
                                                                },
                                                                { "text": " • " },
                                                                { "text": "1.2M views" }
                                                            ]
                                                        },
                                                        "thumbnailRenderer": {
                                                            "musicThumbnailRenderer": {
                                                                "thumbnail": {
                                                                    "thumbnails": [{ "url": "https://i.ytimg.com/vi/mv_vid_1/hqdefault.jpg", "width": 480, "height": 270 }]
                                                                }
                                                            }
                                                        },
                                                        "navigationEndpoint": {
                                                            "watchEndpoint": {
                                                                "videoId": "mv_vid_1",
                                                                "watchEndpointMusicSupportedConfigs": {
                                                                    "watchEndpointMusicConfig": { "musicVideoType": "MUSIC_VIDEO_TYPE_OMV" }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }]
                                            }
                                        },
                                        {
                                            "musicCarouselShelfRenderer": {
                                                "header": {
                                                    "musicCarouselShelfBasicHeaderRenderer": {
                                                        "title": { "runs": [{ "text": "Popular podcasts" }] }
                                                    }
                                                },
                                                "contents": [{
                                                    "musicTwoRowItemRenderer": {
                                                        "title": { "runs": [{ "text": "Episode 1" }] },
                                                        "navigationEndpoint": {
                                                            "watchEndpoint": { "videoId": "pod_1" }
                                                        }
                                                    }
                                                }]
                                            }
                                        }
                                    ]
                                }
                            }
                        }
                    }]
                }
            }
        });
        let explore_shelves = parse_explore_feed(&explore_resp);
        assert_eq!(explore_shelves.len(), 3);

        assert_eq!(explore_shelves[0].title, "New albums & singles");
        assert_eq!(explore_shelves[0].layout, "square");
        assert_eq!(explore_shelves[0].items[0].kind, CatalogItemKind::Album);
        assert!(!explore_shelves[0].items[0].is_video);

        assert_eq!(explore_shelves[1].title, "Trending");
        assert_eq!(explore_shelves[1].layout, "tracks");
        assert_eq!(explore_shelves[1].items.len(), 2);
        assert_eq!(explore_shelves[1].items[0].id, "atv_trend_1");
        assert!(!explore_shelves[1].items[0].is_video);
        assert_eq!(explore_shelves[1].items[1].id, "omv_trend_live");
        assert!(explore_shelves[1].items[1].is_video);

        assert_eq!(explore_shelves[2].title, "New music videos");
        assert_eq!(explore_shelves[2].layout, "video");
        assert_eq!(explore_shelves[2].items.len(), 1);
        assert_eq!(explore_shelves[2].items[0].kind, CatalogItemKind::Song);
        assert_eq!(explore_shelves[2].items[0].id, "mv_vid_1");
        assert!(explore_shelves[2].items[0].is_video);

        // Non-explore carousel shelf parser must still drop "New music videos" and video items.
        let non_explore_video_carousel = explore_resp
            .pointer("/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents/2/musicCarouselShelfRenderer")
            .unwrap();
        assert!(parse_carousel_catalog_shelf(non_explore_video_carousel).is_none());
        let non_explore_trending_carousel = explore_resp
            .pointer("/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents/1/musicCarouselShelfRenderer")
            .unwrap();
        let filtered_trending = parse_carousel_catalog_shelf(non_explore_trending_carousel).unwrap();
        assert_eq!(filtered_trending.items.len(), 1);
        assert_eq!(filtered_trending.items[0].id, "atv_trend_1");
    }

    #[test]
    fn test_parse_account_menu_and_library_parsers() {
        let menu_resp = json!({
            "actions": [{
                "openPopupAction": {
                    "popup": {
                        "multiPageMenuRenderer": {
                            "header": {
                                "activeAccountHeaderRenderer": {
                                    "accountName": { "runs": [{ "text": "Jane Doe" }] },
                                    "email": { "simpleText": "jane@example.com" },
                                    "accountPhoto": {
                                        "thumbnails": [
                                            { "url": "https://lh3.googleusercontent.com/a/small", "width": 88 },
                                            { "url": "https://lh3.googleusercontent.com/a/large", "width": 256 }
                                        ]
                                    }
                                }
                            }
                        }
                    }
                }
            }]
        });
        let profile = parse_account_menu(&menu_resp).expect("account profile");
        assert_eq!(profile.display_name.as_deref(), Some("Jane Doe"));
        assert_eq!(profile.email.as_deref(), Some("jane@example.com"));
        assert_eq!(
            profile.avatar_url.as_deref(),
            Some("https://lh3.googleusercontent.com/a/large")
        );
        assert!(parse_account_menu(&json!({})).is_none());

        let playlists_resp = json!({
            "contents": {
                "singleColumnBrowseResultsRenderer": {
                    "tabs": [{
                        "tabRenderer": {
                            "content": {
                                "sectionListRenderer": {
                                    "contents": [{
                                        "gridRenderer": {
                                            "items": [{
                                                "musicTwoRowItemRenderer": {
                                                    "title": { "runs": [{ "text": "Late Night Chill" }] },
                                                    "subtitle": { "runs": [{ "text": "Playlist • 24 songs" }] },
                                                    "navigationEndpoint": {
                                                        "browseEndpoint": {
                                                            "browseId": "VLPL12345",
                                                            "browseEndpointContextSupportedConfigs": {
                                                                "browseEndpointContextMusicConfig": {
                                                                    "pageType": "MUSIC_PAGE_TYPE_PLAYLIST"
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }]
                                        }
                                    }]
                                }
                            }
                        }
                    }]
                }
            }
        });
        let playlists = parse_library_items(&playlists_resp, CatalogItemKind::Playlist);
        assert_eq!(playlists.len(), 1);
        assert_eq!(playlists[0].id, "VLPL12345");
        assert_eq!(playlists[0].title, "Late Night Chill");

        let artists_resp = json!({
            "contents": {
                "singleColumnBrowseResultsRenderer": {
                    "tabs": [{
                        "tabRenderer": {
                            "content": {
                                "sectionListRenderer": {
                                    "contents": [{
                                        "musicShelfRenderer": {
                                            "contents": [{
                                                "musicResponsiveListItemRenderer": {
                                                    "navigationEndpoint": {
                                                        "browseEndpoint": {
                                                            "browseId": "MPLAUC_artist_1",
                                                            "browseEndpointContextSupportedConfigs": {
                                                                "browseEndpointContextMusicConfig": {
                                                                    "pageType": "MUSIC_PAGE_TYPE_LIBRARY_ARTIST"
                                                                }
                                                            }
                                                        }
                                                    },
                                                    "flexColumns": [
                                                        { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Daft Punk" }] } } },
                                                        { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "12 songs" }] } } }
                                                    ]
                                                }
                                            }]
                                        }
                                    }]
                                }
                            }
                        }
                    }]
                }
            }
        });
        let artists = parse_library_items(&artists_resp, CatalogItemKind::Artist);
        assert_eq!(artists.len(), 1);
        assert_eq!(artists[0].id, "UC_artist_1");
        assert_eq!(artists[0].title, "Daft Punk");
    }

    #[test]
    fn test_normalize_category_thumbnail_url_and_extract_first_cover() {
        assert_eq!(
            normalize_category_thumbnail_url(
                "https://lh3.googleusercontent.com/cover123=w226-h226-l90-rj"
            ),
            "https://lh3.googleusercontent.com/cover123=w544-h544-l90-rj"
        );
        assert_eq!(
            normalize_category_thumbnail_url("https://yt3.ggpht.com/avatar=s120"),
            "https://yt3.ggpht.com/avatar=w544-h544-l90-rj"
        );
        assert_eq!(
            normalize_category_thumbnail_url("https://i.ytimg.com/vi/abc/hqdefault.jpg"),
            "https://i.ytimg.com/vi/abc/hqdefault.jpg"
        );

        let page = BrowseCategoryPage {
            title: "Chill".to_string(),
            shelves: vec![CatalogShelf {
                title: "Featured playlists".to_string(),
                layout: "square".to_string(),
                items: vec![CatalogItem {
                    id: "VLPL1".to_string(),
                    kind: CatalogItemKind::Playlist,
                    title: "Lo-Fi Beats".to_string(),
                    subtitle: "YouTube Music".to_string(),
                    thumbnail_url: Some(
                        "https://lh3.googleusercontent.com/pl1=w226-h226-l90-rj".to_string(),
                    ),
                    is_explicit: false,
                    is_video: false,
                    artists: Vec::new(),
                    album_id: None,
                    album_name: None,
                    duration_ms: None,
                }],
            }],
            tracks: Vec::new(),
        };
        assert_eq!(
            extract_first_category_thumbnail(&page).as_deref(),
            Some("https://lh3.googleusercontent.com/pl1=w544-h544-l90-rj")
        );
    }

    #[test]
    fn test_parse_moods_and_genres_initializes_thumbnail_url_none() {
        let raw = json!({
            "contents": {
                "singleColumnBrowseResultsRenderer": {
                    "tabs": [{
                        "tabRenderer": {
                            "content": {
                                "sectionListRenderer": {
                                    "contents": [
                                        {
                                            "gridRenderer": {
                                                "header": {
                                                    "gridHeaderRenderer": {
                                                        "title": { "runs": [{ "text": "For you" }] }
                                                    }
                                                },
                                                "items": [{
                                                    "musicNavigationButtonRenderer": {
                                                        "buttonText": { "runs": [{ "text": "1990s" }] },
                                                        "solid": { "leftStripeColor": 4287604952u64 },
                                                        "clickCommand": {
                                                            "browseEndpoint": {
                                                                "browseId": "FEmusic_moods_and_genres_category",
                                                                "params": "ggMPOg1uX18xOTkwcw=="
                                                            }
                                                        }
                                                    }
                                                }]
                                            }
                                        },
                                        {
                                            "gridRenderer": {
                                                "header": {
                                                    "gridHeaderRenderer": {
                                                        "title": { "runs": [{ "text": "Moods & moments" }] }
                                                    }
                                                },
                                                "items": [{
                                                    "musicNavigationButtonRenderer": {
                                                        "buttonText": { "runs": [{ "text": "Chill" }] },
                                                        "solid": { "leftStripeColor": 4287604952u64 },
                                                        "clickCommand": {
                                                            "browseEndpoint": {
                                                                "browseId": "FEmusic_moods_and_genres_category",
                                                                "params": "ggMPOg1uX1JOQWZFeDByc2Jm"
                                                            }
                                                        }
                                                    }
                                                }]
                                            }
                                        }
                                    ]
                                }
                            }
                        }
                    }]
                }
            }
        });

        let groups = parse_moods_and_genres(&raw);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].title, "Moods & moments");
        assert_eq!(groups[0].items.len(), 1);
        let item = &groups[0].items[0];
        assert_eq!(item.title, "Chill");
        assert_eq!(item.color, "#8fa8d8");
        assert_eq!(item.browse_id, "FEmusic_moods_and_genres_category");
        assert_eq!(item.params.as_deref(), Some("ggMPOg1uX1JOQWZFeDByc2Jm"));
        assert_eq!(item.thumbnail_url, None);
    }

    #[test]
    fn test_parse_home_feed_playlists_videos_and_continuation() {
        let initial_home = json!({
            "contents": {
                "singleColumnBrowseResultsRenderer": {
                    "tabs": [{
                        "tabRenderer": {
                            "content": {
                                "sectionListRenderer": {
                                    "contents": [
                                        {
                                            "musicCarouselShelfRenderer": {
                                                "header": {
                                                    "musicCarouselShelfBasicHeaderRenderer": {
                                                        "title": { "runs": [{ "text": "Mixed for you" }] }
                                                    }
                                                },
                                                "contents": [{
                                                    "musicTwoRowItemRenderer": {
                                                        "title": { "runs": [{ "text": "My Supermix" }] },
                                                        "subtitle": { "runs": [{ "text": "Radiohead, Coldplay and more" }] },
                                                        "navigationEndpoint": {
                                                            "browseEndpoint": {
                                                                "browseId": "VLRDTMAK5uy_supermix",
                                                                "browseEndpointContextSupportedConfigs": {
                                                                    "browseEndpointContextMusicConfig": {
                                                                        "pageType": "MUSIC_PAGE_TYPE_PLAYLIST"
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }]
                                            }
                                        },
                                        {
                                            "musicCarouselShelfRenderer": {
                                                "header": {
                                                    "musicCarouselShelfBasicHeaderRenderer": {
                                                        "title": { "runs": [{ "text": "Music videos for you" }] }
                                                    }
                                                },
                                                "contents": [{
                                                    "musicTwoRowItemRenderer": {
                                                        "title": { "runs": [{ "text": "Paranoid Android" }] },
                                                        "subtitle": { "runs": [{ "text": "Radiohead" }, { "text": " • " }, { "text": "Video" }] },
                                                        "navigationEndpoint": {
                                                            "watchEndpoint": {
                                                                "videoId": "fHiGbolFFGw",
                                                                "watchEndpointMusicSupportedConfigs": {
                                                                    "watchEndpointMusicConfig": {
                                                                        "musicVideoType": "MUSIC_VIDEO_TYPE_OMV"
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }]
                                            }
                                        },
                                        {
                                            "musicCarouselShelfRenderer": {
                                                "header": {
                                                    "musicCarouselShelfBasicHeaderRenderer": {
                                                        "title": { "runs": [{ "text": "Popular podcasts" }] }
                                                    }
                                                },
                                                "contents": [{
                                                    "musicTwoRowItemRenderer": {
                                                        "title": { "runs": [{ "text": "Tech Talk" }] },
                                                        "navigationEndpoint": {
                                                            "browseEndpoint": {
                                                                "browseId": "VLPL_podcast",
                                                                "browseEndpointContextSupportedConfigs": {
                                                                    "browseEndpointContextMusicConfig": {
                                                                        "pageType": "MUSIC_PAGE_TYPE_PLAYLIST"
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }]
                                            }
                                        }
                                    ],
                                    "continuations": [{
                                        "nextContinuationData": { "continuation": "CONT_PAGE_2" }
                                    }]
                                }
                            }
                        }
                    }]
                }
            }
        });

        let feed = parse_home_feed(&initial_home);
        assert_eq!(feed.continuation.as_deref(), Some("CONT_PAGE_2"));
        // Podcasts shelf must remain filtered out, while playlists and videos pass through.
        assert_eq!(feed.shelves.len(), 2);
        assert_eq!(feed.shelves[0].title, "Mixed for you");
        assert_eq!(feed.shelves[0].items.len(), 1);
        assert_eq!(feed.shelves[0].items[0].kind, CatalogItemKind::Playlist);
        assert_eq!(feed.shelves[0].items[0].id, "VLRDTMAK5uy_supermix");
        assert_eq!(feed.shelves[0].items[0].title, "My Supermix");

        assert_eq!(feed.shelves[1].title, "Music videos for you");
        assert_eq!(feed.shelves[1].tracks.len(), 1);
        assert_eq!(feed.shelves[1].tracks[0].video_id, "fHiGbolFFGw");
        assert!(feed.shelves[1].tracks[0].is_video);

        // Continuation response (`continuationContents.sectionListContinuation`)
        let continuation_resp = json!({
            "continuationContents": {
                "sectionListContinuation": {
                    "contents": [
                        {
                            "musicCarouselShelfRenderer": {
                                "header": {
                                    "musicCarouselShelfBasicHeaderRenderer": {
                                        "title": { "runs": [{ "text": "Featured playlists" }] }
                                    }
                                },
                                "contents": [{
                                    "musicResponsiveListItemRenderer": {
                                        "navigationEndpoint": {
                                            "browseEndpoint": {
                                                "browseId": "VLPL_featured_1",
                                                "browseEndpointContextSupportedConfigs": {
                                                    "browseEndpointContextMusicConfig": {
                                                        "pageType": "MUSIC_PAGE_TYPE_PLAYLIST"
                                                    }
                                                }
                                            }
                                        },
                                        "flexColumns": [
                                            { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Indie Essentials" }] } } },
                                            { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "YouTube Music" }] } } }
                                        ]
                                    }
                                }]
                            }
                        }
                    ],
                    "continuations": [{
                        "nextContinuationData": { "continuation": "CONT_PAGE_3" }
                    }]
                }
            }
        });

        let next_feed = parse_home_feed(&continuation_resp);
        assert_eq!(next_feed.continuation.as_deref(), Some("CONT_PAGE_3"));
        assert_eq!(next_feed.shelves.len(), 1);
        assert_eq!(next_feed.shelves[0].title, "Featured playlists");
        assert_eq!(next_feed.shelves[0].items.len(), 1);
        assert_eq!(next_feed.shelves[0].items[0].kind, CatalogItemKind::Playlist);
        assert_eq!(next_feed.shelves[0].items[0].id, "VLPL_featured_1");
        assert_eq!(next_feed.shelves[0].items[0].title, "Indie Essentials");
    }

    #[test]
    fn test_detects_privately_owned_and_widescreen_video_as_non_atv() {
        let responsive_item = json!({
            "playlistItemData": { "videoId": "vid_priv_1" },
            "thumbnail": {
                "musicThumbnailRenderer": {
                    "thumbnail": {
                        "thumbnails": [
                            { "url": "https://i.ytimg.com/vi/vid_priv_1/hqdefault.jpg", "width": 226, "height": 127 }
                        ]
                    }
                }
            },
            "flexColumns": [
                {
                    "musicResponsiveListItemFlexColumnRenderer": {
                        "text": {
                            "runs": [{
                                "text": "Midnight City (Official)",
                                "navigationEndpoint": {
                                    "watchEndpoint": {
                                        "videoId": "vid_priv_1",
                                        "watchEndpointMusicSupportedConfigs": {
                                            "watchEndpointMusicConfig": {
                                                "musicVideoType": "MUSIC_VIDEO_TYPE_PRIVATELY_OWNED_TRACK"
                                            }
                                        }
                                    }
                                }
                            }]
                        }
                    }
                },
                {
                    "musicResponsiveListItemFlexColumnRenderer": {
                        "text": {
                            "runs": [
                                { "text": "M83" },
                                { "text": " • " },
                                { "text": "4:03" }
                            ]
                        }
                    }
                }
            ]
        });

        let track = parse_responsive_list_item(&responsive_item).expect("track should parse");
        assert_eq!(track.video_id, "vid_priv_1");
        assert!(track.is_video);

        // Also verify a two-row item with widescreen thumbnail (226x127) and no "Video" text.
        let two_row_item = json!({
            "title": { "runs": [{ "text": "Midnight City (Live)" }] },
            "subtitle": { "runs": [{ "text": "M83" }] },
            "thumbnailRenderer": {
                "musicThumbnailRenderer": {
                    "thumbnail": {
                        "thumbnails": [
                            { "url": "https://i.ytimg.com/vi/vid_wide_2/hqdefault.jpg", "width": 226, "height": 127 }
                        ]
                    }
                }
            },
            "navigationEndpoint": {
                "watchEndpoint": {
                    "videoId": "vid_wide_2",
                    "watchEndpointMusicSupportedConfigs": {
                        "watchEndpointMusicConfig": {
                            "musicVideoType": "MUSIC_VIDEO_TYPE_PRIVATELY_OWNED_TRACK"
                        }
                    }
                }
            }
        });

        let two_row_track = parse_two_row_item(&two_row_item).expect("two-row track should parse");
        assert_eq!(two_row_track.video_id, "vid_wide_2");
        assert!(two_row_track.is_video);

        // Ensure standard 1:1 ATV track remains is_video == false.
        let atv_item = json!({
            "playlistItemData": { "videoId": "atv_square_1" },
            "thumbnail": {
                "musicThumbnailRenderer": {
                    "thumbnail": {
                        "thumbnails": [
                            { "url": "https://lh3.googleusercontent.com/cover", "width": 226, "height": 226 }
                        ]
                    }
                }
            },
            "flexColumns": [
                {
                    "musicResponsiveListItemFlexColumnRenderer": {
                        "text": {
                            "runs": [{
                                "text": "Midnight City",
                                "navigationEndpoint": {
                                    "watchEndpoint": {
                                        "videoId": "atv_square_1",
                                        "watchEndpointMusicSupportedConfigs": {
                                            "watchEndpointMusicConfig": {
                                                "musicVideoType": "MUSIC_VIDEO_TYPE_ATV"
                                            }
                                        }
                                    }
                                }
                            }]
                        }
                    }
                }
            ]
        });
        let atv_track = parse_responsive_list_item(&atv_item).expect("atv track should parse");
        assert!(!atv_track.is_video);
    }
}
