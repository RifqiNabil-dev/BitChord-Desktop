use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use url::Url;

use crate::error::{CoreError, CoreResult};
use crate::models::{
    AddonCapabilityFlags, AddonConfig, AddonManifest, AddonStream, AddonTrack,
};
use crate::storage::Database;

/// Default strict HTTP timeout for remote add-on calls (5-8 seconds per rule).
pub const ADDON_TIMEOUT_SECS: u64 = 8;

/// Strips trailing slashes and any final `*.json` manifest filename while keeping path tokens intact.
pub fn normalize_base_url(raw: &str) -> CoreResult<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(CoreError::InvalidInput(
            "Add-on URL cannot be empty".to_string(),
        ));
    }

    let parsed = Url::parse(trimmed)
        .map_err(|e| CoreError::InvalidInput(format!("Invalid add-on URL: {e}")))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(CoreError::InvalidInput(
            "Add-on URL must use http or https".to_string(),
        ));
    }

    let normalized = if let Some((_, last_seg)) = trimmed.rsplit_once('/') {
        if last_seg.to_ascii_lowercase().ends_with(".json") && trimmed.contains("://") {
            trimmed[..trimmed.len() - last_seg.len()].trim_end_matches('/')
        } else {
            trimmed
        }
    } else {
        trimmed
    };

    Ok(normalized.to_string())
}

/// Parses capability switches flexibly from JSON booleans, integers (`0`/`1`), or strings.
pub fn parse_lenient_flag(value: Option<&Value>, default: bool) -> bool {
    let Some(val) = value else {
        return default;
    };
    match val {
        Value::Bool(b) => *b,
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i != 0
            } else if let Some(u) = n.as_u64() {
                u != 0
            } else if let Some(f) = n.as_f64() {
                f != 0.0
            } else {
                default
            }
        }
        Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => true,
            "0" | "false" | "no" | "off" => false,
            other => other
                .parse::<f64>()
                .map(|n| n != 0.0)
                .unwrap_or(default),
        },
        _ => default,
    }
}

impl AddonManifest {
    /// Resolves normalized capability flags from raw manifest fields.
    pub fn capability_flags(&self) -> AddonCapabilityFlags {
        AddonCapabilityFlags {
            allow_downloads: parse_lenient_flag(self.allow_downloads.as_ref(), true),
            check_valid_lossless: parse_lenient_flag(self.check_valid_lossless.as_ref(), false),
            bitchord_auth: parse_lenient_flag(self.bitchord_auth.as_ref(), false),
        }
    }

    /// Returns true if the manifest declares `search` or leaves `resources` empty.
    pub fn is_playable(&self) -> bool {
        self.resources.is_empty()
            || self
                .resources
                .iter()
                .any(|r| r.eq_ignore_ascii_case("search"))
    }
}

/// HTTP/JSON client for a single remote add-on base URL.
#[derive(Clone)]
pub struct AddonClient {
    http: reqwest::Client,
    pub base_url: String,
}

impl AddonClient {
    pub fn new(raw_url: &str) -> CoreResult<Self> {
        let base_url = normalize_base_url(raw_url)?;
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(ADDON_TIMEOUT_SECS))
            .user_agent(concat!("BitChord/v", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Self { http, base_url })
    }

    /// Fetches and validates `<base_url>/manifest.json`.
    pub async fn fetch_manifest(&self) -> CoreResult<AddonManifest> {
        let manifest_url = format!("{}/manifest.json", self.base_url);
        let resp = self.http.get(&manifest_url).send().await?;
        if !resp.status().is_success() {
            return Err(CoreError::Addon(format!(
                "Manifest request failed with HTTP {}",
                resp.status()
            )));
        }
        let manifest: AddonManifest = resp.json().await?;
        if manifest.id.trim().is_empty() {
            return Err(CoreError::Addon(
                "Manifest responded without a valid 'id'".to_string(),
            ));
        }
        if !manifest.is_playable() {
            return Err(CoreError::Addon(
                "Add-on manifest does not declare 'search' resource".to_string(),
            ));
        }
        Ok(manifest)
    }

    /// Queries `<base_url>/search` (stub ready for full TrackMatcher wiring).
    pub async fn search(&self, query: &str) -> CoreResult<Vec<AddonTrack>> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        let mut endpoint = Url::parse(&format!("{}/search", self.base_url))
            .map_err(|e| CoreError::Addon(format!("Invalid search URL: {e}")))?;
        endpoint.query_pairs_mut().append_pair("q", trimmed);

        let resp = self.http.get(endpoint).send().await?;
        if resp.status().as_u16() == 404 {
            return Ok(Vec::new());
        }
        if !resp.status().is_success() {
            return Err(CoreError::Addon(format!(
                "Add-on search failed with HTTP {}",
                resp.status()
            )));
        }

        #[derive(serde::Deserialize)]
        struct SearchResp {
            #[serde(default)]
            tracks: Vec<AddonTrack>,
        }
        let parsed: SearchResp = resp.json().await?;
        Ok(parsed.tracks)
    }

    /// Queries `<base_url>/stream/{track_id}` with path-segment escaping.
    pub async fn stream(&self, track_id: &str) -> CoreResult<Option<AddonStream>> {
        let mut endpoint = Url::parse(&self.base_url)
            .map_err(|e| CoreError::Addon(format!("Invalid add-on URL: {e}")))?;
        endpoint
            .path_segments_mut()
            .map_err(|_| CoreError::Addon("Add-on base URL cannot be a base".to_string()))?
            .push("stream")
            .push(track_id);

        let resp = self.http.get(endpoint).send().await?;
        if resp.status().as_u16() == 404 {
            return Ok(None);
        }
        if !resp.status().is_success() {
            return Err(CoreError::Addon(format!(
                "Add-on stream lookup failed with HTTP {}",
                resp.status()
            )));
        }
        let stream: AddonStream = resp.json().await?;
        Ok(Some(stream))
    }
}

/// Manages installed remote HTTP/JSON add-ons persisted in SQLite.
pub struct AddonManager {
    db: Arc<Database>,
}

impl AddonManager {
    pub fn new(db: Arc<Database>) -> Self {
        Self { db }
    }

    pub fn list(&self) -> CoreResult<Vec<AddonConfig>> {
        self.db.list_addons()
    }

    /// Fetches `manifest.json` from `raw_url` and installs it into SQLite.
    pub async fn install_from_url(&self, raw_url: &str) -> CoreResult<AddonConfig> {
        let client = AddonClient::new(raw_url)?;
        let manifest = client.fetch_manifest().await?;
        let existing = self.db.list_addons()?;
        let next_priority = existing
            .iter()
            .map(|a| a.priority)
            .max()
            .map_or(0, |max| max + 1);

        let quality_options_json = manifest
            .settings
            .iter()
            .find(|s| s.key == "quality")
            .map(|s| serde_json::to_string(&s.options).unwrap_or_else(|_| "[]".to_string()))
            .unwrap_or_else(|| "[]".to_string());

        let config = AddonConfig {
            id: manifest.id.clone(),
            name: if manifest.name.trim().is_empty() {
                manifest.id.clone()
            } else {
                manifest.name.clone()
            },
            base_url: client.base_url,
            version: manifest.version.clone(),
            description: manifest.description.clone(),
            enabled: true,
            priority: next_priority,
            capabilities: manifest.capability_flags(),
            quality_options_json,
            picked_quality: None,
        };
        self.db.upsert_addon(&config)?;
        Ok(config)
    }

    pub fn set_enabled(&self, addon_id: &str, enabled: bool) -> CoreResult<bool> {
        self.db.set_addon_enabled(addon_id, enabled)
    }

    pub fn reorder(&self, ordered_ids: &[String]) -> CoreResult<()> {
        self.db.reorder_addons(ordered_ids)
    }

    pub fn remove(&self, addon_id: &str) -> CoreResult<bool> {
        self.db.remove_addon(addon_id)
    }
}
