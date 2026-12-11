pub mod parsers;
pub mod providers;

use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::innertube::InnerTubeClient;
use crate::lyrics::parsers::{clean_artist_name, clean_track_title, is_valid_isrc};
use crate::lyrics::providers::{run_configured_lyrics_race, NormalizedLyricsQuery};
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

    pub fn source_id(self) -> &'static str {
        match self {
            Self::LrcRed => "LRC_RED",
            Self::BiniLyrics => "BINI_LYRICS",
            Self::BetterLyrics => "BETTER_LYRICS",
            Self::BetterLyricsPortato => "BETTER_LYRICS_PORTATO",
            Self::LyricsPlus => "LYRICS_PLUS",
            Self::Unison => "UNISON",
            Self::YouTubeTranscript => "YOUTUBE_TRANSCRIPT",
            Self::YouTubeMusic => "YOUTUBE_MUSIC",
            Self::KuGou => "KUGOU",
            Self::LrcLib => "LRCLIB",
            Self::Genius => "GENIUS",
        }
    }

    pub fn from_source_id(id: &str) -> Option<Self> {
        match id.trim().to_ascii_uppercase().as_str() {
            "LRC_RED" => Some(Self::LrcRed),
            "BINI_LYRICS" => Some(Self::BiniLyrics),
            "BETTER_LYRICS" => Some(Self::BetterLyrics),
            "BETTER_LYRICS_PORTATO" => Some(Self::BetterLyricsPortato),
            "LYRICS_PLUS" => Some(Self::LyricsPlus),
            "UNISON" => Some(Self::Unison),
            "YOUTUBE_TRANSCRIPT" => Some(Self::YouTubeTranscript),
            "YOUTUBE_MUSIC" => Some(Self::YouTubeMusic),
            "KUGOU" => Some(Self::KuGou),
            "LRCLIB" => Some(Self::LrcLib),
            "GENIUS" => Some(Self::Genius),
            _ => None,
        }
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
pub(crate) fn timeline_fits_duration(
    kind: LyricsProviderKind,
    doc: &LyricDocument,
    duration_ms: Option<u64>,
) -> bool {
    // YouTubeTranscript captions are bound directly to the exact video's audio timeline.
    if kind == LyricsProviderKind::YouTubeTranscript {
        return true;
    }
    if doc.sync_type == LyricSyncType::Plain {
        return true;
    }
    let Some(dur_ms) = duration_ms.filter(|&d| d >= 30_000) else {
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
    // Reject if lyrics extend more than 3000 ms past the end of the track.
    if last_ms > dur_ms.saturating_add(providers::STRICT_LYRICS_DURATION_TOLERANCE_MS) {
        return false;
    }
    let dur_secs = dur_ms / 1000;
    let last_secs = last_ms / 1000;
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
/// 2. Within the same `LyricSyncType`, earlier position in `priority_order` wins.
pub fn select_winning_lyrics_with_priority(
    candidates: Vec<(LyricsProviderKind, LyricDocument)>,
    priority_order: &[LyricsProviderKind],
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
            let rank = priority_order
                .iter()
                .position(|p| p == kind)
                .unwrap_or(usize::MAX);
            (tier, rank)
        })
        .map(|(_, doc)| doc)
}

/// Selects the best winning candidate using the default provider priority order.
pub fn select_winning_lyrics(
    candidates: Vec<(LyricsProviderKind, LyricDocument)>,
) -> Option<LyricDocument> {
    select_winning_lyrics_with_priority(candidates, LyricsProviderKind::default_priority())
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
            duration_ms: query.duration_ms.filter(|&ms| ms > 0),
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

        let sources_config = self
            .db
            .as_ref()
            .and_then(|db| db.get_lyrics_sources_config().ok())
            .unwrap_or_default();

        let winner = run_configured_lyrics_race(
            &self.http,
            &self.genius_http,
            self.innertube.as_ref(),
            &mut normalized,
            &sources_config,
            self.prefer_syllable_sync,
            LYRICS_PROVIDER_TIMEOUT,
            BINI_IDENTIFY_TIMEOUT,
            GENIUS_CALL_TIMEOUT,
        )
        .await;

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

        // Custom user priority order overrides default priority within the same sync tier.
        let custom_order = vec![
            LyricsProviderKind::BetterLyrics,
            LyricsProviderKind::LrcRed,
            LyricsProviderKind::LyricsPlus,
        ];
        let candidates3 = vec![
            (
                LyricsProviderKind::LrcRed,
                make_doc("lrc_red", LyricSyncType::WordSynced),
            ),
            (
                LyricsProviderKind::BetterLyrics,
                make_doc("better_lyrics", LyricSyncType::WordSynced),
            ),
        ];
        let winner3 = select_winning_lyrics_with_priority(candidates3, &custom_order).unwrap();
        assert_eq!(winner3.provider, "better_lyrics");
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

    #[test]
    fn test_youtube_music_timeline_respects_strict_duration_tolerance() {
        let track_duration_ms = 180_000;
        let make_timed_doc = |end_ms: u64| LyricDocument {
            provider: "youtube_music".to_string(),
            sync_type: LyricSyncType::LineSynced,
            lines: vec![
                LyricLine {
                    text: "First line".to_string(),
                    start_ms: Some(10_000),
                    end_ms: Some(15_000),
                    syllables: Vec::new(),
                    is_backing: false,
                    agent: None,
                },
                LyricLine {
                    text: "Last line".to_string(),
                    start_ms: Some(end_ms.saturating_sub(3_000)),
                    end_ms: Some(end_ms),
                    syllables: Vec::new(),
                    is_backing: false,
                    agent: None,
                },
            ],
            raw_ttml: None,
        };

        // Exceeds track duration by more than STRICT_LYRICS_DURATION_TOLERANCE_MS (3,000 ms).
        let mismatched = make_timed_doc(
            track_duration_ms + providers::STRICT_LYRICS_DURATION_TOLERANCE_MS + 1_000,
        );
        assert!(!timeline_fits_duration(
            LyricsProviderKind::YouTubeMusic,
            &mismatched,
            Some(track_duration_ms),
        ));

        // Within the 3,000 ms tolerance should be accepted.
        let matching = make_timed_doc(track_duration_ms + 2_500);
        assert!(timeline_fits_duration(
            LyricsProviderKind::YouTubeMusic,
            &matching,
            Some(track_duration_ms),
        ));

        // YouTubeTranscript remains directly bound to the video_id timeline.
        assert!(timeline_fits_duration(
            LyricsProviderKind::YouTubeTranscript,
            &mismatched,
            Some(track_duration_ms),
        ));
    }
}
