pub mod parsers;
pub mod providers;

use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::task::JoinSet;
use tokio::time::timeout;

use crate::error::{CoreError, CoreResult};
use crate::innertube::InnerTubeClient;
use crate::lyrics::parsers::{clean_artist_name, clean_track_title, is_valid_isrc};
use crate::lyrics::providers::{
    fetch_better_lyrics, fetch_better_lyrics_portato, fetch_bini_lyrics, fetch_genius,
    fetch_kugou, fetch_lrc_red, fetch_lrclib, fetch_lyrics_plus, fetch_unison,
    fetch_youtube_music, fetch_youtube_transcript, NormalizedLyricsQuery,
};
use crate::models::{LyricDocument, LyricSyncType};
use crate::storage::Database;

/// Network timeout per synced lyrics provider (6 seconds per spec).
pub const LYRICS_PROVIDER_TIMEOUT: Duration = Duration::from_secs(6);
/// Connect timeout for synced lyrics providers (3 seconds per spec).
pub const LYRICS_CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// Pre-race BiniLyrics ISRC identification timeout (2.5 seconds per spec).
pub const BINI_IDENTIFY_TIMEOUT: Duration = Duration::from_millis(2500);
/// Genius fallback timeout (8 seconds call / 4 seconds connect per spec).
pub const GENIUS_CALL_TIMEOUT: Duration = Duration::from_secs(8);
pub const GENIUS_CONNECT_TIMEOUT: Duration = Duration::from_secs(4);
/// SQLite `lyrics_cache` TTL (12 hours).
pub const LYRICS_CACHE_TTL_SECS: i64 = 12 * 60 * 60;

/// Synced lyrics providers ordered by default race priority.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LyricsProviderKind {
    LrcRed,
    BiniLyrics,
    BetterLyrics,
    BetterLyricsPortato,
    LyricsPlus,
    Unison,
    YouTubeTranscript,
    YouTubeMusic,
    KuGou,
    LrcLib,
    Genius,
}

impl LyricsProviderKind {
    /// Returns providers in default priority order.
    pub fn default_priority() -> &'static [Self] {
        &[
            Self::LrcRed,
            Self::BiniLyrics,
            Self::BetterLyrics,
            Self::BetterLyricsPortato,
            Self::LyricsPlus,
            Self::Unison,
            Self::YouTubeTranscript,
            Self::YouTubeMusic,
            Self::KuGou,
            Self::LrcLib,
            Self::Genius,
        ]
    }

    pub fn priority_rank(self) -> usize {
        Self::default_priority()
            .iter()
            .position(|&p| p == self)
            .unwrap_or(usize::MAX)
    }

    pub fn is_word_capable(self) -> bool {
        matches!(
            self,
            Self::LrcRed
                | Self::BiniLyrics
                | Self::BetterLyrics
                | Self::BetterLyricsPortato
                | Self::LyricsPlus
                | Self::Unison
        )
    }
}

/// Full query metadata for multi-provider lyrics resolution.
#[derive(Debug, Clone, Default)]
pub struct LyricsQuery {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
    pub video_id: Option<String>,
    pub isrc: Option<String>,
}

/// Validates that a timed lyric document's timeline is consistent with the track's actual
/// duration (rejecting mismatched versions/covers whose lyrics end far too early or too late).
fn timeline_fits_duration(
    kind: LyricsProviderKind,
    doc: &LyricDocument,
    duration_secs: Option<u64>,
) -> bool {
    // Video-ID native providers are bound directly to the exact YouTube Music track.
    if matches!(
        kind,
        LyricsProviderKind::YouTubeMusic | LyricsProviderKind::YouTubeTranscript
    ) {
        return true;
    }
    if doc.sync_type == LyricSyncType::Plain {
        return true;
    }
    let Some(dur_secs) = duration_secs.filter(|&d| d >= 30) else {
        return true;
    };
    let last_ms = doc
        .lines
        .iter()
        .filter_map(|l| l.end_ms.or(l.start_ms))
        .max();
    let Some(last_ms) = last_ms else {
        return true;
    };
    let last_secs = last_ms / 1000;
    // Reject if lyrics extend more than 12s past the end of the track.
    if last_secs > dur_secs + 12 {
        return false;
    }
    // For songs >= 90s, reject if timed lyrics end >75s early AND cover <80% of the track
    // (catches shorter original-song lyrics returned for longer cover/live versions).
    if dur_secs >= 90
        && dur_secs.saturating_sub(last_secs) > 75
        && (last_secs as f64) < (dur_secs as f64 * 0.80)
    {
        return false;
    }
    true
}

/// Selects the best winning candidate according to BitChord's race rules:
/// 1. `WordSynced` > `LineSynced` > `Plain`
/// 2. Within the same `LyricSyncType`, lower `LyricsProviderKind::priority_rank()` wins.
pub fn select_winning_lyrics(
    candidates: Vec<(LyricsProviderKind, LyricDocument)>,
) -> Option<LyricDocument> {
    candidates
        .into_iter()
        .filter(|(_, doc)| !doc.lines.is_empty())
        .min_by_key(|(kind, doc)| {
            let tier = match doc.sync_type {
                LyricSyncType::WordSynced => 0u8,
                LyricSyncType::LineSynced => 1u8,
                LyricSyncType::Plain => 2u8,
            };
            (tier, kind.priority_rank())
        })
        .map(|(_, doc)| doc)
}

/// Multi-provider synced lyrics orchestrator with SQLite 12-hour caching.
#[derive(Clone)]
pub struct LyricsManager {
    http: reqwest::Client,
    genius_http: reqwest::Client,
    innertube: Option<InnerTubeClient>,
    db: Option<Arc<Database>>,
    pub prefer_syllable_sync: bool,
}

impl Default for LyricsManager {
    fn default() -> Self {
        Self::new()
    }
}

impl LyricsManager {
    pub fn new() -> Self {
        Self::build(None, None)
    }

    pub fn with_context(db: Arc<Database>, innertube: InnerTubeClient) -> Self {
        Self::build(Some(db), Some(innertube))
    }

    fn build(db: Option<Arc<Database>>, innertube: Option<InnerTubeClient>) -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(LYRICS_CONNECT_TIMEOUT)
            .timeout(LYRICS_PROVIDER_TIMEOUT)
            .user_agent("BitChord/0.1 (Windows)")
            .build()
            .expect("failed to build lyrics reqwest client");

        let genius_http = reqwest::Client::builder()
            .connect_timeout(GENIUS_CONNECT_TIMEOUT)
            .timeout(GENIUS_CALL_TIMEOUT)
            .user_agent("BitChord")
            .build()
            .expect("failed to build genius reqwest client");

        Self {
            http,
            genius_http,
            innertube,
            db,
            prefer_syllable_sync: true,
        }
    }

    /// Computes a deterministic normalized cache key for SQLite `lyrics_cache`.
    pub fn cache_key(query: &LyricsQuery) -> String {
        let clean_title = clean_track_title(&query.title).to_ascii_lowercase();
        let clean_artist = clean_artist_name(&query.artist).to_ascii_lowercase();
        let dur_bucket = query.duration_ms.map(|ms| ms / 1000).unwrap_or(0);
        if let Some(vid) = query.video_id.as_deref().filter(|s| !s.trim().is_empty()) {
            format!("v3:{vid}:{clean_title}:{clean_artist}:{dur_bucket}")
        } else {
            format!("v3:{clean_title}:{clean_artist}:{dur_bucket}")
        }
    }

    /// Convenience wrapper fetching lyrics by `(title, artist, duration_ms)`.
    pub async fn fetch(
        &self,
        title: &str,
        artist: &str,
        duration_ms: Option<u64>,
    ) -> CoreResult<Option<LyricDocument>> {
        self.fetch_query(&LyricsQuery {
            title: title.to_string(),
            artist: artist.to_string(),
            duration_ms,
            ..Default::default()
        })
        .await
    }

    /// Runs the full multi-provider race with 12-hour SQLite cache, 2.5s pre-race BiniLyrics
    /// ISRC lookup, 10-provider concurrent race, and lazy Genius plain-text fallback.
    pub async fn fetch_query(&self, query: &LyricsQuery) -> CoreResult<Option<LyricDocument>> {
        if query.title.trim().is_empty() {
            return Err(CoreError::InvalidInput(
                "Track title is required to fetch lyrics".to_string(),
            ));
        }

        let cache_key = Self::cache_key(query);
        if let Some(db) = &self.db {
            if let Ok(Some(cached)) = db.get_cached_lyrics(&cache_key) {
                return Ok(Some(cached));
            }
        }

        let mut normalized = NormalizedLyricsQuery {
            title: clean_track_title(&query.title),
            artist: clean_artist_name(&query.artist),
            album: query.album.clone(),
            duration_secs: query
                .duration_ms
                .map(|ms| (ms + 500) / 1000)
                .filter(|&s| s > 0),
            video_id: query.video_id.clone(),
            isrc: query
                .isrc
                .as_deref()
                .filter(|s| is_valid_isrc(s))
                .map(ToString::to_string),
        };

        let mut candidates: Vec<(LyricsProviderKind, LyricDocument)> = Vec::new();
        let mut bini_already_queried = false;

        // Pre-race BiniLyrics ISRC identification (<= 2.5s) when ISRC is unknown so LRC_RED
        // can hit `/s/{ISRC}.ttml` directly.
        if normalized.isrc.is_none() {
            bini_already_queried = true;
            if let Ok(ident) = timeout(
                BINI_IDENTIFY_TIMEOUT,
                fetch_bini_lyrics(&self.http, &normalized),
            )
            .await
            {
                if let Some(isrc) = ident.isrc {
                    normalized.isrc = Some(isrc);
                }
                if let Some(doc) = ident.doc {
                    if timeline_fits_duration(
                        LyricsProviderKind::BiniLyrics,
                        &doc,
                        normalized.duration_secs,
                    ) {
                        candidates.push((LyricsProviderKind::BiniLyrics, doc));
                    }
                }
            }
        }

        // Launch all 10 synced providers concurrently in a JoinSet.
        let mut join_set: JoinSet<(LyricsProviderKind, Option<LyricDocument>)> = JoinSet::new();

        {
            let http = self.http.clone();
            let q = normalized.clone();
            join_set.spawn(async move {
                let res = timeout(LYRICS_PROVIDER_TIMEOUT, fetch_lrc_red(&http, &q))
                    .await
                    .ok()
                    .flatten();
                (LyricsProviderKind::LrcRed, res)
            });
        }

        if !bini_already_queried {
            let http = self.http.clone();
            let q = normalized.clone();
            join_set.spawn(async move {
                let res = timeout(LYRICS_PROVIDER_TIMEOUT, fetch_bini_lyrics(&http, &q))
                    .await
                    .ok()
                    .and_then(|r| r.doc);
                (LyricsProviderKind::BiniLyrics, res)
            });
        }

        {
            let http = self.http.clone();
            let q = normalized.clone();
            join_set.spawn(async move {
                let res = timeout(LYRICS_PROVIDER_TIMEOUT, fetch_better_lyrics(&http, &q))
                    .await
                    .ok()
                    .flatten();
                (LyricsProviderKind::BetterLyrics, res)
            });
        }

        {
            let http = self.http.clone();
            let q = normalized.clone();
            join_set.spawn(async move {
                let res = timeout(
                    LYRICS_PROVIDER_TIMEOUT,
                    fetch_better_lyrics_portato(&http, &q),
                )
                .await
                .ok()
                .flatten();
                (LyricsProviderKind::BetterLyricsPortato, res)
            });
        }

        {
            let http = self.http.clone();
            let q = normalized.clone();
            join_set.spawn(async move {
                let res = timeout(LYRICS_PROVIDER_TIMEOUT, fetch_lyrics_plus(&http, &q))
                    .await
                    .ok()
                    .flatten();
                (LyricsProviderKind::LyricsPlus, res)
            });
        }

        {
            let http = self.http.clone();
            let q = normalized.clone();
            join_set.spawn(async move {
                let res = timeout(LYRICS_PROVIDER_TIMEOUT, fetch_unison(&http, &q))
                    .await
                    .ok()
                    .flatten();
                (LyricsProviderKind::Unison, res)
            });
        }

        if let Some(innertube) = self.innertube.clone() {
            if normalized.video_id.is_some() {
                let it_tr = innertube.clone();
                let q_tr = normalized.clone();
                join_set.spawn(async move {
                    let res = timeout(
                        LYRICS_PROVIDER_TIMEOUT,
                        fetch_youtube_transcript(&it_tr, &q_tr),
                    )
                    .await
                    .ok()
                    .flatten();
                    (LyricsProviderKind::YouTubeTranscript, res)
                });

                let q_ym = normalized.clone();
                join_set.spawn(async move {
                    let res = timeout(
                        LYRICS_PROVIDER_TIMEOUT,
                        fetch_youtube_music(&innertube, &q_ym),
                    )
                    .await
                    .ok()
                    .flatten();
                    (LyricsProviderKind::YouTubeMusic, res)
                });
            }
        }

        {
            let http = self.http.clone();
            let q = normalized.clone();
            join_set.spawn(async move {
                let res = timeout(LYRICS_PROVIDER_TIMEOUT, fetch_kugou(&http, &q))
                    .await
                    .ok()
                    .flatten();
                (LyricsProviderKind::KuGou, res)
            });
        }

        {
            let http = self.http.clone();
            let q = normalized.clone();
            join_set.spawn(async move {
                let res = timeout(LYRICS_PROVIDER_TIMEOUT, fetch_lrclib(&http, &q))
                    .await
                    .ok()
                    .flatten();
                (LyricsProviderKind::LrcLib, res)
            });
        }

        let mut remaining_word_capable = 6usize - usize::from(bini_already_queried);
        while let Some(joined) = join_set.join_next().await {
            if let Ok((kind, maybe_doc)) = joined {
                if kind.is_word_capable() && remaining_word_capable > 0 {
                    remaining_word_capable -= 1;
                }
                if let Some(doc) = maybe_doc {
                    if timeline_fits_duration(kind, &doc, normalized.duration_secs) {
                        let is_top_word = kind == LyricsProviderKind::LrcRed
                            && doc.sync_type == LyricSyncType::WordSynced;
                        candidates.push((kind, doc));
                        // Short-circuit immediately when top-priority LRC_RED returns word-synced TTML.
                        if is_top_word {
                            join_set.abort_all();
                            break;
                        }
                    }
                }
                // If prefer_syllable_sync is disabled and we already have any synced result,
                // or all word-capable providers have finished and we have a synced result, stop early.
                let has_synced = candidates
                    .iter()
                    .any(|(_, d)| d.sync_type != LyricSyncType::Plain);
                if has_synced && (!self.prefer_syllable_sync || remaining_word_capable == 0) {
                    join_set.abort_all();
                    break;
                }
            }
        }

        let mut winner = select_winning_lyrics(candidates);

        // Lazy Genius plain-text fallback: only invoked if all synced providers returned nothing.
        if winner.is_none() {
            if let Ok(Some(genius_doc)) =
                timeout(GENIUS_CALL_TIMEOUT, fetch_genius(&self.genius_http, &normalized)).await
            {
                winner = Some(genius_doc);
            }
        }

        if let (Some(db), Some(doc)) = (&self.db, &winner) {
            let _ = db.put_cached_lyrics(&cache_key, doc, LYRICS_CACHE_TTL_SECS);
        }

        Ok(winner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::providers::extract_genius_lyrics_html;
    use crate::models::{LyricLine, LyricSyllable};

    fn make_doc(provider: &str, sync_type: LyricSyncType) -> LyricDocument {
        LyricDocument {
            provider: provider.to_string(),
            sync_type,
            lines: vec![LyricLine {
                text: "Hello world".to_string(),
                start_ms: Some(1000),
                end_ms: Some(2500),
                syllables: if sync_type == LyricSyncType::WordSynced {
                    vec![LyricSyllable {
                        text: "Hello".to_string(),
                        start_ms: 1000,
                        end_ms: 1600,
                    }]
                } else {
                    Vec::new()
                },
                is_backing: false,
                agent: None,
            }],
            raw_ttml: None,
        }
    }

    #[test]
    fn test_race_winner_prefers_word_synced_and_priority() {
        let candidates = vec![
            (
                LyricsProviderKind::LrcLib,
                make_doc("lrclib", LyricSyncType::LineSynced),
            ),
            (
                LyricsProviderKind::BetterLyrics,
                make_doc("better_lyrics", LyricSyncType::WordSynced),
            ),
            (
                LyricsProviderKind::LrcRed,
                make_doc("lrc_red", LyricSyncType::WordSynced),
            ),
        ];
        let winner = select_winning_lyrics(candidates).unwrap();
        assert_eq!(winner.provider, "lrc_red");
        assert_eq!(winner.sync_type, LyricSyncType::WordSynced);

        // Word-synced from lower priority beats line-synced from higher priority.
        let candidates2 = vec![
            (
                LyricsProviderKind::LrcRed,
                make_doc("lrc_red", LyricSyncType::LineSynced),
            ),
            (
                LyricsProviderKind::LyricsPlus,
                make_doc("lyrics_plus", LyricSyncType::WordSynced),
            ),
        ];
        let winner2 = select_winning_lyrics(candidates2).unwrap();
        assert_eq!(winner2.provider, "lyrics_plus");
    }

    #[test]
    fn test_sqlite_lyrics_cache_roundtrip() {
        let db = Database::open_in_memory().unwrap();
        let key = "v1:test:artist:180";
        let doc = make_doc("lrc_red", LyricSyncType::WordSynced);

        assert!(db.get_cached_lyrics(key).unwrap().is_none());
        db.put_cached_lyrics(key, &doc, LYRICS_CACHE_TTL_SECS)
            .unwrap();
        let cached = db.get_cached_lyrics(key).unwrap().unwrap();
        assert_eq!(cached, doc);
    }

    #[test]
    fn test_genius_html_extraction() {
        let html = r#"
            <html><body>
            <div data-lyrics-container="true">Line one<br/>Line <i>two</i> &amp; three</div>
            <div data-lyrics-container="true">Chorus line</div>
            </body></html>
        "#;
        let text = extract_genius_lyrics_html(html).unwrap();
        assert!(text.contains("Line one\nLine two & three"));
        assert!(text.contains("Chorus line"));
    }
}
