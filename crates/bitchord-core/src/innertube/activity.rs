//! Share listening activity: reports playback to YouTube Music history via
//! `videostatsPlaybackUrl` / `videostatsWatchtimeUrl` tracking pings (signed-in only).

use chrono::Utc;
use reqwest::header::{ACCEPT_LANGUAGE, AUTHORIZATION, COOKIE, ORIGIN, REFERER, USER_AGENT};
use serde_json::{json, Value};

use super::{
    compute_sapisid_hash, InnerTubeClient, MUSIC_ORIGIN, WEB_USER_AGENT,
};
use crate::error::{CoreError, CoreResult};

/// Minimum listened time before a track is reported to YouTube.
pub const SHARE_ACTIVITY_MIN_LISTEN_MS: u64 = 10_000;

const CPN_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Tracking base URLs extracted from a `/player` response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackTrackingUrls {
    pub playback_url: Option<String>,
    pub watchtime_url: Option<String>,
}

/// Generates a 16-character YouTube client playback nonce (`cpn`).
pub fn generate_cpn() -> String {
    let bytes = *uuid::Uuid::new_v4().as_bytes();
    bytes
        .iter()
        .map(|b| CPN_ALPHABET[(*b & 63) as usize] as char)
        .collect()
}

/// Extracts `playbackTracking.videostatsPlaybackUrl/WatchtimeUrl.baseUrl` from a player response.
pub fn extract_tracking_urls(player: &Value) -> PlaybackTrackingUrls {
    let get = |key: &str| {
        player
            .pointer(&format!("/playbackTracking/{key}/baseUrl"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| s.starts_with("https://"))
            .map(str::to_string)
    };
    PlaybackTrackingUrls {
        playback_url: get("videostatsPlaybackUrl"),
        watchtime_url: get("videostatsWatchtimeUrl"),
    }
}

/// Returns `true` for plausible 11-character YouTube video IDs (skips local/Spotify IDs).
pub fn is_youtube_video_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

impl InnerTubeClient {
    /// Fetches the `WEB_REMIX` player response tracking URLs for `video_id` (signed-in).
    pub async fn fetch_playback_tracking_urls(
        &self,
        video_id: &str,
    ) -> CoreResult<PlaybackTrackingUrls> {
        let mut body = serde_json::Map::new();
        body.insert("videoId".to_string(), json!(video_id));
        body.insert("contentCheckOk".to_string(), json!(true));
        body.insert("racyCheckOk".to_string(), json!(true));
        let player = self.post_music("player", body, false, false).await?;
        Ok(extract_tracking_urls(&player))
    }

    /// Sends the playback + watchtime pings so the track lands in YouTube Music history.
    /// No-ops (returns `Ok(false)`) when not signed in.
    pub async fn report_listening_activity(
        &self,
        video_id: &str,
        listened_ms: u64,
        duration_ms: Option<u64>,
    ) -> CoreResult<bool> {
        if !self.has_auth() || !is_youtube_video_id(video_id) {
            return Ok(false);
        }
        let urls = self.fetch_playback_tracking_urls(video_id).await?;
        let Some(playback_url) = urls.playback_url else {
            return Err(CoreError::InnerTube(
                "player response lacks videostatsPlaybackUrl".to_string(),
            ));
        };
        let cpn = generate_cpn();
        let cmt = format!("{:.3}", listened_ms as f64 / 1000.0);

        self.send_tracking_ping(
            &playback_url,
            &[
                ("ver", "2".to_string()),
                ("c", "WEB_REMIX".to_string()),
                ("cpn", cpn.clone()),
                ("fmt", "251".to_string()),
                ("cmt", "0".to_string()),
            ],
        )
        .await?;

        if let Some(watch_url) = urls.watchtime_url {
            let mut params = vec![
                ("ver", "2".to_string()),
                ("c", "WEB_REMIX".to_string()),
                ("cpn", cpn),
                ("fmt", "251".to_string()),
                ("cmt", cmt.clone()),
                ("st", "0".to_string()),
                ("et", cmt),
                ("state", "playing".to_string()),
            ];
            if let Some(d) = duration_ms.filter(|d| *d > 0) {
                params.push(("len", format!("{:.3}", d as f64 / 1000.0)));
            }
            // Best effort: the history entry is created by the playback ping.
            if let Err(err) = self.send_tracking_ping(&watch_url, &params).await {
                tracing::debug!(%err, "watchtime ping failed");
            }
        }
        Ok(true)
    }

    async fn send_tracking_ping(&self, url: &str, params: &[(&str, String)]) -> CoreResult<()> {
        let mut req = self
            .http
            .get(url)
            .query(params)
            .header(USER_AGENT, WEB_USER_AGENT)
            .header(ORIGIN, MUSIC_ORIGIN)
            .header(REFERER, format!("{MUSIC_ORIGIN}/"))
            .header(ACCEPT_LANGUAGE, "en-US,en;q=0.9");
        if let Some(auth) = self.auth.read().expect("auth lock poisoned").as_ref() {
            req = req.header(COOKIE, &auth.cookie);
            if let Some(sig) =
                compute_sapisid_hash(&auth.cookie, MUSIC_ORIGIN, Utc::now().timestamp())
            {
                req = req.header(AUTHORIZATION, sig);
            }
            req = req.header("X-Goog-AuthUser", auth.auth_user.as_deref().unwrap_or("0"));
        }
        let resp = req.send().await?;
        if !resp.status().is_success() {
            return Err(CoreError::InnerTube(format!(
                "tracking ping returned HTTP {}",
                resp.status()
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_tracking_urls_and_cpn() {
        let v = json!({"playbackTracking": {
            "videostatsPlaybackUrl": {"baseUrl": "https://s.youtube.com/api/stats/playback?docid=x"},
            "videostatsWatchtimeUrl": {"baseUrl": "https://s.youtube.com/api/stats/watchtime?docid=x"}
        }});
        let urls = extract_tracking_urls(&v);
        assert!(urls.playback_url.unwrap().contains("playback"));
        assert!(urls.watchtime_url.unwrap().contains("watchtime"));
        assert_eq!(generate_cpn().len(), 16);
        assert!(is_youtube_video_id("dQw4w9WgXcQ"));
        assert!(!is_youtube_video_id("local:abc"));
    }
}