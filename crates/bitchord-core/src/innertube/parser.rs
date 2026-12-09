use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::{ArtistRef, QueueTier, Track};

/// A single horizontal or vertical shelf on YouTube Music's Home Feed (`FEmusic_home`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeShelf {
    pub title: String,
    pub tracks: Vec<Track>,
}

/// A single Mood or Genre category tile from `FEmusic_moods_and_genres`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoodCategory {
    pub title: String,
    pub color: String,
    pub browse_id: String,
    pub params: Option<String>,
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
        .and_then(Value::as_str);
    if matches!(video_type, Some("MUSIC_VIDEO_TYPE_OMV" | "MUSIC_VIDEO_TYPE_UGC")) {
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
        is_video: false,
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
                let mut tracks = Vec::new();
                if let Some(items) = carousel.get("contents").and_then(Value::as_array) {
                    for item in items {
                        if let Some(resp) = item.get("musicResponsiveListItemRenderer") {
                            if let Some(t) = parse_responsive_list_item(resp) {
                                tracks.push(t);
                            }
                        } else if let Some(two_row) = item.get("musicTwoRowItemRenderer") {
                            if let Some(t) = parse_two_row_item(two_row) {
                                tracks.push(t);
                            }
                        }
                    }
                }
                if !tracks.is_empty() {
                    shelves.push(HomeShelf { title, tracks });
                }
            } else if let Some(shelf) = section.get("musicShelfRenderer") {
                let title = shelf
                    .get("title")
                    .and_then(extract_text)
                    .unwrap_or_else(|| "Tracks".to_string());
                let mut tracks = Vec::new();
                if let Some(items) = shelf.get("contents").and_then(Value::as_array) {
                    for item in items {
                        if let Some(resp) = item.get("musicResponsiveListItemRenderer") {
                            if let Some(t) = parse_responsive_list_item(resp) {
                                tracks.push(t);
                            }
                        }
                    }
                }
                if !tracks.is_empty() {
                    shelves.push(HomeShelf { title, tracks });
                }
            }
        }
    }

    HomeFeed {
        shelves,
        continuation,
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
                });
            }
        }

        if !items.is_empty() {
            groups.push(MoodCategoryGroup { title, items });
        }
    }

    groups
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
}
