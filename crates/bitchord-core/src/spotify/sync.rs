use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use crate::addons::matcher::{parse_title, split_artists, MatchConfig, TrackMatcher};
use crate::error::CoreResult;
use crate::innertube::{InnerTubeClient, SearchFilter};
use crate::models::{
    AddonTrack, ArtistRef, QueueTier, SpotifySyncSummary, SpotifyTrack, Track,
};
use crate::spotify::api::remote_browse_id_for_spotify_playlist;
use crate::storage::Database;

/// Maximum parallel YouTube Music InnerTube search requests during Spotify playlist matching.
pub const MAX_CONCURRENT_SPOTIFY_MATCHES: usize = 5;

/// Converts a `SpotifyTrack` into a target `Track` suitable for `TrackMatcher`.
pub fn spotify_track_to_target(sp: &SpotifyTrack) -> Track {
    let artists: Vec<ArtistRef> = if !sp.artists.is_empty() {
        sp.artists
            .iter()
            .map(|name| ArtistRef {
                name: name.clone(),
                browse_id: None,
            })
            .collect()
    } else if !sp.artist.trim().is_empty() {
        sp.artist
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|name| ArtistRef {
                name: name.to_string(),
                browse_id: None,
            })
            .collect()
    } else {
        Vec::new()
    };

    Track {
        video_id: sp.id.clone(),
        title: sp.title.clone(),
        artist: sp.artist.clone(),
        artists,
        album_id: None,
        album_name: sp.album.clone(),
        duration_ms: (sp.duration_ms > 0).then_some(sp.duration_ms),
        thumbnail_url: sp.thumbnail_url.clone(),
        is_video: false,
        is_explicit: sp.is_explicit,
        queue_tier: QueueTier::Context,
        queue_entry_id: None,
        playback_source: None,
    }
}

fn youtube_candidate_to_addon_track(cand: &Track) -> AddonTrack {
    AddonTrack {
        id: cand.video_id.clone(),
        title: cand.title.clone(),
        artist: cand.artist.clone(),
        album: cand.album_name.clone().unwrap_or_default(),
        duration: cand
            .duration_ms
            .filter(|&ms| ms > 0)
            .map(|ms| ms as f64 / 1000.0),
        artwork_url: cand.thumbnail_url.clone(),
        album_artwork_url: None,
        format: "opus".to_string(),
        audio_quality: "STANDARD".to_string(),
        audio_mode: None,
        audio_modes: Vec::new(),
        atmos: None,
        stream_url: None,
    }
}

/// Phrases that mark a tribute, cover, karaoke, or novelty re-recording.
/// Candidates containing any of these in title, artist, or album are rejected
/// unless the Spotify source track explicitly contains the same phrase.
const TRIBUTE_AND_NOVELTY_PHRASES: &[&str] = &[
    "tribute",
    "made famous by",
    "originally performed by",
    "in the style of",
    "karaoke",
    "lullaby",
    "ringtone",
    "backing track",
    "cover version",
    "piano version",
    "8-bit",
    "8bit",
];

fn contains_unrequested_tribute_phrase(sp: &SpotifyTrack, cand: &Track) -> bool {
    let sp_haystack = format!(
        "{} {} {}",
        sp.title,
        sp.artist,
        sp.album.as_deref().unwrap_or("")
    )
    .to_lowercase();
    let cand_haystack = format!(
        "{} {} {}",
        cand.title,
        cand.artist,
        cand.album_name.as_deref().unwrap_or("")
    )
    .to_lowercase();

    TRIBUTE_AND_NOVELTY_PHRASES
        .iter()
        .any(|phrase| cand_haystack.contains(phrase) && !sp_haystack.contains(phrase))
}

fn strip_leading_the(artist: &str) -> &str {
    artist.strip_prefix("the ").unwrap_or(artist).trim()
}

fn single_artist_matches(sp_artist: &str, cand_artist: &str) -> bool {
    let a = strip_leading_the(sp_artist);
    let b = strip_leading_the(cand_artist);
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if a == b {
        return true;
    }

    // Allow whole-word containment when one name is a clean subset of the other
    // (e.g. "tyler creator" vs "tyler the creator"), while rejecting unrelated
    // partial-token accidents.
    let a_words: Vec<&str> = a.split_whitespace().collect();
    let b_words: Vec<&str> = b.split_whitespace().collect();
    if a_words.is_empty() || b_words.is_empty() {
        return false;
    }
    let (shorter, longer) = if a_words.len() <= b_words.len() {
        (&a_words, &b_words)
    } else {
        (&b_words, &a_words)
    };
    let shorter_char_len: usize = shorter.iter().map(|w| w.chars().count()).sum();
    if shorter_char_len >= 4 && shorter.iter().all(|w| longer.contains(w)) {
        return true;
    }
    false
}

/// Strictly verifies that a YouTube Music candidate shares at least one normalized artist
/// with the Spotify track (no duration-based "credits disagree" bypass).
pub fn artist_matches_strict(sp: &SpotifyTrack, cand: &Track) -> bool {
    let mut sp_artists: Vec<String> = if !sp.artists.is_empty() {
        sp.artists.iter().flat_map(|a| split_artists(a)).collect()
    } else {
        split_artists(&sp.artist)
    };
    sp_artists.sort();
    sp_artists.dedup();

    if sp_artists.is_empty() {
        return true;
    }

    let mut cand_artists: Vec<String> = if !cand.artists.is_empty() {
        cand.artists
            .iter()
            .flat_map(|a| split_artists(&a.name))
            .collect()
    } else {
        split_artists(&cand.artist)
    };
    if !cand.artist.trim().is_empty() {
        cand_artists.extend(split_artists(&cand.artist));
    }
    cand_artists.sort();
    cand_artists.dedup();

    if cand_artists.is_empty() {
        return false;
    }

    sp_artists.iter().any(|sa| {
        cand_artists
            .iter()
            .any(|ca| single_artist_matches(sa, ca))
    })
}

/// Strictly verifies that a YouTube Music candidate's normalized title and version markers
/// match the Spotify track without accepting tributes, covers, or loose substring false positives.
pub fn title_matches_strict(sp: &SpotifyTrack, cand: &Track) -> bool {
    if contains_unrequested_tribute_phrase(sp, cand) {
        return false;
    }

    let sp_parsed = parse_title(&sp.title);
    let cand_parsed = parse_title(&cand.title);

    if sp_parsed.core.is_empty() || cand_parsed.core.is_empty() {
        return false;
    }
    if sp_parsed.versions != cand_parsed.versions {
        return false;
    }
    if sp_parsed.core == cand_parsed.core {
        return true;
    }

    // Allow cross-script parenthetical translation match (e.g. CJK + English title in parens).
    for seg in &sp_parsed.paren_segments {
        let seg_core = parse_title(seg).core;
        if !seg_core.is_empty() && seg_core == cand_parsed.core {
            return true;
        }
    }
    for seg in &cand_parsed.paren_segments {
        let seg_core = parse_title(seg).core;
        if !seg_core.is_empty() && seg_core == sp_parsed.core {
            return true;
        }
    }

    // Whole-word containment only when the shorter title has at least 2 words
    // so short titles like "Cool" never match "Cool Kids".
    let (shorter, longer) = if sp_parsed.words.len() <= cand_parsed.words.len() {
        (&sp_parsed.words, &cand_parsed.words)
    } else {
        (&cand_parsed.words, &sp_parsed.words)
    };
    shorter.len() >= 2 && shorter.iter().all(|w| longer.contains(w))
}

/// Evaluates YouTube Music search candidates against a `SpotifyTrack` using strict title,
/// artist, and tribute/version validation followed by `TrackMatcher` scoring.
pub fn select_best_youtube_match(sp: &SpotifyTrack, candidates: &[Track]) -> Option<Track> {
    let song_candidates: Vec<&Track> = candidates
        .iter()
        .filter(|c| {
            !c.video_id.trim().is_empty()
                && !c.is_video
                && title_matches_strict(sp, c)
                && artist_matches_strict(sp, c)
        })
        .collect();
    if song_candidates.is_empty() {
        return None;
    }

    let target = spotify_track_to_target(sp);
    let addon_candidates: Vec<AddonTrack> = song_candidates
        .iter()
        .map(|c| youtube_candidate_to_addon_track(c))
        .collect();

    // Pass 1: Strict duration tolerance (±6s) to prefer exact official studio masters.
    let strict_cfg = MatchConfig {
        duration_tolerance_secs: 6.0,
        hard_max_duration_diff_secs: 15.0,
        video_max_duration_diff_secs: 30.0,
    };
    // Pass 2: Slightly wider tolerance (±15s) for intro/outro differences while keeping
    // strict title, artist, and version/tribute gates enforced above.
    let relaxed_cfg = MatchConfig {
        duration_tolerance_secs: 15.0,
        hard_max_duration_diff_secs: 20.0,
        video_max_duration_diff_secs: 45.0,
    };

    let best_idx = TrackMatcher::pick_best(&target, &addon_candidates, &strict_cfg)
        .or_else(|| TrackMatcher::pick_best(&target, &addon_candidates, &relaxed_cfg))
        .map(|(idx, _)| idx)?;

    let mut matched = song_candidates[best_idx].clone();
    if matched.album_name.is_none() {
        matched.album_name = sp.album.clone();
    }
    if matched.duration_ms.is_none() && sp.duration_ms > 0 {
        matched.duration_ms = Some(sp.duration_ms);
    }
    if matched.thumbnail_url.is_none() {
        matched.thumbnail_url = sp.thumbnail_url.clone();
    }
    matched.is_video = false;
    matched.queue_tier = QueueTier::Context;
    matched.queue_entry_id = None;
    Some(matched)
}

/// Builds prioritized InnerTube search queries for a `SpotifyTrack`.
/// Always includes the artist when known so YouTube Music searches do not drift to covers/tributes.
pub fn build_spotify_search_queries(sp: &SpotifyTrack) -> Vec<String> {
    let parsed = parse_title(&sp.title);
    let mut clean_title = parsed.core.clone();
    for ver in &parsed.versions {
        if !parsed.words.iter().any(|w| w == ver) {
            clean_title.push(' ');
            clean_title.push_str(ver);
        }
    }
    let clean_title = clean_title.trim().to_string();
    let effective_title = if clean_title.is_empty() {
        sp.title.trim().to_string()
    } else {
        clean_title
    };

    let primary_artist = sp
        .artists
        .first()
        .map(String::as_str)
        .unwrap_or(sp.artist.as_str())
        .trim();

    let mut queries = Vec::new();
    let mut push_unique = |q: String| {
        let trimmed = q.trim().to_string();
        if !trimmed.is_empty() && !queries.iter().any(|existing: &String| existing.eq_ignore_ascii_case(&trimmed)) {
            queries.push(trimmed);
        }
    };

    if !effective_title.is_empty() {
        if !primary_artist.is_empty() {
            push_unique(format!("{effective_title} {primary_artist}"));
            if let Some(album) = sp.album.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                let clean_album = parse_title(album).core;
                if !clean_album.is_empty() && !clean_album.eq_ignore_ascii_case(&effective_title) {
                    push_unique(format!("{effective_title} {primary_artist} {clean_album}"));
                }
            }
            if !sp.artist.trim().is_empty() && !sp.artist.trim().eq_ignore_ascii_case(primary_artist) {
                push_unique(format!("{} {}", sp.title.trim(), sp.artist.trim()));
            }
        } else {
            push_unique(effective_title);
        }
    }

    if let Some(isrc) = sp.isrc.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        push_unique(isrc.to_string());
    }
    queries
}

/// Resolves a single `SpotifyTrack` against YouTube Music (`SearchFilter::Songs`).
async fn match_single_track(innertube: &InnerTubeClient, sp: &SpotifyTrack) -> Option<Track> {
    let queries = build_spotify_search_queries(sp);
    for query in queries.into_iter().take(3) {
        match innertube.search(&query, SearchFilter::Songs).await {
            Ok(candidates) => {
                if let Some(matched) = select_best_youtube_match(sp, &candidates) {
                    return Some(matched);
                }
            }
            Err(err) => {
                tracing::debug!(%err, query = %query, "InnerTube search failed while matching Spotify track");
            }
        }
    }
    None
}

/// Matches all `SpotifyTrack`s against YouTube Music using bounded concurrency (max 5 parallel
/// InnerTube requests), preserving original playlist order and invoking `on_progress` after each item.
pub async fn match_spotify_tracks<F>(
    innertube: &InnerTubeClient,
    tracks: &[SpotifyTrack],
    on_progress: F,
) -> Vec<Track>
where
    F: Fn(usize, usize, usize) + Send + Sync + 'static,
{
    let total = tracks.len();
    if total == 0 {
        return Vec::new();
    }

    let semaphore = Arc::new(Semaphore::new(MAX_CONCURRENT_SPOTIFY_MATCHES));
    let completed = Arc::new(AtomicUsize::new(0));
    let matched_count = Arc::new(AtomicUsize::new(0));
    let progress_cb = Arc::new(on_progress);
    let mut join_set: JoinSet<(usize, Option<Track>)> = JoinSet::new();

    for (idx, sp_track) in tracks.iter().cloned().enumerate() {
        let sem = Arc::clone(&semaphore);
        let client = innertube.clone();
        let completed_counter = Arc::clone(&completed);
        let matched_counter = Arc::clone(&matched_count);
        let cb = Arc::clone(&progress_cb);

        join_set.spawn(async move {
            let Ok(_permit) = sem.acquire_owned().await else {
                return (idx, None);
            };
            let matched = match_single_track(&client, &sp_track).await;
            let done = completed_counter.fetch_add(1, Ordering::AcqRel) + 1;
            let cur_matched = if matched.is_some() {
                matched_counter.fetch_add(1, Ordering::AcqRel) + 1
            } else {
                matched_counter.load(Ordering::Acquire)
            };
            cb(done, total, cur_matched);
            (idx, matched)
        });
    }

    let mut ordered_matches: Vec<(usize, Track)> = Vec::new();
    while let Some(res) = join_set.join_next().await {
        if let Ok((idx, Some(track))) = res {
            ordered_matches.push((idx, track));
        }
    }

    ordered_matches.sort_by_key(|(idx, _)| *idx);
    ordered_matches.into_iter().map(|(_, t)| t).collect()
}

/// Persists matched tracks for a Spotify playlist into SQLite `playlists` / `playlist_tracks`,
/// deduplicating via `remote_browse_id` (`"spotify:playlist:<id>"` or `"spotify:liked"`).
pub fn save_synced_spotify_playlist(
    db: &Database,
    spotify_playlist_id: &str,
    title: &str,
    description: &str,
    thumbnail_url: Option<&str>,
    total_source_tracks: usize,
    matched_tracks: &[Track],
) -> CoreResult<SpotifySyncSummary> {
    let remote_browse_id = remote_browse_id_for_spotify_playlist(spotify_playlist_id);
    let effective_thumb = thumbnail_url
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            matched_tracks
                .iter()
                .find_map(|t| t.thumbnail_url.as_deref())
        });

    let saved = db.upsert_synced_playlist(
        &remote_browse_id,
        title,
        description,
        effective_thumb,
        matched_tracks,
    )?;

    let matched_count = matched_tracks.len();
    let unmatched_count = total_source_tracks.saturating_sub(matched_count);

    Ok(SpotifySyncSummary {
        playlist_id: saved.id,
        remote_browse_id,
        title: saved.title,
        thumbnail_url: saved.thumbnail_url,
        total_tracks: total_source_tracks,
        matched_tracks: matched_count,
        unmatched_tracks: unmatched_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_yt_track(
        video_id: &str,
        title: &str,
        artist: &str,
        album: Option<&str>,
        duration_ms: Option<u64>,
    ) -> Track {
        Track {
            video_id: video_id.to_string(),
            title: title.to_string(),
            artist: artist.to_string(),
            artists: vec![ArtistRef {
                name: artist.to_string(),
                browse_id: None,
            }],
            album_id: None,
            album_name: album.map(ToString::to_string),
            duration_ms,
            thumbnail_url: Some("https://img.example/yt.jpg".to_string()),
            is_video: false,
            is_explicit: None,
            queue_tier: QueueTier::Context,
            queue_entry_id: None,
            playback_source: None,
        }
    }

    #[test]
    fn test_select_best_youtube_match_respects_version_and_duration() {
        let sp = SpotifyTrack {
            id: "sp1".to_string(),
            title: "Let Down (Remastered)".to_string(),
            artist: "Radiohead".to_string(),
            artists: vec!["Radiohead".to_string()],
            album: Some("OK Computer".to_string()),
            duration_ms: 299_000,
            isrc: Some("GBAYE9701376".to_string()),
            thumbnail_url: Some("https://i.scdn.co/okc.jpg".to_string()),
            is_explicit: Some(false),
        };

        let candidates = vec![
            make_yt_track("live1", "Let Down (Live)", "Radiohead", Some("Live"), Some(300_000)),
            make_yt_track("sped1", "Let Down (Sped Up)", "Radiohead", Some("Sped Up"), Some(250_000)),
            make_yt_track("studio1", "Let Down", "Radiohead", Some("OK Computer"), Some(301_000)),
        ];

        let best = select_best_youtube_match(&sp, &candidates).expect("should pick studio track");
        assert_eq!(best.video_id, "studio1");
    }

    #[test]
    fn test_rejects_same_title_wrong_artist_and_tribute_tracks() {
        let sp = SpotifyTrack {
            id: "sp_cool_kids".to_string(),
            title: "Cool Kids".to_string(),
            artist: "Echosmith".to_string(),
            artists: vec!["Echosmith".to_string()],
            album: Some("Talking Dreams (Deluxe Edition)".to_string()),
            duration_ms: 238_000, // 3:58
            isrc: Some("USWB11302274".to_string()),
            thumbnail_url: None,
            is_explicit: Some(false),
        };

        // Even with 1-second duration difference (3:57 vs 3:58), tribute by different artist MUST be rejected.
        let wrong_only = vec![
            make_yt_track(
                "tribute1",
                "Cool Kids (Tribute to Echosmith)",
                "Chrome Rims",
                Some("Chrome Rims, Vol. 4"),
                Some(237_000),
            ),
            make_yt_track(
                "same_title_diff_artist",
                "Cool Kids",
                "Another Band",
                Some("Other Album"),
                Some(238_000),
            ),
        ];
        assert!(select_best_youtube_match(&sp, &wrong_only).is_none());

        // When the real Echosmith track is present, it must be selected cleanly.
        let mut with_real = wrong_only;
        with_real.push(make_yt_track(
            "echosmith_real",
            "Cool Kids",
            "Echosmith",
            Some("Talking Dreams"),
            Some(238_000),
        ));
        let best = select_best_youtube_match(&sp, &with_real).expect("should match Echosmith");
        assert_eq!(best.video_id, "echosmith_real");

        // Search queries must always include the artist (never bare "cool kids").
        let queries = build_spotify_search_queries(&sp);
        assert!(queries.iter().any(|q| q.to_lowercase().contains("echosmith")));
        assert!(!queries.iter().any(|q| q.eq_ignore_ascii_case("cool kids")));
        assert!(queries.iter().any(|q| q == "USWB11302274"));
    }

    #[test]
    fn test_save_synced_spotify_playlist_deduplicates_on_resync() {
        let db = Database::open_in_memory().unwrap();
        let initial_tracks = vec![
            make_yt_track("vid1", "Song One", "Artist A", Some("Album 1"), Some(200_000)),
            make_yt_track("vid2", "Song Two", "Artist B", Some("Album 2"), Some(210_000)),
        ];

        let first = save_synced_spotify_playlist(
            &db,
            "37i9dQZF1DXcBWIGoYBM5M",
            "My Spotify Mix",
            "Initial desc",
            Some("https://i.scdn.co/cover1.jpg"),
            3,
            &initial_tracks,
        )
        .unwrap();
        assert_eq!(first.remote_browse_id, "spotify:playlist:37i9dQZF1DXcBWIGoYBM5M");
        assert_eq!(first.total_tracks, 3);
        assert_eq!(first.matched_tracks, 2);
        assert_eq!(first.unmatched_tracks, 1);
        assert_eq!(db.list_local_playlists().unwrap().len(), 1);

        // Re-sync the same Spotify playlist with updated title & tracks -> must NOT create a duplicate row!
        let updated_tracks = vec![
            make_yt_track("vid2", "Song Two", "Artist B", Some("Album 2"), Some(210_000)),
            make_yt_track("vid3", "Song Three", "Artist C", Some("Album 3"), Some(195_000)),
            make_yt_track("vid4", "Song Four", "Artist D", Some("Album 4"), Some(240_000)),
        ];
        let second = save_synced_spotify_playlist(
            &db,
            "spotify:playlist:37i9dQZF1DXcBWIGoYBM5M",
            "My Spotify Mix (Updated)",
            "Updated desc",
            Some("https://i.scdn.co/cover2.jpg"),
            3,
            &updated_tracks,
        )
        .unwrap();

        assert_eq!(second.playlist_id, first.playlist_id);
        assert_eq!(second.title, "My Spotify Mix (Updated)");
        assert_eq!(second.matched_tracks, 3);
        assert_eq!(second.unmatched_tracks, 0);

        let all_playlists = db.list_local_playlists().unwrap();
        assert_eq!(all_playlists.len(), 1);
        assert_eq!(all_playlists[0].id, first.playlist_id);
        assert_eq!(all_playlists[0].track_count, 3);

        let stored_tracks = db.get_local_playlist_tracks(&first.playlist_id).unwrap();
        let ids: Vec<&str> = stored_tracks.iter().map(|t| t.video_id.as_str()).collect();
        assert_eq!(ids, vec!["vid2", "vid3", "vid4"]);

        // Also test Liked Songs deduplication (`spotify:liked`).
        let liked1 = save_synced_spotify_playlist(
            &db,
            "liked",
            "Liked Songs",
            "Spotify Liked Songs",
            None,
            1,
            &updated_tracks[..1],
        )
        .unwrap();
        assert_eq!(liked1.remote_browse_id, "spotify:liked");
        let liked2 = save_synced_spotify_playlist(
            &db,
            "spotify:liked",
            "Liked Songs",
            "Spotify Liked Songs",
            None,
            2,
            &updated_tracks[..2],
        )
        .unwrap();
        assert_eq!(liked2.playlist_id, liked1.playlist_id);
        assert_eq!(db.list_local_playlists().unwrap().len(), 2);
    }
}
