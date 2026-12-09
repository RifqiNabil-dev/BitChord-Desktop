use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::models::LyricDocument;

/// Synced lyrics providers ordered by default race priority.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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
}

/// Multi-provider synced lyrics orchestrator.
#[derive(Clone, Default)]
pub struct LyricsManager;

impl LyricsManager {
    pub fn new() -> Self {
        Self
    }

    /// Fetches best matching lyrics across enabled providers (scaffold stub).
    pub async fn fetch(
        &self,
        title: &str,
        artist: &str,
        duration_ms: Option<u64>,
    ) -> CoreResult<Option<LyricDocument>> {
        if title.trim().is_empty() {
            return Err(CoreError::InvalidInput(
                "Track title is required to fetch lyrics".to_string(),
            ));
        }
        let _ = (artist, duration_ms);
        Ok(None)
    }
}
