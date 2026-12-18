//! YouTube player-script (`base.js`) fetching + `signatureCipher` / `n`-parameter solving.
//!
//! Only the *extracted helper functions* (signature decipher + `n` transform) are evaluated, inside
//! a fresh pure-Rust `boa_engine` context with strict loop / recursion limits and a wall-clock
//! timeout, so a solve completes in a few milliseconds. The full multi-megabyte `base.js` is never
//! executed. Error messages never contain URLs, signatures or cookies.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use boa_engine::{Context, Source};
use regex::Regex;
use reqwest::header::USER_AGENT;
use thiserror::Error;

use crate::error::CoreError;
use crate::innertube::{MUSIC_ORIGIN, WEB_USER_AGENT};

/// Player script cache TTL (6 hours).
pub const PLAYER_TTL: Duration = Duration::from_secs(6 * 60 * 60);
/// Hard wall-clock bound for one JS evaluation.
const JS_TIMEOUT: Duration = Duration::from_secs(3);
/// Loop-iteration bound inside the JS evaluator.
const JS_LOOP_LIMIT: u64 = 2_000_000;
/// Recursion bound inside the JS evaluator.
const JS_RECURSION_LIMIT: usize = 128;
/// Maximum allowed `base.js` / page response size (15 MiB).
pub const MAX_PLAYER_SCRIPT_BYTES: usize = 15 * 1024 * 1024;
/// Maximum candidate matches inspected by dynamic-regex loops.
const MAX_CIPHER_CANDIDATES: usize = 128;
/// Maximum HTTP redirects followed by `CipherSolver`.
const MAX_CIPHER_REDIRECTS: usize = 5;
/// Exact host allowlist for YouTube player script (`base.js`) URLs.
pub const PLAYER_JS_ALLOWED_HOSTS: &[&str] =
    &["www.youtube.com", "music.youtube.com", "www.gstatic.com"];

static RE_PLAYER_JS_URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#""(?:PLAYER_JS_URL|jsUrl)"\s*:\s*"([^"]+?base\.js)""#)
        .expect("valid static regex")
});
static RE_PLAYER_HASH_PATH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"/s/player/([0-9a-fA-F]{8})/").expect("valid static regex"));
static RE_STS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:signatureTimestamp|sts)\s*[:=]\s*(\d{5})").expect("valid static regex")
});
static RE_VISITOR_DATA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#""(?:VISITOR_DATA|visitorData)"\s*:\s*"([A-Za-z0-9%_\-=]{10,})""#)
        .expect("valid static regex")
});
static RE_STRING_TABLE_SPLIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(STRING_TABLE_SPLIT_PAT).expect("valid static regex"));
static RE_SIG_CALL_NESTED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"([A-Za-z_$][A-Za-z0-9_$]*)\(\s*(\d+(?:\s*,\s*\d+)?)\s*,\s*([A-Za-z_$][A-Za-z0-9_$]*)\(\s*(\d+(?:\s*,\s*\d+)?)\s*,\s*[A-Za-z_$][A-Za-z0-9_$]*(?:\.s|\.get\(\s*["']s["']\s*\))\s*\)\s*\)"#,
    )
    .expect("valid static regex")
});
static RE_SIG_CALL_DECODE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"([A-Za-z_$][A-Za-z0-9_$]*)\(\s*(\d+(?:\s*,\s*\d+)?)\s*,\s*decodeURIComponent\(\s*[A-Za-z_$][A-Za-z0-9_$]*(?:\.s|\.get\(\s*["']s["']\s*\))\s*\)\s*\)"#,
    )
    .expect("valid static regex")
});
static RE_SIG_CALL_DIRECT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?:^|[=,(&\s])([A-Za-z_$][A-Za-z0-9_$]*)\(\s*(\d+(?:\s*,\s*\d+)?)\s*,\s*[A-Za-z_$][A-Za-z0-9_$]*(?:\.s|\.get\(\s*["']s["']\s*\))\s*\)"#,
    )
    .expect("valid static regex")
});
static RE_SIG_HELPER_OBJ: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?:^|[;,{}\n])\s*(?:(?:var|let|const)\s+)?([A-Za-z_$][A-Za-z0-9_$]*)\s*=\s*\{\s*(?:[A-Za-z0-9_$]+|"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*')\s*:\s*function"#,
    )
    .expect("valid static regex")
});
static RE_CLASSIC_SIG_ASSIGN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?:^|[^A-Za-z0-9_$.])([A-Za-z_$][A-Za-z0-9_$]*)\s*=\s*function\(\s*([a-zA-Z_$][A-Za-z0-9_$]*)\s*\)\s*\{\s*([a-zA-Z_$][A-Za-z0-9_$]*)\s*=\s*([a-zA-Z_$][A-Za-z0-9_$]*)\.split\(\s*(?:""|'')\s*\)"#,
    )
    .expect("valid static regex")
});
static RE_CLASSIC_SIG_DECL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?:^|[^A-Za-z0-9_$.])function\s+([A-Za-z_$][A-Za-z0-9_$]*)\(\s*([a-zA-Z_$][A-Za-z0-9_$]*)\s*\)\s*\{\s*([a-zA-Z_$][A-Za-z0-9_$]*)\s*=\s*([a-zA-Z_$][A-Za-z0-9_$]*)\.split\(\s*(?:""|'')\s*\)"#,
    )
    .expect("valid static regex")
});
static RE_N_CALL_LEGACY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\.get\("n"\)\)&&\([A-Za-z]=([A-Za-z0-9_$]+)(?:\[(\d+)\])?\([A-Za-z0-9]\)"#)
        .expect("valid static regex")
});
static RE_N_EXPORT_ARRAY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"\.get\(\s*["']n["']\s*\)\s*\)&&\(\s*[A-Za-z0-9_$]+\s*=\s*([A-Za-z0-9_$]+)\[(\d+)\]\(\s*[A-Za-z0-9_$]+\s*\)"#,
    )
    .expect("valid static regex")
});
static RE_N_EXPORT_DIRECT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"\.get\(\s*["']n["']\s*\)\s*\)&&\(\s*[A-Za-z0-9_$]+\s*=\s*([A-Za-z0-9_$]+)\(\s*[A-Za-z0-9_$]+\s*\)"#,
    )
    .expect("valid static regex")
});
static RE_N_EXPORT_DISP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"\.get\(\s*["']n["']\s*\)\s*\)&&\(\s*[A-Za-z0-9_$]+\s*=\s*([A-Za-z0-9_$]+)\(\s*(\d+(?:\s*,\s*\d+)?)\s*,\s*[A-Za-z0-9_$]+\s*\)"#,
    )
    .expect("valid static regex")
});
static RE_N_EXPORT_TBL_DISP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"([A-Za-z0-9_$]+)\.get\(\s*([A-Za-z0-9_$]+)\[(\d+)\]\s*\)\s*\)&&\(\s*([A-Za-z0-9_$]+)\s*=\s*([A-Za-z0-9_$]+)\(\s*(\d+(?:\s*,\s*\d+)?)\s*,\s*[A-Za-z0-9_$]+\s*\)\s*,\s*([A-Za-z0-9_$]+)\.set\(\s*([A-Za-z0-9_$]+)\[(\d+)\]\s*,\s*([A-Za-z0-9_$]+)\s*\)"#,
    )
    .expect("valid static regex")
});
static RE_N_EXPORT_TBL_DIRECT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"([A-Za-z0-9_$]+)\.get\(\s*([A-Za-z0-9_$]+)\[(\d+)\]\s*\)\s*\)&&\(\s*([A-Za-z0-9_$]+)\s*=\s*([A-Za-z0-9_$]+)\(\s*[A-Za-z0-9_$]+\s*\)\s*,\s*([A-Za-z0-9_$]+)\.set\(\s*([A-Za-z0-9_$]+)\[(\d+)\]\s*,\s*([A-Za-z0-9_$]+)\s*\)"#,
    )
    .expect("valid static regex")
});
static RE_N_EXPORT_TBL_ARRAY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"([A-Za-z0-9_$]+)\.get\(\s*([A-Za-z0-9_$]+)\[(\d+)\]\s*\)\s*\)&&\(\s*([A-Za-z0-9_$]+)\s*=\s*([A-Za-z0-9_$]+)\[(\d+)\]\(\s*[A-Za-z0-9_$]+\s*\)\s*,\s*([A-Za-z0-9_$]+)\.set\(\s*([A-Za-z0-9_$]+)\[(\d+)\]\s*,\s*([A-Za-z0-9_$]+)\s*\)"#,
    )
    .expect("valid static regex")
});
static RE_N_EXPORT_XOR_SETTER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?:^|[^A-Za-z0-9_$.])([A-Za-z_$][A-Za-z0-9_$]*)\s*=\s*([A-Za-z_$][A-Za-z0-9_$]*)\s*\(\s*([A-Za-z_$][A-Za-z0-9_$]*)\s*\^\s*(\d+)\s*,\s*([A-Za-z_$][A-Za-z0-9_$]*)\s*\^\s*(\d+)\s*,\s*[A-Za-z_$][A-Za-z0-9_$]*\s*\)\s*,\s*[A-Za-z_$][A-Za-z0-9_$]*\s*\[\s*([A-Za-z_$][A-Za-z0-9_$]*)\s*\[\s*([A-Za-z_$][A-Za-z0-9_$]*)\s*\^\s*(\d+)\s*\]\s*\]\s*\(\s*([A-Za-z_$][A-Za-z0-9_$]*)\s*\[\s*([A-Za-z_$][A-Za-z0-9_$]*)\s*\^\s*(\d+)\s*\]\s*,\s*([A-Za-z_$][A-Za-z0-9_$]*)\s*\)"#,
    )
    .expect("valid static regex")
});
static RE_FN_ASSIGN_SIMPLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"([A-Za-z0-9_$]+)\s*=\s*function\s*\(").expect("valid static regex"));
static RE_FN_DECL_SIMPLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"function\s+([A-Za-z0-9_$]+)\s*\(").expect("valid static regex"));
static RE_S_EXPORT_TBL_ASSIGN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?:^|[^A-Za-z0-9_$.])([A-Za-z_$][A-Za-z0-9_$]*)\s*=\s*function\(\s*([a-zA-Z_$][A-Za-z0-9_$]*)\s*\)\s*\{\s*([a-zA-Z_$][A-Za-z0-9_$]*)\s*=\s*([a-zA-Z_$][A-Za-z0-9_$]*)\[([A-Za-z_$][A-Za-z0-9_$]*)\[(\d+)\]\]\(\s*(?:""|'')\s*\)"#,
    )
    .expect("valid static regex")
});
static RE_S_EXPORT_TBL_DECL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?:^|[^A-Za-z0-9_$.])function\s+([A-Za-z_$][A-Za-z0-9_$]*)\(\s*([a-zA-Z_$][A-Za-z0-9_$]*)\s*\)\s*\{\s*([a-zA-Z_$][A-Za-z0-9_$]*)\s*=\s*([a-zA-Z_$][A-Za-z0-9_$]*)\[([A-Za-z_$][A-Za-z0-9_$]*)\[(\d+)\]\]\(\s*(?:""|'')\s*\)"#,
    )
    .expect("valid static regex")
});
static RE_IIFE_FOOTER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\}\s*(?:\)\s*(?:\(\s*(?:(?:window|this|globalThis)\.)?_yt_player\b|\.call\s*\(\s*this\s*,\s*(?:(?:window|this|globalThis)\.)?_yt_player\b)|\(\s*(?:(?:window|this|globalThis)\.)?_yt_player\s*\)\s*\))",
    )
    .expect("valid static regex")
});
static RE_REDACT_URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\b(?:https?|wss?)://[^\s"'<>]+"#).expect("valid static regex")
});
static RE_REDACT_SAPISIDHASH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\bSAPISIDHASH\s+\S+").expect("valid static regex"));
static RE_REDACT_KV: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)["']?\b(?:sig|signature|pot|po_?token|key|n|s|sp|cookies?|sapisid|apisid|hsid|ssid|sid|__secure-[13]p(?:apisid|sid[a-z0-9_-]*)|authorization|sapisidhash|visitordata|visitor_data)\b["']?\s*[:=]\s*(?:"[^"]*"|'[^']*'|[^\s,;'"&}\]]+)"#,
    )
    .expect("valid static regex")
});

#[derive(Debug, Error)]
pub enum CipherError {
    #[error("player script fetch failed: {0}")]
    Fetch(String),
    #[error("player script parse failed: {0}")]
    Extract(String),
    #[error("signatureCipher parse failed: {0}")]
    BadCipher(String),
    #[error("js evaluation failed: {0}")]
    Eval(String),
}

impl From<CipherError> for CoreError {
    fn from(value: CipherError) -> Self {
        CoreError::InnerTube(value.to_string())
    }
}

/// Validates that `raw` is a trusted HTTPS YouTube `base.js` player script URL without
/// non-default port, query, fragment, userinfo, backslashes, or path traversal.
pub fn is_allowed_player_js_url(raw: &str) -> bool {
    if raw.contains('\\') || raw.contains("..") {
        return false;
    }
    let lower_raw = raw.to_ascii_lowercase();
    if lower_raw.contains("%2e%2e") || lower_raw.contains("%5c") {
        return false;
    }
    let Ok(url) = url::Url::parse(raw) else {
        return false;
    };
    if url.scheme() != "https"
        || url.port().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    if !PLAYER_JS_ALLOWED_HOSTS.contains(&host) {
        return false;
    }
    let path = url.path();
    if !path.starts_with("/s/player/") || !path.ends_with("/base.js") || path.contains('\\') {
        return false;
    }
    let Some(mid) = path
        .strip_prefix("/s/player/")
        .and_then(|s| s.strip_suffix("/base.js"))
    else {
        return false;
    };
    !mid.is_empty()
        && mid
            .split('/')
            .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

/// Validates that `raw` is an HTTPS YouTube media or HLS manifest URL hosted on `googlevideo.com`
/// (or a non-empty subdomain thereof) without embedded userinfo.
pub fn is_allowed_media_url(raw: &str) -> bool {
    let Ok(url) = url::Url::parse(raw) else {
        return false;
    };
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    host == "googlevideo.com"
        || host
            .strip_suffix(".googlevideo.com")
            .is_some_and(|sub| !sub.is_empty())
}

pub(crate) fn is_allowed_cipher_redirect_target(url: &url::Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url
            .host_str()
            .is_some_and(|h| PLAYER_JS_ALLOWED_HOSTS.contains(&h))
}

fn cipher_redirect_policy() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() > MAX_CIPHER_REDIRECTS {
            return attempt.error("too many redirects");
        }
        if is_allowed_cipher_redirect_target(attempt.url()) {
            attempt.follow()
        } else {
            attempt.error("disallowed cipher redirect target")
        }
    })
}

/// Redacts URLs and sensitive query/header/JSON fragments (`sig`, `pot`, `n`, `s`, `cookie`,
/// `sapisid`, `visitorData`, etc.) and truncates the output to `max_chars`.
pub fn redact_sensitive_log_str(raw: &str, max_chars: usize) -> String {
    let no_urls = RE_REDACT_URL.replace_all(raw, "[redacted]");
    let no_sapisid = RE_REDACT_SAPISIDHASH.replace_all(&no_urls, "[redacted]");
    let no_kv = RE_REDACT_KV.replace_all(&no_sapisid, "[redacted]");
    no_kv.chars().take(max_chars).collect()
}

/// A parsed `signatureCipher` (`s`, `sp`, `url`).
#[derive(Clone, PartialEq, Eq)]
pub struct ParsedCipher {
    pub url: String,
    pub s: Option<String>,
    /// Query parameter that carries the deciphered signature (defaults to `sig`).
    pub sp: String,
}

impl fmt::Debug for ParsedCipher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let url_host = url::Url::parse(&self.url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string));
        f.debug_struct("ParsedCipher")
            .field("url_host", &url_host)
            .field("has_s", &self.s.is_some())
            .field("sp", &self.sp)
            .finish()
    }
}

/// Parses a URL-encoded `signatureCipher` / `cipher` string.
pub fn parse_signature_cipher(raw: &str) -> Result<ParsedCipher, CipherError> {
    let mut url = None;
    let mut s = None;
    let mut sp = None;
    for (k, v) in url::form_urlencoded::parse(raw.trim().as_bytes()) {
        match k.as_ref() {
            "url" => url = Some(v.into_owned()),
            "s" => s = Some(v.into_owned()),
            "sp" => sp = Some(v.into_owned()),
            _ => {}
        }
    }
    let url = url
        .filter(|u| is_allowed_media_url(u))
        .ok_or_else(|| CipherError::BadCipher("missing or disallowed media url".into()))?;
    let sp = sp
        .filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or_else(|| "sig".to_string());
    Ok(ParsedCipher { url, s, sp })
}

/// Extracts the `base.js` URL from a YouTube Music HTML page or `iframe_api` payload.
pub fn extract_player_url(text: &str) -> Option<String> {
    let norm = text.replace("\\/", "/");
    if let Some(c) = RE_PLAYER_JS_URL.captures(&norm) {
        let candidate = absolutize(&c[1]);
        if is_allowed_player_js_url(&candidate) {
            return Some(candidate);
        }
    }
    RE_PLAYER_HASH_PATH.captures(&norm).and_then(|c| {
        let candidate = format!(
            "https://www.youtube.com/s/player/{}/player_ias.vflset/en_US/base.js",
            &c[1]
        );
        is_allowed_player_js_url(&candidate).then_some(candidate)
    })
}

fn absolutize(path: &str) -> String {
    if path.starts_with("http") {
        path.to_string()
    } else if path.starts_with("//") {
        format!("https:{path}")
    } else {
        format!("https://www.youtube.com{path}")
    }
}

/// Extracts `signatureTimestamp` (`sts`) from `base.js`.
pub fn extract_sts(js: &str) -> Option<u32> {
    RE_STS.captures(js).and_then(|c| c[1].parse().ok())
}

/// Extracts `visitorData` from a YouTube Music HTML page.
pub fn extract_visitor_data(html: &str) -> Option<String> {
    RE_VISITOR_DATA.captures(html).map(|c| c[1].to_string())
}

/// Returns the index of the `}` matching the `{` at `open`, skipping string literals.
fn balanced_end(src: &str, open: usize) -> Option<usize> {
    let bytes = src.as_bytes();
    if bytes.get(open) != Some(&b'{') {
        return None;
    }
    let mut depth = 0usize;
    let mut i = open;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' {
                i += 1;
            } else if b == q {
                quote = None;
            }
        } else {
            match b {
                b'"' | b'\'' | b'`' => quote = Some(b),
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i);
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    None
}

/// Extracts `function(args){...}` starting at the first `function` at/after `from`.
fn extract_function_expr(js: &str, from: usize) -> Option<String> {
    let rel = js[from..].find("function")?;
    let start = from + rel;
    let brace = start + js[start..].find('{')?;
    let end = balanced_end(js, brace)?;
    Some(js[start..=end].to_string())
}

fn identifier_tokens(body: &str) -> HashSet<&str> {
    let mut out = HashSet::new();
    let bytes = body.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i] as char;
        if c.is_ascii_alphabetic() || c == '_' || c == '$' {
            let s = i;
            while i < bytes.len() {
                let c = bytes[i] as char;
                if c.is_ascii_alphanumeric() || c == '_' || c == '$' {
                    i += 1;
                } else {
                    break;
                }
            }
            out.insert(&body[s..i]);
        } else {
            i += 1;
        }
    }
    out
}

const STRING_TABLE_SPLIT_PAT: &str = r#"(?:^|[;,{}\n])\s*(?:(?:var|let|const)\s+)?([A-Za-z_$][A-Za-z0-9_$]*)\s*=\s*("(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*')\s*\.split\(\s*("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*')\s*\)"#;

fn strip_js_quotes(lit: &str) -> &str {
    if lit.len() >= 2
        && ((lit.starts_with('"') && lit.ends_with('"'))
            || (lit.starts_with('\'') && lit.ends_with('\'')))
    {
        &lit[1..lit.len() - 1]
    } else {
        lit
    }
}

fn unescape_js_string(inner: &str) -> String {
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            None => break,
            Some('\n') => {}
            Some('\r') => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
            }
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('b') => out.push('\u{0008}'),
            Some('f') => out.push('\u{000C}'),
            Some('v') => out.push('\u{000B}'),
            Some('0') => out.push('\0'),
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some('\'') => out.push('\''),
            Some('x') => {
                let h1 = chars.next();
                let h2 = chars.next();
                if let (Some(a), Some(b)) = (h1, h2) {
                    let hex = [a, b].into_iter().collect::<String>();
                    if let Ok(v) = u8::from_str_radix(&hex, 16) {
                        out.push(char::from(v));
                    }
                }
            }
            Some('u') => {
                if chars.peek() == Some(&'{') {
                    chars.next();
                    let mut hex = String::new();
                    while let Some(&nc) = chars.peek() {
                        chars.next();
                        if nc == '}' {
                            break;
                        }
                        hex.push(nc);
                    }
                    if let Ok(v) = u32::from_str_radix(&hex, 16) {
                        if let Some(ch) = char::from_u32(v) {
                            out.push(ch);
                        }
                    }
                } else {
                    let mut hex = String::with_capacity(4);
                    for _ in 0..4 {
                        if let Some(h) = chars.next() {
                            hex.push(h);
                        }
                    }
                    if hex.len() == 4 {
                        if let Ok(v) = u32::from_str_radix(&hex, 16) {
                            if let Some(ch) = char::from_u32(v) {
                                out.push(ch);
                            }
                        }
                    }
                }
            }
            Some(other) => out.push(other),
        }
    }
    out
}

fn string_table_ranges(js: &str) -> Vec<(usize, usize)> {
    RE_STRING_TABLE_SPLIT
        .captures_iter(js)
        .filter_map(|c| c.get(2).map(|m| (m.start(), m.end())))
        .collect()
}

fn find_outside_ranges(haystack: &str, needle: &str, ranges: &[(usize, usize)]) -> Option<usize> {
    let mut offset = 0usize;
    while let Some(rel) = haystack[offset..].find(needle) {
        let pos = offset + rel;
        if !ranges.iter().any(|&(s, e)| pos >= s && pos < e) {
            return Some(pos);
        }
        offset = pos + needle.len();
    }
    None
}

/// Collects `X="a;b;c".split(";")` string-table globals (with `var`/`let`/`const` or bare
/// assignment from a shared `var a,b,y;` list, double- or single-quoted) referenced by `body`.
fn referenced_string_tables(js: &str, body: &str) -> String {
    let used = identifier_tokens(body);
    let mut seen = HashSet::new();
    let mut out = String::new();
    for c in RE_STRING_TABLE_SPLIT.captures_iter(js) {
        if used.contains(&c[1]) && seen.insert(c[1].to_string()) {
            out.push_str(&format!("var {}={}.split({});", &c[1], &c[2], &c[3]));
        }
    }
    out
}

/// Returns `name=function(...){...}` (as `var name=...;`) for the first assignment or declaration of `name`.
fn extract_named_function(js: &str, name: &str) -> Option<String> {
    let esc = regex::escape(name);
    let re_assign = Regex::new(&format!(r"(?:^|[^A-Za-z0-9_$.]){esc}\s*=\s*function\s*\(")).ok()?;
    let re_decl = Regex::new(&format!(r"(?:^|[^A-Za-z0-9_$.])function\s+{esc}\s*\(")).ok()?;
    let m = match (re_assign.find(js), re_decl.find(js)) {
        (Some(a), Some(b)) => Some(if a.start() <= b.start() { a } else { b }),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }?;
    let f = extract_function_expr(js, m.start())?;
    Some(format!("var {name}={f};"))
}

#[derive(Debug, Clone)]
enum SigCallKind {
    Nested {
        disp: String,
        d_args: String,
        wrap: String,
        w_args: String,
    },
    WithDecode {
        disp: String,
        d_args: String,
    },
    Direct {
        disp: String,
        d_args: String,
    },
}

impl SigCallKind {
    fn disp(&self) -> &str {
        match self {
            Self::Nested { disp, .. }
            | Self::WithDecode { disp, .. }
            | Self::Direct { disp, .. } => disp,
        }
    }

    fn wrap(&self) -> Option<&str> {
        match self {
            Self::Nested { wrap, .. } => Some(wrap),
            Self::WithDecode { .. } | Self::Direct { .. } => None,
        }
    }

    fn to_js_call(&self, arg: &str, wrap_defined: bool) -> String {
        match self {
            Self::Nested {
                disp,
                d_args,
                wrap,
                w_args,
            } => {
                if wrap_defined {
                    format!("{disp}({d_args},{wrap}({w_args},{arg}))")
                } else {
                    format!("{disp}({d_args},{arg})")
                }
            }
            Self::WithDecode { disp, d_args } => {
                format!("{disp}({d_args},decodeURIComponent({arg}))")
            }
            Self::Direct { disp, d_args } => format!("{disp}({d_args},{arg})"),
        }
    }
}

fn compact_args(raw: &str) -> String {
    raw.chars().filter(|c| !c.is_ascii_whitespace()).collect()
}

fn find_sig_dispatcher_calls(js: &str) -> Vec<SigCallKind> {
    let mut out = Vec::new();
    for c in RE_SIG_CALL_NESTED
        .captures_iter(js)
        .take(MAX_CIPHER_CANDIDATES)
    {
        out.push(SigCallKind::Nested {
            disp: c[1].to_string(),
            d_args: compact_args(&c[2]),
            wrap: c[3].to_string(),
            w_args: compact_args(&c[4]),
        });
    }
    for c in RE_SIG_CALL_DECODE
        .captures_iter(js)
        .take(MAX_CIPHER_CANDIDATES)
    {
        out.push(SigCallKind::WithDecode {
            disp: c[1].to_string(),
            d_args: compact_args(&c[2]),
        });
    }
    for c in RE_SIG_CALL_DIRECT
        .captures_iter(js)
        .take(MAX_CIPHER_CANDIDATES)
    {
        out.push(SigCallKind::Direct {
            disp: c[1].to_string(),
            d_args: compact_args(&c[2]),
        });
    }
    out
}

/// Modern players route the signature through an opcode dispatcher with a string table:
/// `let l=D(4,5967,W(9,6879,k.s));` where `D` indexes `y[k^N]` and calls a helper object.
fn extract_sig_dispatcher(js: &str) -> Result<String, CipherError> {
    let err = |m: &str| CipherError::Extract(m.to_string());
    let calls = find_sig_dispatcher_calls(js);
    if calls.is_empty() {
        return Err(err("signature function not found"));
    }

    let mut last_err: Option<CipherError> = None;
    for call in calls.into_iter().take(MAX_CIPHER_CANDIDATES) {
        let Some(disp_def) = extract_named_function(js, call.disp()) else {
            last_err = Some(err("signature dispatcher"));
            continue;
        };
        let wrap_def = call
            .wrap()
            .and_then(|w| extract_named_function(js, w))
            .unwrap_or_default();
        let code = format!("{disp_def}{wrap_def}");

        // Helper objects (`var X={name:function(a,b){...}}` or bare `X={...}`) referenced from the dispatcher.
        let used = identifier_tokens(&code);
        let mut helpers = String::new();
        let mut seen = HashSet::new();
        let mut helper_err: Option<CipherError> = None;
        for h in RE_SIG_HELPER_OBJ.captures_iter(js) {
            let name = &h[1];
            if !used.contains(name) || !seen.insert(name.to_string()) {
                continue;
            }
            let Some(m) = h.get(0) else {
                continue;
            };
            let Some(rel_open) = js[m.start()..m.end()].rfind('{') else {
                helper_err = Some(err("signature helper"));
                continue;
            };
            let open = m.start() + rel_open;
            let Some(end) = balanced_end(js, open) else {
                helper_err = Some(err("signature helper body"));
                continue;
            };
            helpers.push_str(&format!("var {name}={};", &js[open..=end]));
        }
        if helpers.is_empty() {
            last_err = Some(helper_err.unwrap_or_else(|| err("signature helper object missing")));
            continue;
        }
        let scope = format!("{code}{helpers}");
        let tables = referenced_string_tables(js, &scope);
        if tables.is_empty() {
            last_err = Some(err("signature string table missing"));
            continue;
        }
        let call_js = call.to_js_call("s", !wrap_def.is_empty());
        return Ok(format!(
            "{tables}{helpers}{code}var __sigfn=function(s){{return {call_js};}};"
        ));
    }

    Err(last_err.unwrap_or_else(|| err("signature function not found")))
}

/// Builds a self-contained JS snippet defining `__sigfn(a)` from `base.js`.
pub fn extract_sig_snippet(js: &str) -> Result<String, CipherError> {
    let mut classic_matches = Vec::new();
    for c in RE_CLASSIC_SIG_ASSIGN.captures_iter(js) {
        if &c[2] == &c[3] && &c[2] == &c[4] {
            if let Some(m) = c.get(0) {
                classic_matches.push((m.start(), c[2].to_string()));
                if classic_matches.len() >= MAX_CIPHER_CANDIDATES {
                    break;
                }
            }
        }
    }
    if classic_matches.len() < MAX_CIPHER_CANDIDATES {
        for c in RE_CLASSIC_SIG_DECL.captures_iter(js) {
            if &c[2] == &c[3] && &c[2] == &c[4] {
                if let Some(m) = c.get(0) {
                    classic_matches.push((m.start(), c[2].to_string()));
                    if classic_matches.len() >= MAX_CIPHER_CANDIDATES {
                        break;
                    }
                }
            }
        }
    }

    for (start, arg) in classic_matches.into_iter().take(MAX_CIPHER_CANDIDATES) {
        let Some(func) = extract_function_expr(js, start) else {
            continue;
        };
        let Ok(helper_re) = Regex::new(&format!(
            r"([A-Za-z_$][A-Za-z0-9_$]*)\.[A-Za-z0-9_$]+\({}[,)]",
            regex::escape(&arg)
        )) else {
            continue;
        };
        let mut helpers = String::new();
        let mut seen = HashSet::new();
        let mut missing_helper = false;
        for c in helper_re.captures_iter(&func) {
            let name = c[1].to_string();
            if !seen.insert(name.clone()) {
                continue;
            }
            if seen.len() > MAX_CIPHER_CANDIDATES {
                missing_helper = true;
                break;
            }
            let Ok(decl) = Regex::new(&format!(
                r"(?:^|[;,{{}}\n])\s*(?:(?:var|let|const)\s+)?{}\s*=\s*\{{",
                regex::escape(&name)
            )) else {
                missing_helper = true;
                break;
            };
            let Some(dm) = decl.find(js) else {
                missing_helper = true;
                break;
            };
            let brace = dm.end() - 1;
            let Some(end) = balanced_end(js, brace) else {
                missing_helper = true;
                break;
            };
            helpers.push_str(&format!("var {name}={};", &js[brace..=end]));
        }
        if missing_helper || helpers.is_empty() {
            continue;
        }
        let tables = referenced_string_tables(js, &func);
        return Ok(format!("{tables}{helpers}var __sigfn={func};"));
    }

    extract_sig_dispatcher(js)
}

/// Builds a self-contained JS snippet defining `__nfn(a)` (the `n` throttling transform).
pub fn extract_n_snippet(js: &str) -> Result<String, CipherError> {
    let err = |m: &str| CipherError::Extract(m.to_string());
    let mut name: Option<(String, Option<usize>)> = None;
    if let Some(c) = RE_N_CALL_LEGACY.captures(js) {
        name = Some((c[1].to_string(), c.get(2).and_then(|m| m.as_str().parse().ok())));
    }

    let func = if let Some((mut fname, idx)) = name {
        if let Some(i) = idx {
            let arr = Regex::new(&format!(
                r"var\s+{}\s*=\s*\[([A-Za-z0-9_$,\s]+)\]",
                regex::escape(&fname)
            ))
            .map_err(|e| err(&e.to_string()))?;
            let c = arr.captures(js).ok_or_else(|| err("n function array not found"))?;
            fname = c[1]
                .split(',')
                .nth(i)
                .map(|s| s.trim().to_string())
                .ok_or_else(|| err("n function array index"))?;
        }
        let def = Regex::new(&format!(
            r"(?:^|[^A-Za-z0-9_$]){}\s*=\s*function\(",
            regex::escape(&fname)
        ))
        .map_err(|e| err(&e.to_string()))?;
        let m = def.find(js).ok_or_else(|| err("n function definition not found"))?;
        extract_function_expr(js, m.start()).ok_or_else(|| err("n function body"))?
    } else {
        // Fallback: locate the function containing the "enhanced_except_" guard string outside string tables.
        let ranges = string_table_ranges(js);
        let marker = find_outside_ranges(js, "enhanced_except_", &ranges)
            .or_else(|| {
                find_string_table_entry_with_prefix(js, "enhanced_except_")
                    .and_then(|(tbl, idx)| find_outside_ranges(js, &format!("{tbl}[{idx}]"), &ranges))
            })
            .ok_or_else(|| err("n function not found"))?;
        let start = js[..marker]
            .rfind("=function(")
            .ok_or_else(|| err("n function start not found"))?;
        extract_function_expr(js, start).ok_or_else(|| err("n function body"))?
    };

    let tables = referenced_string_tables(js, &func);
    Ok(format!("{tables}var __nfn={func};"))
}

fn find_string_table_splits(js: &str, table_name: &str) -> Vec<(String, String)> {
    let pat = format!(
        r#"(?:^|[;,{{\n])\s*(?:(?:var|let|const)\s+)?{}\s*=\s*("(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*')\s*\.split\(\s*("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*')\s*\)"#,
        regex::escape(table_name)
    );
    let Ok(re) = Regex::new(&pat) else {
        return Vec::new();
    };
    let mut matches: Vec<(usize, String, String)> = re
        .captures_iter(js)
        .take(MAX_CIPHER_CANDIDATES)
        .map(|c| {
            let raw_inner = strip_js_quotes(&c[1]);
            let delim_inner = strip_js_quotes(&c[2]);
            (
                raw_inner.len(),
                unescape_js_string(raw_inner),
                unescape_js_string(delim_inner),
            )
        })
        .collect();
    matches.sort_by(|a, b| b.0.cmp(&a.0));
    matches
        .into_iter()
        .map(|(_, raw, delim)| (raw, delim))
        .collect()
}

/// Looks up `tbl[idx]` in `X="a;b;c".split(";")` declarations/assignments inside `js`.
fn string_table_entry(js: &str, table_name: &str, idx: usize) -> Option<String> {
    for (raw_str, delim) in find_string_table_splits(js, table_name) {
        if let Some(entry) = raw_str.split(&delim).nth(idx) {
            return Some(entry.to_string());
        }
    }
    None
}

fn find_string_table_entry_with_prefix(js: &str, prefix: &str) -> Option<(String, usize)> {
    let mut candidates: Vec<(usize, String, String, String)> = RE_STRING_TABLE_SPLIT
        .captures_iter(js)
        .take(MAX_CIPHER_CANDIDATES)
        .map(|c| {
            let name = c[1].to_string();
            let raw_inner = strip_js_quotes(&c[2]);
            let delim_inner = strip_js_quotes(&c[3]);
            (
                raw_inner.len(),
                name,
                unescape_js_string(raw_inner),
                unescape_js_string(delim_inner),
            )
        })
        .collect();
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, name, raw_str, delim) in candidates {
        for (idx, entry) in raw_str.split(&delim).enumerate() {
            if entry.starts_with(prefix) {
                return Some((name, idx));
            }
        }
    }
    None
}

fn extract_n_export_expr(js: &str) -> Option<String> {
    // 1. Array call: .get("n"))&&(b=fn[0](b)
    if let Some(c) = RE_N_EXPORT_ARRAY.captures(js) {
        return Some(format!("function(v){{return {}[{}](v);}}", &c[1], &c[2]));
    }

    // 2. Direct call: .get("n"))&&(b=fn(b)
    if let Some(c) = RE_N_EXPORT_DIRECT.captures(js) {
        return Some(format!("function(v){{return {}(v);}}", &c[1]));
    }

    // 3. Dispatcher call: .get("n"))&&(b=disp(a[,b],v)
    if let Some(c) = RE_N_EXPORT_DISP.captures(js) {
        return Some(format!(
            "function(v){{return {}({},v);}}",
            &c[1],
            compact_args(&c[2])
        ));
    }

    // 4a. String-table indexed get/set with dispatcher args: obj.get(tbl[idx]))&&(res=fn(a[,b],arg),obj.set(tbl[idx],res)
    let mut checked = 0usize;
    for c in RE_N_EXPORT_TBL_DISP.captures_iter(js) {
        if &c[1] == &c[7]
            && &c[2] == &c[8]
            && &c[3] == &c[9]
            && &c[4] == &c[10]
        {
            checked += 1;
            if checked > MAX_CIPHER_CANDIDATES {
                break;
            }
            if let Ok(idx) = c[3].parse::<usize>() {
                if string_table_entry(js, &c[2], idx).as_deref() == Some("n") {
                    return Some(format!(
                        "function(v){{return {}({},v);}}",
                        &c[5],
                        compact_args(&c[6])
                    ));
                }
            }
        }
    }

    // 4b. String-table indexed get/set with direct call: obj.get(tbl[idx]))&&(res=fn(arg),obj.set(tbl[idx],res)
    let mut checked = 0usize;
    for c in RE_N_EXPORT_TBL_DIRECT.captures_iter(js) {
        if &c[1] == &c[6]
            && &c[2] == &c[7]
            && &c[3] == &c[8]
            && &c[4] == &c[9]
        {
            checked += 1;
            if checked > MAX_CIPHER_CANDIDATES {
                break;
            }
            if let Ok(idx) = c[3].parse::<usize>() {
                if string_table_entry(js, &c[2], idx).as_deref() == Some("n") {
                    return Some(format!("function(v){{return {}(v);}}", &c[5]));
                }
            }
        }
    }

    // 4c. String-table indexed get/set with array call: obj.get(tbl[idx]))&&(res=fn[arrIdx](arg),obj.set(tbl[idx],res)
    let mut checked = 0usize;
    for c in RE_N_EXPORT_TBL_ARRAY.captures_iter(js) {
        if &c[1] == &c[7]
            && &c[2] == &c[8]
            && &c[3] == &c[9]
            && &c[4] == &c[10]
        {
            checked += 1;
            if checked > MAX_CIPHER_CANDIDATES {
                break;
            }
            if let Ok(idx) = c[3].parse::<usize>() {
                if string_table_entry(js, &c[2], idx).as_deref() == Some("n") {
                    return Some(format!("function(v){{return {}[{}](v);}}", &c[5], &c[6]));
                }
            }
        }
    }

    // 4d. XOR-indexed string-table setter: res=fn(key^A,key^B,arg),obj[tbl[key^SET_XOR]](tbl[key^N_XOR],res)
    let mut checked = 0usize;
    for c in RE_N_EXPORT_XOR_SETTER.captures_iter(js) {
        let key = &c[3];
        let tbl = &c[7];
        if &c[5] != key
            || &c[8] != key
            || &c[11] != key
            || &c[10] != tbl
            || &c[1] != &c[13]
        {
            continue;
        }
        checked += 1;
        if checked > MAX_CIPHER_CANDIDATES {
            break;
        }
        let (Ok(a_xor), Ok(b_xor), Ok(set_xor), Ok(n_xor)) = (
            c[4].parse::<usize>(),
            c[6].parse::<usize>(),
            c[9].parse::<usize>(),
            c[12].parse::<usize>(),
        ) else {
            continue;
        };
        for (raw_str, delim) in find_string_table_splits(js, tbl) {
            let entries: Vec<&str> = raw_str.split(&delim).collect();
            for (set_idx, &entry) in entries.iter().enumerate() {
                if entry != "set" {
                    continue;
                }
                let key_val = set_xor ^ set_idx;
                let n_idx = key_val ^ n_xor;
                if entries.get(n_idx).copied() == Some("n") {
                    let arg_a = key_val ^ a_xor;
                    let arg_b = key_val ^ b_xor;
                    return Some(format!(
                        "function(v){{return {}({arg_a},{arg_b},v);}}",
                        &c[2]
                    ));
                }
            }
        }
    }

    // 5. Fallback: enclosing function containing "enhanced_except_" (or its string-table reference) outside string tables.
    let ranges = string_table_ranges(js);
    let marker = find_outside_ranges(js, "enhanced_except_", &ranges).or_else(|| {
        find_string_table_entry_with_prefix(js, "enhanced_except_")
            .and_then(|(tbl, idx)| find_outside_ranges(js, &format!("{tbl}[{idx}]"), &ranges))
    })?;
    let prefix = &js[..marker];
    let mut best: Option<(usize, String)> = None;
    for c in RE_FN_ASSIGN_SIMPLE.captures_iter(prefix) {
        if let Some(m) = c.get(0) {
            if best.as_ref().is_none_or(|(pos, _)| m.start() > *pos) {
                best = Some((m.start(), c[1].to_string()));
            }
        }
    }
    for c in RE_FN_DECL_SIMPLE.captures_iter(prefix) {
        if let Some(m) = c.get(0) {
            if best.as_ref().is_none_or(|(pos, _)| m.start() > *pos) {
                best = Some((m.start(), c[1].to_string()));
            }
        }
    }
    best.map(|(_, name)| format!("function(v){{return {name}(v);}}"))
}

fn extract_s_export_expr(js: &str) -> Option<String> {
    // 1. Dispatcher patterns matching extract_sig_dispatcher, preferring defined functions.
    let calls = find_sig_dispatcher_calls(js);
    for call in calls.iter().take(MAX_CIPHER_CANDIDATES) {
        if extract_named_function(js, call.disp()).is_some() {
            let wrap_ok = match call.wrap() {
                None => true,
                Some(w) => w == "decodeURIComponent" || extract_named_function(js, w).is_some(),
            };
            if wrap_ok {
                return Some(format!(
                    "function(v){{return {};}}",
                    call.to_js_call("v", true)
                ));
            }
        }
    }
    for call in calls.iter().take(MAX_CIPHER_CANDIDATES) {
        if matches!(call, SigCallKind::Nested { .. } | SigCallKind::WithDecode { .. }) {
            return Some(format!(
                "function(v){{return {};}}",
                call.to_js_call("v", true)
            ));
        }
    }

    // 2. Classic assignment or declaration (`a=a.split("")`).
    for c in RE_CLASSIC_SIG_ASSIGN.captures_iter(js) {
        if &c[2] == &c[3] && &c[2] == &c[4] {
            return Some(format!("function(v){{return {}(v);}}", &c[1]));
        }
    }
    for c in RE_CLASSIC_SIG_DECL.captures_iter(js) {
        if &c[2] == &c[3] && &c[2] == &c[4] {
            return Some(format!("function(v){{return {}(v);}}", &c[1]));
        }
    }

    // 3. String-table split: `a=a[tbl[idx]]("")`.
    let mut checked = 0usize;
    for c in RE_S_EXPORT_TBL_ASSIGN.captures_iter(js) {
        if &c[2] == &c[3] && &c[2] == &c[4] {
            checked += 1;
            if checked > MAX_CIPHER_CANDIDATES {
                break;
            }
            if let Ok(idx) = c[6].parse::<usize>() {
                if string_table_entry(js, &c[5], idx).as_deref() == Some("split") {
                    return Some(format!("function(v){{return {}(v);}}", &c[1]));
                }
            }
        }
    }
    let mut checked = 0usize;
    for c in RE_S_EXPORT_TBL_DECL.captures_iter(js) {
        if &c[2] == &c[3] && &c[2] == &c[4] {
            checked += 1;
            if checked > MAX_CIPHER_CANDIDATES {
                break;
            }
            if let Ok(idx) = c[6].parse::<usize>() {
                if string_table_entry(js, &c[5], idx).as_deref() == Some("split") {
                    return Some(format!("function(v){{return {}(v);}}", &c[1]));
                }
            }
        }
    }
    None
}

fn find_iife_footer(js: &str) -> Option<usize> {
    if let Some(idx) = js.rfind("})(_yt_player)") {
        return Some(idx);
    }
    RE_IIFE_FOOTER.find_iter(js).last().map(|m| m.start())
}

/// Result of patching a `base.js` bundle to expose cipher transform helpers on `window`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchedPlayerJs {
    pub code: String,
    pub has_n: bool,
    pub has_s: bool,
}

/// Patches a `base.js` bundle to export `window.__bc_n` and/or `window.__bc_s` immediately before
/// the final `_yt_player` IIFE footer, returning export presence flags alongside the patched code.
pub fn patch_player_js_exports_detailed(js: &str) -> Option<PatchedPlayerJs> {
    let footer_idx = find_iife_footer(js)?;
    let n_expr = extract_n_export_expr(js);
    let s_expr = extract_s_export_expr(js);
    if n_expr.is_none() && s_expr.is_none() {
        return None;
    }

    let has_n = n_expr.is_some();
    let has_s = s_expr.is_some();
    let mut exports = String::new();
    if let Some(n) = n_expr {
        exports.push_str(&format!(";try{{window.__bc_n={n};}}catch(_){{}}"));
    }
    if let Some(s) = s_expr {
        exports.push_str(&format!(";try{{window.__bc_s={s};}}catch(_){{}}"));
    }

    let mut code = String::with_capacity(js.len() + exports.len());
    code.push_str(&js[..footer_idx]);
    code.push_str(&exports);
    code.push_str(&js[footer_idx..]);
    Some(PatchedPlayerJs { code, has_n, has_s })
}

/// Patches a `base.js` bundle to export `window.__bc_n` and/or `window.__bc_s` immediately before
/// the final `_yt_player` IIFE footer so a browser context can invoke them directly.
pub fn patch_player_js_exports(js: &str) -> Option<String> {
    patch_player_js_exports_detailed(js).map(|p| p.code)
}

/// Evaluates `entry(input)` after `snippet` in a bounded, fresh JS context.
fn eval_snippet(snippet: &str, entry: &str, input: &str) -> Result<String, CipherError> {
    let mut ctx = Context::default();
    ctx.runtime_limits_mut().set_loop_iteration_limit(JS_LOOP_LIMIT);
    ctx.runtime_limits_mut().set_recursion_limit(JS_RECURSION_LIMIT);
    let quoted = serde_json::to_string(input).map_err(|e| CipherError::Eval(e.to_string()))?;
    let code = format!("{snippet}\n{entry}({quoted});");
    let value = ctx
        .eval(Source::from_bytes(&code))
        .map_err(|e| CipherError::Eval(sanitize(&e.to_string())))?;
    let js = value
        .to_string(&mut ctx)
        .map_err(|e| CipherError::Eval(sanitize(&e.to_string())))?;
    Ok(js.to_std_string_escaped())
}

/// Keeps JS error text short and free of URLs, cookies, or signed tokens.
fn sanitize(s: &str) -> String {
    redact_sensitive_log_str(s, 120)
}

/// Runs a snippet with a wall-clock timeout on a blocking thread.
async fn eval_bounded(
    snippet: String,
    entry: &'static str,
    input: String,
) -> Result<String, CipherError> {
    let task = tokio::task::spawn_blocking(move || eval_snippet(&snippet, entry, &input));
    match tokio::time::timeout(JS_TIMEOUT, task).await {
        Ok(Ok(r)) => r,
        Ok(Err(e)) => Err(CipherError::Eval(format!("join: {e}"))),
        Err(_) => Err(CipherError::Eval("timeout".into())),
    }
}

/// Returns the decoded value of query parameter `key`.
pub fn query_param(url: &str, key: &str) -> Option<String> {
    let q = url.split_once('?')?.1;
    let q = q.split('#').next().unwrap_or(q);
    url::form_urlencoded::parse(q.as_bytes())
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.into_owned())
}

/// Replaces (or appends) `key=value` in the query string; `value` is percent-encoded here.
pub fn set_query_param(url: &str, key: &str, value: &str) -> String {
    let enc: String = url::form_urlencoded::byte_serialize(value.as_bytes()).collect();
    let (base, frag) = match url.split_once('#') {
        Some((b, f)) => (b, Some(f)),
        None => (url, None),
    };
    let (path, query) = match base.split_once('?') {
        Some((p, q)) => (p, q),
        None => (base, ""),
    };
    let prefix = format!("{key}=");
    let mut replaced = false;
    let mut parts: Vec<String> = query
        .split('&')
        .filter(|s| !s.is_empty())
        .map(|seg| {
            if seg.starts_with(&prefix) {
                replaced = true;
                format!("{key}={enc}")
            } else {
                seg.to_string()
            }
        })
        .collect();
    if !replaced {
        parts.push(format!("{key}={enc}"));
    }
    let mut out = format!("{path}?{}", parts.join("&"));
    if let Some(f) = frag {
        out.push('#');
        out.push_str(f);
    }
    out
}

/// Cached, extracted player state.
pub struct PlayerScript {
    pub player_url: String,
    pub sts: Option<u32>,
    pub visitor_data: Option<String>,
    pub js_body: String,
    sig_snippet: Result<String, String>,
    n_snippet: Result<String, String>,
    fetched_at: Instant,
}

impl std::fmt::Debug for PlayerScript {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlayerScript")
            .field("player_url", &self.player_url)
            .field("sts", &self.sts)
            .field("has_visitor_data", &self.visitor_data.is_some())
            .field("js_len", &self.js_body.len())
            .field("sig_ok", &self.sig_snippet.is_ok())
            .field("n_ok", &self.n_snippet.is_ok())
            .finish()
    }
}

impl PlayerScript {
    /// Builds a script state from raw `base.js` text (also used by tests).
    pub fn from_js(player_url: String, js: &str, visitor_data: Option<String>) -> Self {
        Self::from_owned_js(player_url, js.to_string(), visitor_data)
    }

    fn from_owned_js(player_url: String, js_body: String, visitor_data: Option<String>) -> Self {
        Self {
            player_url,
            sts: extract_sts(&js_body),
            visitor_data,
            sig_snippet: extract_sig_snippet(&js_body).map_err(|e| e.to_string()),
            n_snippet: extract_n_snippet(&js_body).map_err(|e| e.to_string()),
            js_body,
            fetched_at: Instant::now(),
        }
    }

    fn is_fresh(&self) -> bool {
        self.fetched_at.elapsed() < PLAYER_TTL
    }
}

fn append_chunk_bounded(
    buf: &mut Vec<u8>,
    chunk: &[u8],
    max_bytes: usize,
) -> Result<(), CipherError> {
    if buf.len().saturating_add(chunk.len()) > max_bytes {
        return Err(CipherError::Fetch(format!(
            "response exceeds {} MiB limit",
            max_bytes / (1024 * 1024)
        )));
    }
    buf.extend_from_slice(chunk);
    Ok(())
}

/// Fetches/caches the YouTube Music player script and solves ciphers against it.
pub struct CipherSolver {
    http: reqwest::Client,
    cache: Mutex<Option<Arc<PlayerScript>>>,
    fetch_lock: tokio::sync::Mutex<()>,
    solved_n: Mutex<HashMap<String, String>>,
}

impl CipherSolver {
    pub fn new(_http: reqwest::Client) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(12))
            .redirect(cipher_redirect_policy())
            .build()
            .expect("failed to build CipherSolver HTTP client");
        Self {
            http,
            cache: Mutex::new(None),
            fetch_lock: tokio::sync::Mutex::new(()),
            solved_n: Mutex::new(HashMap::new()),
        }
    }

    /// Drops the cached player script so the next call re-fetches `base.js`.
    pub fn invalidate(&self) {
        *self.cache.lock().expect("cipher cache poisoned") = None;
        self.solved_n.lock().expect("cipher n cache poisoned").clear();
    }

    /// Installs a pre-built script (tests / warm start).
    pub fn install(&self, script: PlayerScript) {
        *self.cache.lock().expect("cipher cache poisoned") = Some(Arc::new(script));
    }

    fn cached(&self) -> Option<Arc<PlayerScript>> {
        self.cache
            .lock()
            .expect("cipher cache poisoned")
            .as_ref()
            .filter(|s| s.is_fresh())
            .cloned()
    }

    /// Returns the cached player script, fetching it when missing/expired (or when `force`).
    pub async fn player(&self, force: bool) -> Result<Arc<PlayerScript>, CipherError> {
        if force {
            self.invalidate();
        } else if let Some(s) = self.cached() {
            return Ok(s);
        }
        let _guard = self.fetch_lock.lock().await;
        if let Some(s) = self.cached() {
            return Ok(s);
        }
        let script = Arc::new(self.fetch().await?);
        *self.cache.lock().expect("cipher cache poisoned") = Some(script.clone());
        Ok(script)
    }

    async fn get_text_with_final_url(&self, url: &str) -> Result<(String, String), CipherError> {
        let mut resp = self
            .http
            .get(url)
            .header(USER_AGENT, WEB_USER_AGENT)
            .header("Accept-Language", "en-US,en;q=0.9")
            .send()
            .await
            .map_err(|e| CipherError::Fetch(e.without_url().to_string()))?;
        if !resp.status().is_success() {
            return Err(CipherError::Fetch(format!("HTTP {}", resp.status().as_u16())));
        }
        let final_url = resp.url().as_str().to_string();
        if resp
            .content_length()
            .is_some_and(|len| len > MAX_PLAYER_SCRIPT_BYTES as u64)
        {
            return Err(CipherError::Fetch(format!(
                "response exceeds {} MiB limit",
                MAX_PLAYER_SCRIPT_BYTES / (1024 * 1024)
            )));
        }
        let initial_cap = resp
            .content_length()
            .map(|len| (len as usize).min(2 * 1024 * 1024))
            .unwrap_or(0);
        let mut buf = Vec::with_capacity(initial_cap);
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| CipherError::Fetch(e.without_url().to_string()))?
        {
            append_chunk_bounded(&mut buf, &chunk, MAX_PLAYER_SCRIPT_BYTES)?;
        }
        let text = String::from_utf8(buf)
            .unwrap_or_else(|e| String::from_utf8_lossy(&e.into_bytes()).into_owned());
        Ok((final_url, text))
    }

    async fn get_text(&self, url: &str) -> Result<String, CipherError> {
        let (_, text) = self.get_text_with_final_url(url).await?;
        Ok(text)
    }

    async fn fetch(&self) -> Result<PlayerScript, CipherError> {
        let mut visitor_data = None;
        let mut player_url = None;
        if let Ok(html) = self.get_text(&format!("{MUSIC_ORIGIN}/")).await {
            visitor_data = extract_visitor_data(&html);
            player_url = extract_player_url(&html);
        }
        if player_url.is_none() {
            for fallback in [
                "https://www.youtube.com/iframe_api",
                "https://www.youtube.com/embed/",
            ] {
                if let Ok(text) = self.get_text(fallback).await {
                    if let Some(u) = extract_player_url(&text) {
                        player_url = Some(u);
                        break;
                    }
                }
            }
        }
        let player_url =
            player_url.ok_or_else(|| CipherError::Fetch("player url not found".into()))?;
        if !is_allowed_player_js_url(&player_url) {
            return Err(CipherError::Fetch(
                "rejected untrusted player_js_url".into(),
            ));
        }
        let (final_url, js) = self.get_text_with_final_url(&player_url).await?;
        if !is_allowed_player_js_url(&final_url) {
            return Err(CipherError::Fetch(
                "rejected untrusted final player_js_url".into(),
            ));
        }
        let script = tokio::task::spawn_blocking(move || {
            PlayerScript::from_owned_js(final_url, js, visitor_data)
        })
        .await
        .map_err(|e| CipherError::Extract(format!("join: {e}")))?;
        let player_tag = script
            .player_url
            .split("/s/player/")
            .nth(1)
            .and_then(|s| s.strip_suffix("/base.js"));
        tracing::debug!(
            sts = ?script.sts,
            player_tag = ?player_tag,
            sig_ok = script.sig_snippet.is_ok(),
            n_ok = script.n_snippet.is_ok(),
            sig_err = ?script.sig_snippet.as_ref().err().map(String::as_str),
            n_err = ?script.n_snippet.as_ref().err().map(String::as_str),
            "Loaded YouTube Music player script"
        );
        Ok(script)
    }

    /// `signatureTimestamp` for `/player` bodies (best effort).
    pub async fn signature_timestamp(&self) -> Option<u32> {
        self.player(false).await.ok().and_then(|p| p.sts)
    }

    /// Returns a previously cached `n` transform output for `raw`, if present.
    pub fn get_cached_n(&self, raw: &str) -> Option<String> {
        self.solved_n
            .lock()
            .expect("cipher n cache poisoned")
            .get(raw)
            .cloned()
    }

    /// Caches a solved `n` transform output, ignoring empty or `enhanced_except_` guard values.
    pub fn cache_solved_n(&self, raw: String, solved: String) {
        if raw.is_empty() || solved.is_empty() || solved.starts_with("enhanced_except_") {
            return;
        }
        self.solved_n
            .lock()
            .expect("cipher n cache poisoned")
            .insert(raw, solved);
    }

    /// Evaluates the extracted signature decipher snippet on `raw_s`.
    pub async fn solve_sig(&self, script: &PlayerScript, raw_s: &str) -> Result<String, CipherError> {
        let snippet = match script.sig_snippet.clone() {
            Ok(s) => s,
            Err(m) => return Err(CipherError::Extract(m)),
        };
        let sig = eval_bounded(snippet, "__sigfn", raw_s.to_string()).await?;
        if sig.is_empty() {
            return Err(CipherError::Eval("empty signature".into()));
        }
        Ok(sig)
    }

    /// Applies the `n` transform to `url` when it carries an `n` parameter.
    /// An `n` failure is non-fatal (the byte probe decides); the URL is returned unchanged.
    pub async fn transform_n(&self, script: &PlayerScript, url: &str) -> String {
        self.transform_n_with_status(script, url).await.0
    }

    /// Like [`Self::transform_n`], also returning a short status (`ok`, `skipped: ...`, `err: ...`).
    pub async fn transform_n_with_status(
        &self,
        script: &PlayerScript,
        url: &str,
    ) -> (String, String) {
        let Some(n) = query_param(url, "n") else {
            return (url.to_string(), "skipped: no n param".to_string());
        };
        if let Some(hit) = self.solved_n.lock().expect("cipher n cache poisoned").get(&n) {
            return (set_query_param(url, "n", hit), "ok".to_string());
        }
        let snippet = match script.n_snippet.clone() {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!("n-transform snippet unavailable; URL may be throttled");
                return (url.to_string(), format!("err: {e}"));
            }
        };
        match eval_bounded(snippet, "__nfn", n.clone()).await {
            Ok(out) if !out.is_empty() && !out.starts_with("enhanced_except_") => {
                self.solved_n
                    .lock()
                    .expect("cipher n cache poisoned")
                    .insert(n, out.clone());
                (set_query_param(url, "n", &out), "ok".to_string())
            }
            Ok(_) => {
                tracing::warn!("n-transform returned a guard value; URL may be throttled");
                (url.to_string(), "err: n-transform returned guard value".to_string())
            }
            Err(e) => {
                tracing::warn!(error = %e, "n-transform failed; URL may be throttled");
                (url.to_string(), format!("err: {e}"))
            }
        }
    }

    /// Deciphers a `signatureCipher` into a playable URL (signature appended via `sp`, `n` solved).
    pub async fn decipher(&self, signature_cipher: &str) -> Result<String, CipherError> {
        let report = self.decipher_detailed(signature_cipher).await;
        match (report.url, report.sig_error) {
            (_, Some(e)) => Err(e),
            (Some(url), None) => Ok(url),
            (None, None) => Err(CipherError::Extract("decipher produced no url".into())),
        }
    }

    /// Deciphers with separate `sig` / `n` statuses (for diagnostics). The URL is `None` only
    /// when the signature step failed; an `n` failure leaves `n` untouched.
    pub async fn decipher_detailed(&self, signature_cipher: &str) -> DecipherReport {
        let mut report = DecipherReport {
            url: None,
            sig_status: String::new(),
            n_status: "skipped: sig failed".to_string(),
            sig_error: None,
        };
        let parsed = match parse_signature_cipher(signature_cipher) {
            Ok(p) => p,
            Err(e) => return report.fail_sig(e),
        };
        let script = match self.player(false).await {
            Ok(s) => s,
            Err(e) => return report.fail_sig(e),
        };
        let mut url = parsed.url;
        if let Some(s) = parsed.s.as_deref() {
            match self.solve_sig(&script, s).await {
                Ok(sig) => {
                    url = set_query_param(&url, &parsed.sp, &sig);
                    report.sig_status = "ok".to_string();
                }
                Err(e) => return report.fail_sig(e),
            }
        } else {
            report.sig_status = "skipped: no s".to_string();
        }
        let (url, n_status) = self.transform_n_with_status(&script, &url).await;
        report.url = Some(url);
        report.n_status = n_status;
        report
    }
}

/// Outcome of a diagnostic decipher: per-step status strings.
pub struct DecipherReport {
    pub url: Option<String>,
    pub sig_status: String,
    pub n_status: String,
    sig_error: Option<CipherError>,
}

impl fmt::Debug for DecipherReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DecipherReport")
            .field("has_url", &self.url.is_some())
            .field("sig_status", &self.sig_status)
            .field("n_status", &self.n_status)
            .field("sig_error", &self.sig_error)
            .finish()
    }
}

impl DecipherReport {
    fn fail_sig(mut self, e: CipherError) -> Self {
        self.sig_status = format!("err: {e}");
        self.sig_error = Some(e);
        self
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE_JS: &str = r#"
var tbl="x;y".split(";");
var Xy={ab:function(a,b){a.splice(0,b)},cd:function(a){a.reverse()},ef:function(a,b){var c=a[0];a[0]=a[b%a.length];a[b%a.length]=c}};
Zq=function(a){a=a.split("");Xy.ef(a,3);Xy.cd(a,40);Xy.ab(a,2);return a.join("")};
Nf=function(a){var b=a.split(""),c=tbl;b.reverse();return b.join("")+c[1]};
g.x=function(){c.get("n"))&&(b=Nf(b),c.set("n",b))};
var cfg={signatureTimestamp:20512};
"#;

    #[test]
    fn parses_signature_cipher() {
        let raw = "s=AB%3DCD&sp=sig&url=https%3A%2F%2Frr1.googlevideo.com%2Fvideoplayback%3Fitag%3D141%26n%3Dabc";
        let p = parse_signature_cipher(raw).unwrap();
        assert_eq!(p.s.as_deref(), Some("AB=CD"));
        assert_eq!(p.sp, "sig");
        assert_eq!(
            p.url,
            "https://rr1.googlevideo.com/videoplayback?itag=141&n=abc"
        );
        let no_sp = parse_signature_cipher(
            "s=x&url=https%3A%2F%2Frr1---sn-test.googlevideo.com%2Fvideoplayback%3Fd%3D1",
        )
        .unwrap();
        assert_eq!(no_sp.sp, "sig");
        assert!(parse_signature_cipher("s=x").is_err());
    }

    #[test]
    fn extracts_sts_player_url_and_visitor() {
        assert_eq!(extract_sts(FIXTURE_JS), Some(20512));
        let html = r#"{"PLAYER_JS_URL":"\/s\/player\/abcd1234\/player_ias.vflset\/en_US\/base.js","VISITOR_DATA":"CgtTestVisitor12"}"#;
        assert_eq!(
            extract_player_url(html).as_deref(),
            Some("https://www.youtube.com/s/player/abcd1234/player_ias.vflset/en_US/base.js")
        );
        assert_eq!(extract_visitor_data(html).as_deref(), Some("CgtTestVisitor12"));
        let iframe = r"\/s\/player\/deadbeef\/www-widgetapi.vflset\/www-widgetapi.js";
        assert!(extract_player_url(iframe).unwrap().contains("deadbeef"));
    }

    #[test]
    fn solves_signature_and_n_with_bounded_js() {
        let sig = extract_sig_snippet(FIXTURE_JS).unwrap();
        assert_eq!(eval_snippet(&sig, "__sigfn", "abcdefghij").unwrap(), "hgfeacbd");
        let n = extract_n_snippet(FIXTURE_JS).unwrap();
        assert_eq!(eval_snippet(&n, "__nfn", "abc").unwrap(), "cbay");
    }

    /// Sanitized mirror of the modern layout: shared `var ...,y;` list, `y="..".split("{")`
    /// assigned later, an XOR-indexed opcode dispatcher and a helper object reached via the table.
    const STRING_TABLE_JS: &str = r#"
var q1,q2,y;y="path{wo{nf{splice{split{reverse{join".split("{");
Qd=function(a,b,c){var e=b^a,f;(a&107)==a&&(f=decodeURIComponent(c));return f};
Dp=function(a,b,c){var k=b^a,l;(a&78)==a&&(m=c[y[k^5967]](""),Hz[y[k^5962]](m,4),Hz[y[k^5961]](m),Hz[y[k^5962]](m,3),l=m[y[k^5965]](""));return l};
var Hz={wo:function(a,b){a[y[3]](0,b)},
nf:function(a){a[y[5]]()}};
var other=function(k){if(k.s){var l=Dp(4,5967,Qd(9,6879,k.s));k.u.set(k.sp,l)}};
"#;

    #[test]
    fn solves_signature_through_string_table_dispatcher() {
        let sig = extract_sig_snippet(STRING_TABLE_JS).unwrap();
        assert!(sig.contains("var y=\"path{wo{nf"));
        assert!(sig.contains("var Hz={"));
        // splice(0,4) -> reverse -> splice(0,3)
        assert_eq!(eval_snippet(&sig, "__sigfn", "abcdefghij").unwrap(), "gfe");
    }

    /// Live check: `YT_BASE_JS=<path to base.js> cargo test -p bitchord-core live_base_js -- --ignored`.
    #[test]
    #[ignore]
    fn live_base_js_extractors() {
        let Ok(path) = std::env::var("YT_BASE_JS") else {
            return;
        };
        let js = std::fs::read_to_string(path).unwrap();
        let sig = extract_sig_snippet(&js).expect("sig extract");
        let out = eval_snippet(&sig, "__sigfn", "AOq0QJ8wRQIhAL0abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJKLMNOP=").expect("sig eval");
        let input = "AOq0QJ8wRQIhAL0abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJKLMNOP=";
        assert!(!out.is_empty() && out != input, "sig output unchanged");
        println!("sig ok in_len={} out_len={}", input.len(), out.len());
        println!("n extract: {:?}", extract_n_snippet(&js).map(|s| s.len()));
    }
    #[test]
    fn js_loop_limit_bounds_runaway_code() {
        let r = eval_snippet("var __nfn=function(a){while(true){}};", "__nfn", "x");
        assert!(r.is_err());
    }

    #[tokio::test]
    async fn decipher_rewrites_sig_and_n_without_network() {
        let solver = CipherSolver::new(reqwest::Client::new());
        solver.install(PlayerScript::from_js(
            "https://x/base.js".into(),
            FIXTURE_JS,
            None,
        ));
        let raw = "s=abcdefghij&sp=sig&url=https%3A%2F%2Frr1.googlevideo.com%2Fvideoplayback%3Fitag%3D141%26n%3Dabc%26expire%3D1";
        let url = solver.decipher(raw).await.unwrap();
        assert!(url.contains("sig=hgfeacbd"));
        assert!(url.contains("n=cbay"));
        assert!(url.contains("expire=1"));
        assert_eq!(solver.signature_timestamp().await, Some(20512));
    }

    #[test]
    fn set_query_param_replaces_and_appends() {
        assert_eq!(set_query_param("https://a/b?n=1&x=2", "n", "z"), "https://a/b?n=z&x=2");
        assert_eq!(set_query_param("https://a/b?x=2", "sig", "a=b"), "https://a/b?x=2&sig=a%3Db");
    }

    #[test]
    fn cache_solved_n_rejects_empty_and_guard_values() {
        let solver = CipherSolver::new(reqwest::Client::new());
        solver.cache_solved_n("raw1".into(), "".into());
        assert_eq!(solver.get_cached_n("raw1"), None);
        solver.cache_solved_n("raw2".into(), "enhanced_except_xyz".into());
        assert_eq!(solver.get_cached_n("raw2"), None);
        solver.cache_solved_n("".into(), "solved".into());
        assert_eq!(solver.get_cached_n(""), None);
        solver.cache_solved_n("raw3".into(), "solved3".into());
        assert_eq!(solver.get_cached_n("raw3").as_deref(), Some("solved3"));
    }

    #[test]
    fn player_script_debug_redacts_body_and_visitor_data() {
        let script = PlayerScript::from_js(
            "https://www.youtube.com/s/player/deadbeef/base.js".into(),
            FIXTURE_JS,
            Some("CgtSECRET_VISITOR".into()),
        );
        let dbg = format!("{script:?}");
        assert!(!dbg.contains("CgtSECRET_VISITOR"));
        assert!(!dbg.contains("Xy.ef"));
        assert!(dbg.contains("has_visitor_data: true"));
        assert!(dbg.contains("js_len:"));
    }

    #[test]
    fn patch_player_js_exports_supports_variants_and_requires_iife_footer() {
        assert!(patch_player_js_exports(FIXTURE_JS).is_none());

        let classic = format!(
            "{FIXTURE_JS}\n}})(_yt_player);"
        );
        let patched_classic = patch_player_js_exports(&classic).unwrap();
        assert!(patched_classic.contains("window.__bc_n=function(v){return Nf(v);}"));
        assert!(patched_classic.contains("window.__bc_s=function(v){return Zq(v);}"));
        assert!(patched_classic.ends_with("})(_yt_player);"));

        let array_js = r#"
var arr=[Nf];
g.x=function(){c.get("n"))&&(b=arr[0](b),c.set("n",b))};
})(_yt_player);
"#;
        let patched_arr = patch_player_js_exports(array_js).unwrap();
        assert!(patched_arr.contains("window.__bc_n=function(v){return arr[0](v);}"));

        let disp_js = format!(
            "{STRING_TABLE_JS}\nvar nfn=function(){{c.get(\"n\"))&&(b=Dp(4,5967,b),c.set(\"n\",b))}};\n}})(_yt_player);"
        );
        let patched_disp = patch_player_js_exports(&disp_js).unwrap();
        assert!(patched_disp.contains("window.__bc_n=function(v){return Dp(4,5967,v);}"));
        assert!(patched_disp.contains("window.__bc_s=function(v){return Dp(4,5967,Qd(9,6879,v));}"));

        let table_n_js = r#"
var tbl="foo;n;bar".split(";");
var fn=function(){if(c.get(tbl[1]))&&(b=Dp(7,1234,b),c.set(tbl[1],b));};
})(_yt_player);
"#;
        let patched_table = patch_player_js_exports(table_n_js).unwrap();
        assert!(patched_table.contains("window.__bc_n=function(v){return Dp(7,1234,v);}"));

        let enhanced_js = r#"
var unrelated=function(x){return x;};
var myN=function(a){if(typeof a!=="string")return"enhanced_except_1";return a+"z";};
})(_yt_player);
"#;
        let patched_enh = patch_player_js_exports(enhanced_js).unwrap();
        assert!(patched_enh.contains("window.__bc_n=function(v){return myN(v);}"));
    }

    fn eval_patched_iife(patched: &str, call_expr: &str) -> String {
        let mut ctx = Context::default();
        ctx.runtime_limits_mut().set_loop_iteration_limit(JS_LOOP_LIMIT);
        ctx.runtime_limits_mut().set_recursion_limit(JS_RECURSION_LIMIT);
        let code = format!("var window={{}};var _yt_player={{}};\n{patched}\n{call_expr}");
        let val = ctx.eval(Source::from_bytes(&code)).unwrap();
        val.to_string(&mut ctx).unwrap().to_std_string_escaped()
    }

    #[test]
    fn patch_player_js_exports_handles_shared_var_dispatcher_and_single_char_ids() {
        let js = r#"(function(g){
var a,b,D,W,H,y;
y='a\'b{wo{nf{splice{split{reverse{join{n'.split('{');
W=function(a,b,c){var e=b^a,f;(a&107)==a&&(f=decodeURIComponent(c));return f};
D=function(a,b,c){var k=b^a,l,m;(a&78)==a&&(m=c[y[k^5967]](""),H[y[k^5962]](m,4),H[y[k^5961]](m),H[y[k^5962]](m,3),l=m[y[k^5965]](""));return l};
H={wo:function(a,b){a[y[3]](0,b)},nf:function(a){a[y[5]]()}};
var run=function(k,c){if(k.s){var l=D(4,5967,W(9,6879,k.s));k.u.set(k.sp,l)}var r;(b=c.get(y[7]))&&(r=D(1,2,b),c.set(y[7],r));};
})(_yt_player);"#;

        let sig_snippet = extract_sig_snippet(js).unwrap();
        assert_eq!(
            eval_snippet(&sig_snippet, "__sigfn", "abcdefghij").unwrap(),
            "gfe"
        );

        let patched = patch_player_js_exports(js).unwrap();
        assert!(patched.contains("window.__bc_s=function(v){return D(4,5967,W(9,6879,v));}"));
        assert!(patched.contains("window.__bc_n=function(v){return D(1,2,v);}"));
        assert_eq!(
            eval_patched_iife(&patched, "window.__bc_s('abcdefghij');"),
            "gfe"
        );
    }

    #[test]
    fn patch_player_js_exports_skips_unrelated_call_and_supports_direct_dispatcher_and_decode() {
        let js_decode = format!(
            "(function(g){{\n\
             var bogus=function(a){{a=a.split(\"\");return a.join(\"\");}};\n\
             var unused=function(z){{return xx(1,2,yy(3,4,z.s));}};\n\
             {STRING_TABLE_JS}\n\
             var realCall=function(k){{if(k.s){{var l=Dp(4,5967,decodeURIComponent(k.s));k.u.set(k.sp,l)}}}};\n\
             }})(_yt_player);"
        )
        .replace("Dp(4,5967,Qd(9,6879,k.s))", "noop(0)");
        let sig_decode = extract_sig_snippet(&js_decode).unwrap();
        assert_eq!(
            eval_snippet(&sig_decode, "__sigfn", "abcdefghij").unwrap(),
            "gfe"
        );
        let patched_decode = patch_player_js_exports(&js_decode).unwrap();
        assert!(patched_decode
            .contains("window.__bc_s=function(v){return Dp(4,5967,decodeURIComponent(v));}"));
        assert_eq!(
            eval_patched_iife(&patched_decode, "window.__bc_s('abcdefghij');"),
            "gfe"
        );

        let js_direct = format!(
            "(function(g){{\n\
             var unused=function(z){{return xx(1,2,z.s);}};\n\
             {STRING_TABLE_JS}\n\
             var realCall=function(k){{if(k.s){{var l=Dp(4,5967,k.s);k.u.set(k.sp,l)}}}};\n\
             }})(_yt_player);"
        )
        .replace("Dp(4,5967,Qd(9,6879,k.s))", "noop(0)");
        let sig_direct = extract_sig_snippet(&js_direct).unwrap();
        assert_eq!(
            eval_snippet(&sig_direct, "__sigfn", "abcdefghij").unwrap(),
            "gfe"
        );
        let patched_direct = patch_player_js_exports(&js_direct).unwrap();
        assert!(patched_direct.contains("window.__bc_s=function(v){return Dp(4,5967,v);}"));
        assert_eq!(
            eval_patched_iife(&patched_direct, "window.__bc_s('abcdefghij');"),
            "gfe"
        );
    }

    #[test]
    fn patch_player_js_exports_skips_enhanced_except_inside_string_table() {
        let js = r#"(function(g){
var beforeTable=function(x){return x;};
var y="foo;enhanced_except_guard;bar".split(";");
var myN=function(a){if(typeof a!=="string")return y[1];return a+"z";};
})(_yt_player);"#;

        let patched = patch_player_js_exports(js).unwrap();
        assert!(patched.contains("window.__bc_n=function(v){return myN(v);}"));
        assert!(!patched.contains("window.__bc_n=function(v){return beforeTable(v);}"));
        assert_eq!(
            eval_patched_iife(&patched, "window.__bc_n('abc');"),
            "abcz"
        );
        let n_snip = extract_n_snippet(js).unwrap();
        assert_eq!(eval_snippet(&n_snip, "__nfn", "abc").unwrap(), "abcz");
    }

    #[test]
    fn patch_player_js_exports_supports_variant_iife_footers_and_let_const_tables() {
        let body = r#"(function(g){
const y="foo;n;bar".split(";");
let Hz={wo:function(a,b){a.splice(0,b)},nf:function(a){a.reverse()}};
function myN(a){return a+"!";}
var run=function(c){var b;(b=c.get(y[1]))&&(b=myN(b),c.set(y[1],b));};
"#;
        assert!(patch_player_js_exports(body).is_none());

        let call_footer = format!("{body}}}).call(this, _yt_player);");
        let patched_call = patch_player_js_exports(&call_footer).unwrap();
        assert!(patched_call.contains("window.__bc_n=function(v){return myN(v);}"));
        assert_eq!(
            eval_patched_iife(&patched_call, "window.__bc_n('hi');"),
            "hi!"
        );

        let this_footer = format!("{body}}})(this._yt_player);");
        let patched_this = patch_player_js_exports(&this_footer).unwrap();
        assert!(patched_this.contains("window.__bc_n=function(v){return myN(v);}"));
        assert_eq!(
            eval_patched_iife(&patched_this, "window.__bc_n('yo');"),
            "yo!"
        );
    }

    #[test]
    fn patch_player_js_exports_supports_xor_indexed_string_table_n_dispatcher() {
        let js = r#"(function(g){
var tbl="a;set;b;n;c".split(";");
var fnN=function(a,b,c){if(a!==17||b!==42)throw new Error("bad args");return "ok:"+c.split("").reverse().join("");};
var run=function(d,f,c){var h;(h=fnN(f^117,f^78,c),d[tbl[f^101]](tbl[f^103],h));};
})(_yt_player);"#;

        let patched = patch_player_js_exports_detailed(js).unwrap();
        assert!(patched.has_n);
        assert!(!patched.has_s);
        assert!(patched
            .code
            .contains("window.__bc_n=function(v){return fnN(17,42,v);}"));
        assert_eq!(
            patch_player_js_exports(js).as_deref(),
            Some(patched.code.as_str())
        );
        assert_eq!(
            eval_patched_iife(&patched.code, "window.__bc_n('abc');"),
            "ok:cba"
        );

        let spaced = r#"(function(g){
var $tbl="a;set;b;n;c".split(";");
var $fn=function(a,b,c){if(a!==17||b!==42)throw new Error("bad args");return c+"_ok";};
var run=function(obj,$key,arg){var _res;(_res = $fn( $key ^ 117 , $key ^ 78 , arg ) , obj[ $tbl[ $key ^ 101 ] ]( $tbl[ $key ^ 103 ] , _res ));};
})(_yt_player);"#;
        let patched_spaced = patch_player_js_exports_detailed(spaced).unwrap();
        assert!(patched_spaced.has_n);
        assert!(patched_spaced
            .code
            .contains("window.__bc_n=function(v){return $fn(17,42,v);}"));
        assert_eq!(
            eval_patched_iife(&patched_spaced.code, "window.__bc_n('xyz');"),
            "xyz_ok"
        );

        let bad_xor = js.replace("f^103", "f^102");
        assert!(patch_player_js_exports_detailed(&bad_xor).is_none());

        let bad_key = js.replace("tbl[f^103]", "tbl[g^103]");
        assert!(patch_player_js_exports_detailed(&bad_key).is_none());
    }

    #[test]
    fn validates_player_js_url_strictly() {
        assert!(is_allowed_player_js_url(
            "https://www.youtube.com/s/player/abcd1234/player_ias.vflset/en_US/base.js"
        ));
        assert!(is_allowed_player_js_url(
            "https://music.youtube.com/s/player/abcd1234/base.js"
        ));
        assert!(is_allowed_player_js_url(
            "https://www.gstatic.com/s/player/abcd1234/player-plasma-ias-tablet-en_US.vflset/base.js"
        ));

        for bad in [
            "http://www.youtube.com/s/player/abcd1234/base.js",
            "https://evil.example.com/s/player/abcd1234/base.js",
            "https://www.youtube.com.evil.com/s/player/abcd1234/base.js",
            "https://sub.www.youtube.com/s/player/abcd1234/base.js",
            "https://www.youtube.com./s/player/abcd1234/base.js",
            "https://www.google.com/s/player/abcd1234/base.js",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com/s/player/abcd1234/other.js",
            "https://www.youtube.com/s/player/base.js",
            "https://www.youtube.com/s/player/abcd1234/../evil/base.js",
            "https://www.youtube.com/s/player/abcd1234/%2e%2e/evil/base.js",
            "https://www.youtube.com/s/player/abcd1234\\base.js",
            "https://www.youtube.com/s/player/abcd1234%5cbase.js",
            "https://www.youtube.com/s/player/abcd1234/base.js?foo=1",
            "https://www.youtube.com/s/player/abcd1234/base.js#frag",
            "https://www.youtube.com:8443/s/player/abcd1234/base.js",
            "https://user@www.youtube.com/s/player/abcd1234/base.js",
            concat!("https://", "user", ":", "pass", "@www.youtube.com/s/player/abcd1234/base.js"),
        ] {
            assert!(!is_allowed_player_js_url(bad), "expected rejection for {bad}");
        }
    }

    #[test]
    fn validates_cipher_redirect_and_chunk_size_cap() {
        assert!(is_allowed_cipher_redirect_target(
            &url::Url::parse("https://www.gstatic.com/s/player/1234/base.js").unwrap()
        ));
        assert!(!is_allowed_cipher_redirect_target(
            &url::Url::parse("http://www.youtube.com/s/player/1234/base.js").unwrap()
        ));
        assert!(!is_allowed_cipher_redirect_target(
            &url::Url::parse("https://evil.example.com/base.js").unwrap()
        ));
        assert!(!is_allowed_cipher_redirect_target(
            &url::Url::parse("https://www.youtube.com:8443/s/player/1234/base.js").unwrap()
        ));
        assert!(!is_allowed_cipher_redirect_target(
            &url::Url::parse("https://user@www.youtube.com/s/player/1234/base.js").unwrap()
        ));

        let mut buf = Vec::new();
        assert!(append_chunk_bounded(&mut buf, b"hello", MAX_PLAYER_SCRIPT_BYTES).is_ok());
        let big = vec![0u8; MAX_PLAYER_SCRIPT_BYTES];
        let err = append_chunk_bounded(&mut buf, &big, MAX_PLAYER_SCRIPT_BYTES).unwrap_err();
        assert!(err.to_string().contains("15 MiB"));
    }

    #[test]
    fn validates_media_url_and_rejects_untrusted_ciphers() {
        assert!(is_allowed_media_url(
            "https://rr1---sn-test.googlevideo.com/videoplayback?itag=141"
        ));
        assert!(is_allowed_media_url("https://googlevideo.com/videoplayback"));

        for bad in [
            "http://rr1.googlevideo.com/videoplayback",
            "https://googlevideo.com.evil.com/videoplayback",
            "https://evilgooglevideo.com/videoplayback",
            "https://rr1.googlevideo.com./videoplayback",
            concat!("https://", "user", ":", "pass", "@rr1.googlevideo.com/videoplayback"),
            "https://example.com/audio.webm",
        ] {
            assert!(!is_allowed_media_url(bad), "expected rejection for {bad}");
            let enc: String = url::form_urlencoded::byte_serialize(bad.as_bytes()).collect();
            assert!(
                parse_signature_cipher(&format!("s=abc&url={enc}")).is_err(),
                "expected parse_signature_cipher rejection for {bad}"
            );
        }
    }

    #[test]
    fn redacts_debug_and_sensitive_error_strings() {
        let parsed = parse_signature_cipher(
            "s=SECRET_SIG&sp=sig&url=https%3A%2F%2Frr1.googlevideo.com%2Fvideoplayback%3Fsig%3DSECRET_Q%26n%3DSECRET_N",
        )
        .unwrap();
        let p_dbg = format!("{parsed:?}");
        assert!(!p_dbg.contains("SECRET_SIG"));
        assert!(!p_dbg.contains("SECRET_Q"));
        assert!(!p_dbg.contains("SECRET_N"));
        assert!(!p_dbg.contains("videoplayback"));
        assert!(p_dbg.contains("rr1.googlevideo.com"));

        let report = DecipherReport {
            url: Some("https://rr1.googlevideo.com/videoplayback?sig=TOPSECRET&n=NSECRET&pot=POTSECRET".to_string()),
            sig_status: "ok".to_string(),
            n_status: "ok".to_string(),
            sig_error: None,
        };
        let r_dbg = format!("{report:?}");
        assert!(!r_dbg.contains("TOPSECRET"));
        assert!(!r_dbg.contains("NSECRET"));
        assert!(!r_dbg.contains("POTSECRET"));
        assert!(!r_dbg.contains("https://"));
        assert!(r_dbg.contains("has_url: true"));

        let raw = concat!(
            "Failed https://rr1.googlevideo.com/videoplayback?sig=A&pot=B ",
            "with n: N_VAL, s = S_VAL, \"visitorData\": \"CgtSecret\", ",
            "Cookie: SAPISID=cook123; SID=sid123, and SAPISIDHASH 123_abc"
        );
        let redacted = redact_sensitive_log_str(raw, 200);
        assert!(!redacted.contains("https://"));
        assert!(!redacted.contains("N_VAL"));
        assert!(!redacted.contains("S_VAL"));
        assert!(!redacted.contains("CgtSecret"));
        assert!(!redacted.contains("cook123"));
        assert!(!redacted.contains("123_abc"));
        assert!(redacted.contains("[redacted]"));

        assert_eq!(
            redact_sensitive_log_str("timeout evaluating function", 120),
            "timeout evaluating function"
        );
    }
}
