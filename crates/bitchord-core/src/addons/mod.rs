pub mod matcher;
pub mod resolver;

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use reqwest::header::{ACCEPT, AUTHORIZATION, LOCATION, RETRY_AFTER, USER_AGENT};
use reqwest::redirect::Policy;
use serde_json::Value;
use url::{Host, Url};

use crate::error::{CoreError, CoreResult};
use crate::models::{
    AddonCapabilityFlags, AddonConfig, AddonManifest, AddonStream, AddonTrack,
};
use crate::storage::Database;

pub use matcher::{build_queries, parse_title, split_artists, MatchConfig, MatchEvaluation, ParsedTitle, TrackMatcher};
pub use resolver::{
    is_network_or_timeout_error, sanitize_stream_headers, verify_lossless_header,
    AddonLookupOutcome, ResolvedSource, SourceResolver, StreamTransport,
    ADDON_NETWORK_COOLDOWN_SECS,
};

/// Strict HTTP timeout for remote add-on calls (5-8 seconds per rule).
pub const ADDON_TIMEOUT_SECS: u64 = 7;
/// Manifest & search cache TTL (10 minutes).
pub const MANIFEST_SEARCH_TTL: Duration = Duration::from_secs(10 * 60);
/// Stream URL cache TTL (5 minutes).
pub const STREAM_TTL: Duration = Duration::from_secs(5 * 60);
/// Maximum manual redirect hops.
const MAX_REDIRECTS: usize = 3;
/// Maximum HTTP 429 retry attempts.
const MAX_429_RETRIES: u32 = 2;
/// Maximum JSON response body size accepted from remote add-on servers (2 MiB).
pub const MAX_ADDON_JSON_BYTES: usize = 2 * 1024 * 1024;

/// Redacts sensitive path segments, query parameters, fragments, and embedded credentials
/// from any `http://` or `https://` URLs appearing in `input`, preserving only `scheme://host[:port]`.
pub fn redact_sensitive_urls(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;

    while let Some(pos) = find_http_scheme_start(rest) {
        out.push_str(&rest[..pos]);
        let after = &rest[pos..];

        // Consume until a clear URL delimiter (whitespace or enclosing punctuation).
        let raw_end = after
            .find(|c: char| {
                c.is_whitespace() || matches!(c, ')' | ']' | '}' | '"' | '\'' | ',' | ';' | '<' | '>')
            })
            .unwrap_or(after.len());

        // Strip trailing sentence punctuation that is not part of the URL itself.
        let mut url_end = raw_end;
        while url_end > 0 {
            let last = after.as_bytes()[url_end - 1];
            if matches!(last, b'.' | b':' | b'!' | b'?') {
                url_end -= 1;
            } else {
                break;
            }
        }

        let candidate = &after[..url_end];
        out.push_str(&redact_single_url(candidate));
        rest = &after[url_end..];
    }

    out.push_str(rest);
    out
}

fn find_http_scheme_start(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    for i in 0..bytes.len() {
        let rem = &bytes[i..];
        if rem.len() >= 8 && rem[..8].eq_ignore_ascii_case(b"https://") {
            return Some(i);
        }
        if rem.len() >= 7 && rem[..7].eq_ignore_ascii_case(b"http://") {
            return Some(i);
        }
    }
    None
}

fn redact_single_url(candidate: &str) -> String {
    if let Ok(parsed) = Url::parse(candidate) {
        let scheme = parsed.scheme();
        if let Some(host) = parsed.host_str() {
            let mut origin = match parsed.port() {
                Some(port) => format!("{scheme}://{host}:{port}"),
                None => format!("{scheme}://{host}"),
            };
            let has_sensitive_tail = (parsed.path() != "/" && !parsed.path().is_empty())
                || parsed.query().is_some()
                || parsed.fragment().is_some();
            if has_sensitive_tail {
                origin.push_str("/<redacted>");
            }
            return origin;
        }
    }

    // Fallback for malformed/truncated URLs: keep scheme://authority (without userinfo) and redact tail.
    if let Some(scheme_sep) = candidate.find("://") {
        let scheme = &candidate[..scheme_sep];
        let after_scheme = &candidate[scheme_sep + 3..];
        let auth_end = after_scheme
            .find(['/', '?', '#'])
            .unwrap_or(after_scheme.len());
        let authority = &after_scheme[..auth_end];
        let host_port = authority
            .rsplit_once('@')
            .map(|(_, hp)| hp)
            .unwrap_or(authority);
        if auth_end < after_scheme.len() {
            return format!("{scheme}://{host_port}/<redacted>");
        }
        return format!("{scheme}://{host_port}");
    }

    "<redacted-url>".to_string()
}

fn is_forbidden_ipv4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    o[0] == 0 // 0.0.0.0/8 (unspecified / "this" network)
        || ip.is_loopback() // 127.0.0.0/8
        || ip.is_private() // 10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16
        || ip.is_link_local() // 169.254.0.0/16 (incl. cloud metadata)
        || (o[0] == 100 && (o[1] & 0b1100_0000) == 64) // 100.64.0.0/10 (CGNAT)
        || ip.is_multicast() // 224.0.0.0/4
        || ip.is_broadcast() // 255.255.255.255
        || o[0] >= 240 // 240.0.0.0/4 reserved/broadcast
}

fn is_forbidden_ipv6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_forbidden_ipv4(v4);
    }
    let seg0 = ip.segments()[0];
    ip.is_loopback() // ::1
        || ip.is_unspecified() // ::
        || ip.is_multicast() // ff00::/8
        || (seg0 & 0xffc0) == 0xfe80 // fe80::/10 link-local
        || (seg0 & 0xfe00) == 0xfc00 // fc00::/7 unique-local
        || (seg0 & 0xffc0) == 0xfec0 // fec0::/10 deprecated site-local
}

pub(crate) fn is_forbidden_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_forbidden_ipv4(v4),
        IpAddr::V6(v6) => is_forbidden_ipv6(v6),
    }
}

/// Resolves `host` via `tokio::net::lookup_host` and rejects localhost or any non-public IP.
pub(crate) async fn resolve_public_addrs(host: &str) -> Result<Vec<std::net::SocketAddr>, std::io::Error> {
    let normalized = host.trim_end_matches('.').to_ascii_lowercase();
    if normalized.is_empty() || normalized == "localhost" || normalized.ends_with(".localhost") {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!("Blocked SSRF DNS target: host '{host}' is not a public host"),
        ));
    }

    if let Ok(ip) = normalized.parse::<IpAddr>() {
        if is_forbidden_ip(ip) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("Blocked SSRF DNS target: IP address '{ip}' is not publicly routable"),
            ));
        }
        return Ok(vec![std::net::SocketAddr::new(ip, 0)]);
    }

    let addrs: Vec<std::net::SocketAddr> = tokio::net::lookup_host((normalized.as_str(), 0)).await?.collect();
    if addrs.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("DNS resolution returned no addresses for '{host}'"),
        ));
    }
    for addr in &addrs {
        if is_forbidden_ip(addr.ip()) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!(
                    "Blocked SSRF DNS target: host '{host}' resolved to forbidden IP {}",
                    addr.ip()
                ),
            ));
        }
    }
    Ok(addrs)
}

/// Custom `reqwest` DNS resolver that validates every resolved IP against [`is_forbidden_ip`]
/// at connection time, closing TOCTOU DNS-rebinding windows.
#[derive(Debug, Default, Clone, Copy)]
pub struct PublicOnlyDnsResolver;

impl reqwest::dns::Resolve for PublicOnlyDnsResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            let addrs = resolve_public_addrs(&host)
                .await
                .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)?;
            let iter: reqwest::dns::Addrs = Box::new(addrs.into_iter());
            Ok(iter)
        })
    }
}

/// Validates that `url` uses `http`/`https` and does not target localhost, loopback,
/// private RFC1918, link-local/metadata, unspecified, CGNAT, unique-local, or multicast/broadcast addresses.
pub fn validate_public_http_url(url: &Url) -> CoreResult<()> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(CoreError::InvalidInput(format!(
            "Unsupported URL scheme '{}'; only http and https are allowed",
            url.scheme()
        )));
    }

    let Some(host) = url.host() else {
        return Err(CoreError::InvalidInput(
            "URL must contain a valid host".to_string(),
        ));
    };

    match host {
        Host::Domain(domain) => {
            let normalized = domain.trim_end_matches('.').to_ascii_lowercase();
            if normalized.is_empty()
                || normalized == "localhost"
                || normalized.ends_with(".localhost")
            {
                return Err(CoreError::InvalidInput(format!(
                    "Blocked SSRF target: host '{domain}' is not a public host"
                )));
            }
            if let Ok(ip) = normalized.parse::<IpAddr>() {
                if is_forbidden_ip(ip) {
                    return Err(CoreError::InvalidInput(format!(
                        "Blocked SSRF target: IP address '{ip}' is not publicly routable"
                    )));
                }
            }
        }
        Host::Ipv4(v4) => {
            if is_forbidden_ipv4(v4) {
                return Err(CoreError::InvalidInput(format!(
                    "Blocked SSRF target: IPv4 address '{v4}' is not publicly routable"
                )));
            }
        }
        Host::Ipv6(v6) => {
            if is_forbidden_ipv6(v6) {
                return Err(CoreError::InvalidInput(format!(
                    "Blocked SSRF target: IPv6 address '{v6}' is not publicly routable"
                )));
            }
        }
    }

    Ok(())
}

/// Validates `url` statically via [`validate_public_http_url`] and resolves DNS via
/// `tokio::net::lookup_host` to reject any domain resolving to a forbidden/non-public IP (anti DNS-rebinding).
pub async fn validate_public_http_url_and_dns(url: &Url) -> CoreResult<()> {
    validate_public_http_url(url)?;

    if let Some(Host::Domain(domain)) = url.host() {
        let port = url.port_or_known_default().unwrap_or(80);
        let addrs = tokio::net::lookup_host((domain, port))
            .await
            .map_err(|e| CoreError::Addon(format!("DNS resolution failed for '{domain}': {e}")))?;
        for addr in addrs {
            if is_forbidden_ip(addr.ip()) {
                return Err(CoreError::InvalidInput(format!(
                    "Blocked SSRF target: host '{domain}' resolved to forbidden IP {}",
                    addr.ip()
                )));
            }
        }
    }

    Ok(())
}

/// Reads a JSON response body up to `MAX_ADDON_JSON_BYTES`, aborting early if exceeded.
async fn read_json_bounded<T: serde::de::DeserializeOwned>(
    mut resp: reqwest::Response,
) -> CoreResult<T> {
    if let Some(len) = resp.content_length() {
        if len > MAX_ADDON_JSON_BYTES as u64 {
            return Err(CoreError::Addon(format!(
                "Add-on JSON response too large ({len} bytes > {MAX_ADDON_JSON_BYTES} byte limit)"
            )));
        }
    }

    let initial_cap = resp
        .content_length()
        .map(|l| (l as usize).min(MAX_ADDON_JSON_BYTES))
        .unwrap_or(0);
    let mut buf = Vec::with_capacity(initial_cap);
    while let Some(chunk) = resp.chunk().await? {
        if buf.len().saturating_add(chunk.len()) > MAX_ADDON_JSON_BYTES {
            return Err(CoreError::Addon(format!(
                "Add-on JSON response exceeded {MAX_ADDON_JSON_BYTES} byte limit"
            )));
        }
        buf.extend_from_slice(&chunk);
    }

    serde_json::from_slice(&buf)
        .map_err(|e| CoreError::Addon(format!("Invalid add-on JSON response: {e}")))
}

/// Desired audio quality tier when constructing add-on query parameters from `settings[]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddonQualityTier {
    Lossless,
    High,
    Low,
}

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

fn value_to_query_string(val: &Value) -> Option<String> {
    match val {
        Value::Null => None,
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        Value::Bool(b) => Some(b.to_string()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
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

    /// Returns true if `id` is non-empty and `resources` is empty or contains `"search"`.
    pub fn is_playable(&self) -> bool {
        !self.id.trim().is_empty()
            && (self.resources.is_empty()
                || self
                    .resources
                    .iter()
                    .any(|r| r.eq_ignore_ascii_case("search")))
    }

    /// Builds query parameters from manifest `settings[]` for the requested quality tier.
    pub fn settings_for_tier(
        &self,
        tier: AddonQualityTier,
        picked_quality: Option<&str>,
        enable_atmos: bool,
    ) -> Vec<(String, String)> {
        let mut params = Vec::new();
        let mut has_atmos_setting = false;

        for setting in &self.settings {
            let key = setting.key.trim();
            if key.is_empty() {
                continue;
            }
            if key.eq_ignore_ascii_case("atmos") {
                has_atmos_setting = true;
            }

            if key.eq_ignore_ascii_case("quality") {
                let option_values: Vec<String> = setting
                    .options
                    .iter()
                    .filter_map(|opt| opt.value.as_ref().and_then(value_to_query_string))
                    .collect();

                let chosen = match tier {
                    AddonQualityTier::Lossless => {
                        if let Some(picked) = picked_quality {
                            if option_values.is_empty()
                                || option_values.iter().any(|v| v == picked)
                            {
                                picked.to_string()
                            } else {
                                option_values
                                    .first()
                                    .cloned()
                                    .unwrap_or_else(|| "LOSSLESS".to_string())
                            }
                        } else if let Some(first) = option_values.first() {
                            first.clone()
                        } else if let Some(def) =
                            setting.default.as_ref().and_then(value_to_query_string)
                        {
                            def
                        } else {
                            "LOSSLESS".to_string()
                        }
                    }
                    AddonQualityTier::High => option_values
                        .iter()
                        .find(|v| {
                            let l = v.to_ascii_lowercase();
                            l.contains("high")
                                || l.contains("320")
                                || l.contains("normal")
                                || l.contains("standard")
                        })
                        .cloned()
                        .or_else(|| setting.default.as_ref().and_then(value_to_query_string))
                        .unwrap_or_else(|| "HIGH".to_string()),
                    AddonQualityTier::Low => option_values
                        .iter()
                        .find(|v| {
                            let l = v.to_ascii_lowercase();
                            l.contains("low")
                                || l.contains("96")
                                || l.contains("128")
                                || l.contains("min")
                        })
                        .cloned()
                        .or_else(|| setting.default.as_ref().and_then(value_to_query_string))
                        .unwrap_or_else(|| "LOW".to_string()),
                };

                params.push((key.to_string(), chosen));
            } else if let Some(def) = setting.default.as_ref().and_then(value_to_query_string) {
                params.push((key.to_string(), def));
            }
        }

        if enable_atmos && !has_atmos_setting {
            params.push(("atmos".to_string(), "auto".to_string()));
        }

        params
    }
}

#[derive(Debug, Default)]
struct AddonClientCache {
    manifest: Option<(AddonManifest, Instant)>,
    searches: HashMap<String, (Vec<AddonTrack>, Instant)>,
    streams: HashMap<String, (Option<AddonStream>, Instant)>,
    quiet_until: Option<Instant>,
}

/// HTTP/JSON client for a single remote add-on base URL.
#[derive(Clone)]
pub struct AddonClient {
    http: reqwest::Client,
    pub raw_url: String,
    pub base_url: String,
    cache: Arc<Mutex<AddonClientCache>>,
    #[cfg(test)]
    allow_loopback_for_tests: bool,
}

impl AddonClient {
    pub fn new(raw_url: &str) -> CoreResult<Self> {
        let base_url = normalize_base_url(raw_url)?;
        let parsed = Url::parse(&base_url)
            .map_err(|e| CoreError::InvalidInput(format!("Invalid add-on URL: {e}")))?;
        validate_public_http_url(&parsed)?;
        Self::build_internal(raw_url, base_url, false)
    }

    #[cfg(test)]
    pub(crate) fn new_allowing_loopback(raw_url: &str) -> CoreResult<Self> {
        let base_url = normalize_base_url(raw_url)?;
        Self::build_internal(raw_url, base_url, true)
    }

    fn build_internal(
        raw_url: &str,
        base_url: String,
        allow_loopback: bool,
    ) -> CoreResult<Self> {
        let mut builder = reqwest::Client::builder()
            .timeout(Duration::from_secs(ADDON_TIMEOUT_SECS))
            .redirect(Policy::none())
            .user_agent(concat!("BitChord/v", env!("CARGO_PKG_VERSION")));
        if !allow_loopback {
            builder = builder.dns_resolver(Arc::new(PublicOnlyDnsResolver));
        }
        let http = builder.build()?;
        Ok(Self {
            http,
            raw_url: raw_url.trim().to_string(),
            base_url,
            cache: Arc::new(Mutex::new(AddonClientCache::default())),
            #[cfg(test)]
            allow_loopback_for_tests: allow_loopback,
        })
    }

    async fn validate_request_url(&self, url: &Url) -> CoreResult<()> {
        #[cfg(test)]
        if self.allow_loopback_for_tests {
            if !matches!(url.scheme(), "http" | "https") {
                return Err(CoreError::InvalidInput(
                    "URL must use http or https".to_string(),
                ));
            }
            return Ok(());
        }
        validate_public_http_url_and_dns(url).await
    }

    /// Executes an HTTP GET with manual redirect handling (max 3 hops, stripping auth across origins)
    /// and HTTP 429 exponential backoff.
    async fn get_with_policy(
        &self,
        initial_url: Url,
        auth_header: Option<&str>,
    ) -> CoreResult<reqwest::Response> {
        self.validate_request_url(&initial_url).await?;

        {
            let guard = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(until) = guard.quiet_until {
                if until > Instant::now() {
                    return Err(CoreError::Addon(
                        "Add-on is temporarily rate-limited (HTTP 429 backoff)".to_string(),
                    ));
                }
            }
        }

        let mut attempt: u32 = 0;
        loop {
            let mut current_url = initial_url.clone();
            let mut current_auth = auth_header.map(str::to_string);

            let resp = 'redirects: {
                for _hop in 0..=MAX_REDIRECTS {
                    let mut req = self
                        .http
                        .get(current_url.clone())
                        .header(ACCEPT, "application/json")
                        .header(USER_AGENT, concat!("BitChord/v", env!("CARGO_PKG_VERSION")));
                    if let Some(auth) = current_auth.as_deref() {
                        req = req.header(AUTHORIZATION, auth);
                    }
                    let resp = req.send().await?;
                    if resp.status().is_redirection() {
                        if let Some(loc) = resp.headers().get(LOCATION).and_then(|v| v.to_str().ok())
                        {
                            let next_url = current_url.join(loc).map_err(|e| {
                                CoreError::Addon(format!("Invalid redirect URL: {e}"))
                            })?;
                            self.validate_request_url(&next_url).await?;
                            let same_origin = next_url.scheme() == current_url.scheme()
                                && next_url.host_str() == current_url.host_str()
                                && next_url.port_or_known_default()
                                    == current_url.port_or_known_default();
                            if !same_origin {
                                current_auth = None;
                            }
                            current_url = next_url;
                            continue;
                        }
                    }
                    break 'redirects resp;
                }
                return Err(CoreError::Addon("Too many add-on redirects".to_string()));
            };

            if resp.status().as_u16() == 429 {
                let retry_after_secs = resp
                    .headers()
                    .get(RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.trim().parse::<u64>().ok());
                let backoff = retry_after_secs
                    .map(Duration::from_secs)
                    .unwrap_or_else(|| Duration::from_millis(500u64 << attempt))
                    .min(Duration::from_secs(8));

                {
                    let mut guard = self.cache.lock().unwrap_or_else(|e| e.into_inner());
                    guard.quiet_until = Some(Instant::now() + backoff);
                }

                if attempt < MAX_429_RETRIES {
                    attempt += 1;
                    tokio::time::sleep(backoff).await;
                    continue;
                }
                return Err(CoreError::Addon(
                    "Add-on rate limited (HTTP 429) after retries".to_string(),
                ));
            }

            return Ok(resp);
        }
    }

    /// Identifies the add-on: fetches explicit `*.json` URL or `<base_url>/manifest.json`,
    /// falling back to a `/search?q=music` probe if `manifest.json` returns HTTP 404.
    pub async fn identify(&self) -> CoreResult<AddonManifest> {
        {
            let guard = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((manifest, expires_at)) = &guard.manifest {
                if *expires_at > Instant::now() {
                    return Ok(manifest.clone());
                }
            }
        }

        let explicit_json = self
            .raw_url
            .trim_end_matches('/')
            .to_ascii_lowercase()
            .ends_with(".json");
        let manifest_url_str = if explicit_json {
            self.raw_url.trim_end_matches('/').to_string()
        } else {
            format!("{}/manifest.json", self.base_url)
        };
        let manifest_url = Url::parse(&manifest_url_str)
            .map_err(|e| CoreError::Addon(format!("Invalid manifest URL: {e}")))?;

        let resp = self.get_with_policy(manifest_url, None).await?;
        if resp.status().as_u16() == 404 {
            // Fallback probe per docs/ADDON_PROTOCOL.md section 2.4
            let tracks = self.search("music").await?;
            let host = Url::parse(&self.base_url)
                .ok()
                .and_then(|u| u.host_str().map(str::to_string))
                .unwrap_or_else(|| "addon".to_string());
            let synthesized = AddonManifest {
                id: format!("synthetic.{host}"),
                name: host,
                version: "0.0.0".to_string(),
                description: format!("Manifest-less add-on ({} probe tracks)", tracks.len()),
                resources: vec!["search".to_string(), "stream".to_string()],
                settings: Vec::new(),
                allow_downloads: None,
                check_valid_lossless: None,
                bitchord_auth: None,
            };
            let mut guard = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            guard.manifest = Some((synthesized.clone(), Instant::now() + MANIFEST_SEARCH_TTL));
            return Ok(synthesized);
        }

        if !resp.status().is_success() {
            return Err(CoreError::Addon(format!(
                "Manifest request failed with HTTP {}",
                resp.status()
            )));
        }

        let manifest: AddonManifest = read_json_bounded(resp).await?;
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

        {
            let mut guard = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            guard.manifest = Some((manifest.clone(), Instant::now() + MANIFEST_SEARCH_TTL));
        }
        Ok(manifest)
    }

    /// Alias for `identify()` that fetches and validates `manifest.json`.
    pub async fn fetch_manifest(&self) -> CoreResult<AddonManifest> {
        self.identify().await
    }

    /// Queries `<base_url>/search?q=<query>`.
    pub async fn search(&self, query: &str) -> CoreResult<Vec<AddonTrack>> {
        self.search_with_params(query, None, None, None, None, &[])
            .await
    }

    /// Queries `<base_url>/search` with optional `title`, `artist`, `album`, `duration_ms`,
    /// and manifest setting parameters.
    pub async fn search_with_params(
        &self,
        query: &str,
        title: Option<&str>,
        artist: Option<&str>,
        album: Option<&str>,
        duration_ms: Option<u64>,
        extra_params: &[(String, String)],
    ) -> CoreResult<Vec<AddonTrack>> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        let mut endpoint = Url::parse(&format!("{}/search", self.base_url))
            .map_err(|e| CoreError::Addon(format!("Invalid search URL: {e}")))?;
        {
            let mut qp = endpoint.query_pairs_mut();
            qp.append_pair("q", trimmed);
            if let Some(t) = title.filter(|s| !s.trim().is_empty()) {
                qp.append_pair("title", t.trim());
            }
            if let Some(a) = artist.filter(|s| !s.trim().is_empty()) {
                qp.append_pair("artist", a.trim());
            }
            if let Some(al) = album.filter(|s| !s.trim().is_empty()) {
                qp.append_pair("album", al.trim());
            }
            if let Some(ms) = duration_ms.filter(|ms| *ms > 0) {
                qp.append_pair("duration_ms", &ms.to_string());
            }
            for (k, v) in extra_params {
                qp.append_pair(k, v);
            }
        }

        let cache_key = endpoint.as_str().to_string();
        {
            let guard = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((tracks, expires_at)) = guard.searches.get(&cache_key) {
                if *expires_at > Instant::now() {
                    return Ok(tracks.clone());
                }
            }
        }

        let resp = self.get_with_policy(endpoint, None).await?;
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
        let parsed: SearchResp = read_json_bounded(resp).await?;

        {
            let mut guard = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            guard.searches.insert(
                cache_key,
                (parsed.tracks.clone(), Instant::now() + MANIFEST_SEARCH_TTL),
            );
        }
        Ok(parsed.tracks)
    }

    /// Queries `<base_url>/stream/{encoded_track_id}` with path-segment escaping.
    pub async fn stream(&self, track_id: &str) -> CoreResult<Option<AddonStream>> {
        self.stream_with_params(track_id, &[]).await
    }

    /// Queries `<base_url>/stream/{encoded_track_id}` with path-segment escaping and setting params.
    pub async fn stream_with_params(
        &self,
        track_id: &str,
        extra_params: &[(String, String)],
    ) -> CoreResult<Option<AddonStream>> {
        let mut endpoint = Url::parse(&self.base_url)
            .map_err(|e| CoreError::Addon(format!("Invalid add-on URL: {e}")))?;
        endpoint
            .path_segments_mut()
            .map_err(|_| CoreError::Addon("Add-on base URL cannot be a base".to_string()))?
            .push("stream")
            .push(track_id);
        if !extra_params.is_empty() {
            let mut qp = endpoint.query_pairs_mut();
            for (k, v) in extra_params {
                qp.append_pair(k, v);
            }
        }

        let cache_key = endpoint.as_str().to_string();
        {
            let guard = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((stream, expires_at)) = guard.streams.get(&cache_key) {
                if *expires_at > Instant::now() {
                    return Ok(stream.clone());
                }
            }
        }

        let resp = self.get_with_policy(endpoint, None).await?;
        if resp.status().as_u16() == 404 {
            return Ok(None);
        }
        if !resp.status().is_success() {
            return Err(CoreError::Addon(format!(
                "Add-on stream lookup failed with HTTP {}",
                resp.status()
            )));
        }
        let stream: AddonStream = read_json_bounded(resp).await?;
        let result = if stream.is_valid_playable() {
            Some(stream)
        } else {
            if let Some(err) = stream.error.as_deref().filter(|s| !s.trim().is_empty()) {
                let redacted_err = redact_sensitive_urls(err);
                tracing::debug!(track_id, err = %redacted_err, "Add-on stream returned error");
            }
            None
        };

        {
            let mut guard = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            guard
                .streams
                .insert(cache_key, (result.clone(), Instant::now() + STREAM_TTL));
        }
        Ok(result)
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

    pub fn list_enabled(&self) -> CoreResult<Vec<AddonConfig>> {
        self.db.list_enabled_addons()
    }

    pub fn get(&self, addon_id: &str) -> CoreResult<Option<AddonConfig>> {
        self.db.get_addon(addon_id)
    }

    /// Fetches `manifest.json` from `raw_url` (with fallback probe) and installs it into SQLite.
    pub async fn install_from_url(&self, raw_url: &str) -> CoreResult<AddonConfig> {
        let client = AddonClient::new(raw_url)?;
        let manifest = client.identify().await?;
        let existing = self.db.list_addons()?;
        let next_priority = existing
            .iter()
            .map(|a| a.priority)
            .max()
            .map_or(0, |max| max + 1);

        let quality_setting = manifest
            .settings
            .iter()
            .find(|s| s.key.eq_ignore_ascii_case("quality"));

        let quality_options_json = quality_setting
            .map(|s| serde_json::to_string(&s.options).unwrap_or_else(|_| "[]".to_string()))
            .unwrap_or_else(|| "[]".to_string());

        let picked_quality = quality_setting
            .and_then(|s| s.default.as_ref().and_then(value_to_query_string));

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
            picked_quality,
        };
        self.db.upsert_addon(&config)?;
        Ok(config)
    }

    pub fn set_enabled(&self, addon_id: &str, enabled: bool) -> CoreResult<bool> {
        self.db.set_addon_enabled(addon_id, enabled)
    }

    pub fn set_priority(&self, addon_id: &str, priority: i32) -> CoreResult<bool> {
        self.db.set_addon_priority(addon_id, priority)
    }

    pub fn reorder(&self, ordered_ids: &[String]) -> CoreResult<()> {
        self.db.reorder_addons(ordered_ids)
    }

    pub fn set_picked_quality(
        &self,
        addon_id: &str,
        picked_quality: Option<&str>,
    ) -> CoreResult<bool> {
        self.db.set_addon_picked_quality(addon_id, picked_quality)
    }

    pub fn remove(&self, addon_id: &str) -> CoreResult<bool> {
        self.db.remove_addon(addon_id)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::models::{AddonSetting, AddonSettingOption};

    #[test]
    fn test_manifest_settings_for_tier() {
        let manifest = AddonManifest {
            id: "com.example.hires".to_string(),
            name: "Hi-Res".to_string(),
            version: "1.0.0".to_string(),
            description: String::new(),
            resources: vec!["search".to_string(), "stream".to_string()],
            settings: vec![
                AddonSetting {
                    key: "quality".to_string(),
                    default: Some(json!("LOSSLESS")),
                    options: vec![
                        AddonSettingOption {
                            value: Some(json!("HI_RES_LOSSLESS")),
                            label: Some(json!("Hi-Res")),
                        },
                        AddonSettingOption {
                            value: Some(json!("LOSSLESS")),
                            label: Some(json!("Lossless")),
                        },
                        AddonSettingOption {
                            value: Some(json!("HIGH_320")),
                            label: Some(json!("High")),
                        },
                    ],
                },
                AddonSetting {
                    key: "region".to_string(),
                    default: Some(json!("US")),
                    options: vec![],
                },
            ],
            allow_downloads: Some(json!(1)),
            check_valid_lossless: Some(json!("true")),
            bitchord_auth: Some(json!(0)),
        };

        let flags = manifest.capability_flags();
        assert!(flags.allow_downloads);
        assert!(flags.check_valid_lossless);
        assert!(!flags.bitchord_auth);

        let lossless_params =
            manifest.settings_for_tier(AddonQualityTier::Lossless, Some("LOSSLESS"), true);
        assert!(lossless_params.contains(&("quality".to_string(), "LOSSLESS".to_string())));
        assert!(lossless_params.contains(&("region".to_string(), "US".to_string())));
        assert!(lossless_params.contains(&("atmos".to_string(), "auto".to_string())));

        let high_params = manifest.settings_for_tier(AddonQualityTier::High, None, false);
        assert!(high_params.contains(&("quality".to_string(), "HIGH_320".to_string())));
    }

    #[test]
    fn test_validate_public_http_url_rejects_ssrf_targets() {
        let blocked = [
            "http://127.0.0.1/manifest.json",
            "http://127.0.0.2:8080/manifest.json",
            "http://[::1]/manifest.json",
            "http://169.254.169.254/latest/meta-data/",
            "http://192.168.1.1/manifest.json",
            "http://10.0.0.1/manifest.json",
            "http://172.16.0.1/manifest.json",
            "http://localhost/manifest.json",
            "http://api.localhost:3000/manifest.json",
            "http://0.0.0.0/manifest.json",
            "http://[::]/manifest.json",
            "http://100.64.0.1/manifest.json",
            "http://[fc00::1]/manifest.json",
            "http://[fd12:3456::1]/manifest.json",
            "http://[fe80::1]/manifest.json",
            "http://[::ffff:127.0.0.1]/manifest.json",
            "http://224.0.0.1/manifest.json",
            "http://255.255.255.255/manifest.json",
            "ftp://example.com/manifest.json",
            "file:///etc/passwd",
        ];

        for raw in blocked {
            let parsed = Url::parse(raw).expect("valid test URL syntax");
            assert!(
                validate_public_http_url(&parsed).is_err(),
                "expected SSRF/invalid URL to be rejected: {raw}"
            );
            assert!(
                AddonClient::new(raw).is_err(),
                "expected AddonClient::new to reject: {raw}"
            );
        }

        let allowed = [
            "https://addon.example.com/manifest.json",
            "https://1.1.1.1/manifest.json",
            "http://[2606:4700:4700::1111]/manifest.json",
        ];

        for raw in allowed {
            let parsed = Url::parse(raw).expect("valid test URL syntax");
            assert!(
                validate_public_http_url(&parsed).is_ok(),
                "expected public URL to be allowed: {raw}"
            );
            assert!(
                AddonClient::new(raw).is_ok(),
                "expected AddonClient::new to allow: {raw}"
            );
        }

        // Internal test helper still allows loopback for mock server tests.
        assert!(AddonClient::new_allowing_loopback("http://127.0.0.1:8080/manifest.json").is_ok());
    }

    #[test]
    fn test_redact_sensitive_urls_strips_paths_queries_and_credentials() {
        let msg = "error sending request for url (https://addon.example.com/secret-token-xyz/search?q=test&key=999): connection refused";
        assert_eq!(
            redact_sensitive_urls(msg),
            "error sending request for url (https://addon.example.com/<redacted>): connection refused"
        );

        let with_creds = concat!(
            "Failed contacting https://",
            "user",
            ":",
            "supersecret",
            "@my.addon.io:8443/v1/private/manifest.json."
        );
        assert_eq!(
            redact_sensitive_urls(with_creds),
            "Failed contacting https://my.addon.io:8443/<redacted>."
        );

        let origin_only = "Reachable host: https://addon.example.com/";
        assert_eq!(
            redact_sensitive_urls(origin_only),
            "Reachable host: https://addon.example.com"
        );

        let plain = "No URLs here at all";
        assert_eq!(redact_sensitive_urls(plain), plain);
    }

    #[tokio::test]
    async fn test_public_only_dns_resolver_blocks_forbidden_targets() {
        for blocked_host in [
            "localhost",
            "api.localhost",
            "127.0.0.1",
            "::1",
            "169.254.169.254",
            "192.168.1.1",
            "10.0.0.1",
            "::ffff:127.0.0.1",
        ] {
            let err = resolve_public_addrs(blocked_host)
                .await
                .expect_err(&format!("expected {blocked_host} to be rejected"));
            assert_eq!(err.kind(), std::io::ErrorKind::PermissionDenied);
        }

        let public = resolve_public_addrs("1.1.1.1")
            .await
            .expect("public literal IP should be allowed");
        assert!(!public.is_empty());
    }

    #[tokio::test]
    async fn test_public_only_dns_resolver_blocks_reqwest_connection() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind local test listener");
        let port = listener.local_addr().unwrap().port();
        let _accept_task = tokio::spawn(async move {
            let _ = listener.accept().await;
        });

        let client = reqwest::Client::builder()
            .dns_resolver(Arc::new(PublicOnlyDnsResolver))
            .no_proxy()
            .build()
            .expect("build test client");

        let res = client
            .get(format!("http://localhost:{port}/manifest.json"))
            .send()
            .await;
        assert!(
            res.is_err(),
            "PublicOnlyDnsResolver must block connection to localhost"
        );
    }
}
