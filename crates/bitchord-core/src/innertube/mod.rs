use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::models::Track;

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
}

/// Pure Rust YouTube Music InnerTube HTTP client.
#[derive(Clone)]
pub struct InnerTubeClient {
    http: reqwest::Client,
    client_version: String,
    visitor_data: Option<String>,
}

impl InnerTubeClient {
    pub fn new() -> CoreResult<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(12))
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36")
            .build()?;
        Ok(Self {
            http,
            client_version: WEB_REMIX_FALLBACK_VERSION.to_string(),
            visitor_data: None,
        })
    }

    pub fn client_version(&self) -> &str {
        &self.client_version
    }

    pub fn visitor_data(&self) -> Option<&str> {
        self.visitor_data.as_deref()
    }

    /// Searches YouTube Music catalog (scaffold stub for Phase 1 CLI/UI wiring).
    pub async fn search(&self, query: &str, filter: SearchFilter) -> CoreResult<Vec<Track>> {
        let _ = (query, filter, &self.http);
        Err(CoreError::InnerTube(
            "InnerTube search parser is scheduled for Phase 1 implementation".to_string(),
        ))
    }

    /// Resolves a playable audio stream URL for `video_id` (scaffold stub).
    pub async fn resolve_stream(&self, video_id: &str) -> CoreResult<String> {
        let _ = (video_id, &self.http);
        Err(CoreError::InnerTube(
            "InnerTube stream resolver is scheduled for Phase 1 implementation".to_string(),
        ))
    }
}
