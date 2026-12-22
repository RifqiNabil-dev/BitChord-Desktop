use std::time::Duration;

use serde_json::Value;
use tokio::task::JoinSet;
use tokio::time::timeout;

use crate::innertube::InnerTubeClient;
use crate::lyrics::parsers::{
    base64_decode, is_valid_isrc, parse_lrc, parse_plain_lyrics, parse_timestamp_ms, parse_ttml,
    strip_genius_header, unescape_xml,
};
use crate::lyrics::{
    select_winning_lyrics_with_priority, timeline_fits_duration, LyricsProviderKind,
};
use crate::models::{LyricDocument, LyricLine, LyricSyllable, LyricSyncType, LyricsSourcesConfig};

/// Strict duration tolerance (3000 ms) enforced across all synced lyrics providers
/// so long-intro Music Video lyrics are never matched to Official Audio tracks (or vice versa).
pub const STRICT_LYRICS_DURATION_TOLERANCE_MS: u64 = 3_000;

/// Normalized query passed to each lyrics provider.
#[derive(Debug, Clone)]
pub struct NormalizedLyricsQuery {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
    pub duration_secs: Option<u64>,
    pub video_id: Option<String>,
    pub isrc: Option<String>,
}

impl NormalizedLyricsQuery {
    /// Returns the track's known duration in milliseconds, falling back to `duration_secs * 1000`.
    pub fn effective_duration_ms(&self) -> Option<u64> {
        self.duration_ms
            .filter(|&ms| ms > 0)
            .or_else(|| self.duration_secs.filter(|&s| s > 0).map(|s| s * 1000))
    }
}

/// Returns `true` iff `|target_ms - candidate_ms| <= STRICT_LYRICS_DURATION_TOLERANCE_MS` (3000 ms).
#[inline]
pub(crate) fn duration_within_tolerance_ms(target_ms: u64, candidate_ms: u64) -> bool {
    target_ms.abs_diff(candidate_ms) <= STRICT_LYRICS_DURATION_TOLERANCE_MS
}

/// Extracts a candidate track duration in milliseconds from common provider JSON fields.
pub(crate) fn extract_duration_ms(val: &Value) -> Option<u64> {
    for key in ["durationMs", "duration_ms", "timelength"] {
        if let Some(v) = val.get(key) {
            if let Some(ms) = v
                .as_f64()
                .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
            {
                if ms > 0.0 {
                    return Some(ms.round() as u64);
                }
            }
        }
    }
    for key in ["duration", "totalDuration", "length"] {
        if let Some(v) = val.get(key) {
            if let Some(raw) = v
                .as_f64()
                .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
            {
                if raw > 0.0 {
                    let ms = if raw > 10_000.0 { raw } else { raw * 1000.0 };
                    return Some(ms.round() as u64);
                }
            }
        }
    }
    None
}

/// If a TTML document declares `<body ... dur="...">`, validates it is within 3000 ms of `target_ms`.
pub(crate) fn ttml_body_duration_matches(xml: &str, target_ms: Option<u64>) -> bool {
    let Some(target_ms) = target_ms.filter(|&d| d > 0) else {
        return true;
    };
    let Some(body_start) = xml.find("<body") else {
        return true;
    };
    let Some(rel_end) = xml[body_start..].find('>') else {
        return true;
    };
    let body_tag = &xml[body_start..=body_start + rel_end];
    let Some(dur_idx) = body_tag.find("dur=") else {
        return true;
    };
    let after_eq = body_tag[dur_idx + 4..].trim_start();
    let quote = after_eq.as_bytes().first().copied();
    if quote != Some(b'"') && quote != Some(b'\'') {
        return true;
    }
    let qchar = quote.unwrap() as char;
    let rest = &after_eq[1..];
    let Some(end_q) = rest.find(qchar) else {
        return true;
    };
    let Some(body_dur_ms) = parse_timestamp_ms(&rest[..end_q]) else {
        return true;
    };
    if body_dur_ms == 0 {
        return true;
    }
    duration_within_tolerance_ms(target_ms, body_dur_ms)
}

/// Result of `BiniLyrics` pre-race identification (`IDENTIFY_TIMEOUT_MS = 2500ms`).
#[derive(Debug, Clone, Default)]
pub struct BiniIdentifyResult {
    pub isrc: Option<String>,
    pub doc: Option<LyricDocument>,
}

/// Non-identifying filler words ignored when checking artist token overlap so
/// unrelated cover artists (e.g. "The Covers" vs "The Weeknd") do not false-match.
const ARTIST_FILLER_TOKENS: &[&str] = &[
    "the",
    "feat",
    "ft",
    "featuring",
    "official",
    "topic",
    "and",
    "vevo",
    "music",
];

/// Normalizes a title or artist string to lowercase ASCII/Unicode alphanumeric tokens for matching.
fn norm_tokens(raw: &str) -> Vec<String> {
    raw.to_lowercase()
        .replace(['\'', '’', '`'], "")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .collect()
}

/// Returns `true` if `rest` begins (after optional whitespace/punctuation) with the word `"the"`.
fn starts_with_word_the(rest: &str) -> bool {
    let trimmed = rest.trim_start();
    let lower = trimmed.to_lowercase();
    if let Some(after) = lower.strip_prefix("the") {
        after.is_empty() || !after.chars().next().is_some_and(char::is_alphanumeric)
    } else {
        false
    }
}

/// Splits a multi-artist credit string (e.g. `"The Weeknd feat. Ariana Grande"`,
/// `"Denny Caknan & Wawes"`, `"ArtistA、ArtistB"`) into individual credited artist names
/// while keeping band/duo names like `"Jane & The Boy"` or `"Tyler, The Creator"` intact.
pub(crate) fn split_credited_artists(raw: &str) -> Vec<String> {
    let normalized = raw
        .replace(['＆'], "&")
        .replace(['、', '•', '·', '|', ';'], ",")
        .replace(['／'], "/")
        .replace('×', " x ");

    // Pass 1: Split on punctuation delimiters (`,`, `/`, `&`, `+`), protecting `", the "` and
    // `"& the "` / `"+ the "` band names.
    let mut chunks: Vec<String> = Vec::new();
    let mut cur = String::new();
    let chars: Vec<(usize, char)> = normalized.char_indices().collect();
    for (idx, (byte_pos, ch)) in chars.iter().enumerate() {
        let rest = if idx + 1 < chars.len() {
            &normalized[chars[idx + 1].0..]
        } else {
            ""
        };
        let is_sep = match ch {
            '/' => true,
            ',' | '&' | '+' => !starts_with_word_the(rest),
            _ => false,
        };
        if is_sep {
            let trimmed = cur.trim();
            if !trimmed.is_empty() {
                chunks.push(trimmed.to_string());
            }
            cur.clear();
            let _ = byte_pos;
        } else {
            cur.push(*ch);
        }
    }
    let tail = cur.trim();
    if !tail.is_empty() {
        chunks.push(tail.to_string());
    }

    // Pass 2: Split each chunk on word-bounded collaboration keywords (`feat.`, `ft.`,
    // `featuring`, `with`, `x`, and `and` when not followed by `the`).
    let mut out: Vec<String> = Vec::new();
    for chunk in chunks {
        let words: Vec<&str> = chunk.split_whitespace().collect();
        let mut seg_words: Vec<&str> = Vec::new();
        for (i, &w) in words.iter().enumerate() {
            let clean = w
                .trim_matches(|c: char| !c.is_alphanumeric())
                .to_ascii_lowercase();
            let next_is_the = words
                .get(i + 1)
                .map(|nw| {
                    nw.trim_matches(|c: char| !c.is_alphanumeric())
                        .eq_ignore_ascii_case("the")
                })
                .unwrap_or(false);
            let is_collab_word = matches!(clean.as_str(), "feat" | "ft" | "featuring" | "with" | "x")
                || (clean == "and" && !next_is_the);
            if is_collab_word {
                if !seg_words.is_empty() {
                    out.push(seg_words.join(" "));
                    seg_words.clear();
                }
            } else {
                seg_words.push(w);
            }
        }
        if !seg_words.is_empty() {
            out.push(seg_words.join(" "));
        }
    }
    out
}

fn significant_artist_tokens(seg: &str) -> Vec<String> {
    norm_tokens(seg)
        .into_iter()
        .filter(|t| !ARTIST_FILLER_TOKENS.contains(&t.as_str()))
        .collect()
}

/// Compares two single credited artist names strictly after case/punctuation/filler normalization.
fn artist_segment_matches(a: &str, b: &str) -> bool {
    let ta = significant_artist_tokens(a);
    let tb = significant_artist_tokens(b);
    if ta.is_empty() || tb.is_empty() {
        return false;
    }

    // Exact token-set match (order-independent, handles minor punctuation/case/"&" vs "and").
    if ta.len() == tb.len() && ta.iter().all(|t| tb.contains(t)) {
        return true;
    }

    // Compact alphanumeric match (handles "Ne-Yo" vs "NeYo", "G-Eazy" vs "GEazy").
    let ca = ta.concat();
    let cb = tb.concat();
    if ca.len() >= 2 && ca == cb {
        return true;
    }

    // Multi-word subset match (e.g. "Denny Caknan" inside unseparated "Denny Caknan Wawes"):
    // requires at least 2 significant tokens in the shorter name so generic single tokens like
    // "boy", "jane", or "lil" can never match unrelated artists ("Boy Pablo", "Lil Nas X").
    let (shorter, longer) = if ta.len() <= tb.len() {
        (&ta, &tb)
    } else {
        (&tb, &ta)
    };
    shorter.len() >= 2 && shorter.iter().all(|t| longer.contains(t))
}

/// Returns `true` iff `candidate_artist` matches at least one credited artist in `query_artist`.
/// Rejects missing/empty candidate artists whenever `query_artist` is non-empty.
pub(crate) fn artists_match(query_artist: &str, candidate_artist: &str) -> bool {
    if query_artist.trim().is_empty() {
        return true;
    }
    if candidate_artist.trim().is_empty() {
        return false;
    }

    if artist_segment_matches(query_artist, candidate_artist) {
        return true;
    }

    let q_segs = split_credited_artists(query_artist);
    let c_segs = split_credited_artists(candidate_artist);
    if q_segs.is_empty() || c_segs.is_empty() {
        return false;
    }

    for qs in &q_segs {
        for cs in &c_segs {
            if artist_segment_matches(qs, cs) {
                return true;
            }
        }
    }
    false
}

fn is_instrumental_marker(raw: &str) -> bool {
    let lower = raw.to_lowercase();
    lower.contains("instrumental")
        || lower.contains("karaoke")
        || lower.contains("off vocal")
        || raw.contains("伴奏")
}

/// Validates that a candidate song title matches `query_title` (ignoring parenthetical tags
/// like `(feat. ...)` while rejecting instrumental mismatches and short-title false matches
/// such as `"Slow"` vs `"Slow Down"`).
pub(crate) fn titles_match(query_title: &str, candidate_title: &str) -> bool {
    if is_instrumental_marker(candidate_title) && !is_instrumental_marker(query_title) {
        return false;
    }
    let q_toks = core_title_tokens(query_title);
    let r_toks = core_title_tokens(candidate_title);
    if q_toks.is_empty() || r_toks.is_empty() {
        return false;
    }
    let q_compact = q_toks.concat();
    let r_compact = r_toks.concat();
    if !q_compact.is_empty() && q_compact == r_compact {
        return true;
    }
    let overlap = q_toks.iter().filter(|t| r_toks.contains(t)).count();
    let max_len = q_toks.len().max(r_toks.len());
    overlap > 0 && overlap * 3 >= max_len * 2
}

/// Validates optional provider-returned metadata (`title`, `artist`, `duration`) against the
/// requested track so wrong-song or wrong-artist covers (e.g. original vs cover) are rejected.
pub(crate) fn metadata_matches_query(val: &Value, q: &NormalizedLyricsQuery) -> bool {
    let meta = val
        .get("metadata")
        .or_else(|| val.get("track"))
        .or_else(|| val.pointer("/data/metadata"))
        .unwrap_or(val);

    let ret_title = meta
        .get("title")
        .or_else(|| meta.get("trackName"))
        .or_else(|| meta.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let ret_artist = meta
        .get("artist")
        .or_else(|| meta.get("artistName"))
        .or_else(|| meta.get("artists"))
        .or_else(|| meta.pointer("/agents/v1/name"))
        .and_then(|v| {
            v.as_str().map(ToString::to_string).or_else(|| {
                v.as_array().map(|arr| {
                    arr.iter()
                        .filter_map(|x| {
                            x.as_str()
                                .or_else(|| x.get("name").and_then(Value::as_str))
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                })
            })
        })
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let ret_dur_ms = extract_duration_ms(meta).or_else(|| extract_duration_ms(val));

    if let Some(rt) = ret_title {
        if !titles_match(&q.title, rt) {
            return false;
        }
    }

    if let Some(ra) = ret_artist.as_deref() {
        if !artists_match(&q.artist, ra) {
            return false;
        }
    }

    if let (Some(target_ms), Some(hit_ms)) = (q.effective_duration_ms(), ret_dur_ms) {
        if !duration_within_tolerance_ms(target_ms, hit_ms) {
            return false;
        }
    }

    true
}

/// Safety-net space reconciliation for structured JSON lyrics whose `syllabus` tokens omit
/// inter-word spaces while `line_text` preserves them. Walks `line_text` sequentially and appends
/// a single `' '` to `syllables[i].text` whenever whitespace separates token `i` and `i + 1`.
/// Leaves `syllables` completely unchanged if matching fails at any point.
fn reconcile_syllable_spaces(syllables: &mut [LyricSyllable], line_text: &str) {
    if syllables.len() <= 1
        || !line_text.chars().any(char::is_whitespace)
        || syllables
            .iter()
            .any(|s| s.text.chars().any(char::is_whitespace))
    {
        return;
    }

    let mut rest = line_text.trim_start();
    let mut needs_space = vec![false; syllables.len()];

    for (i, syl) in syllables.iter().enumerate() {
        let Some(after) = rest.strip_prefix(syl.text.as_str()) else {
            return;
        };
        let trimmed = after.trim_start();
        if i + 1 < syllables.len() && trimmed.len() < after.len() {
            needs_space[i] = true;
        }
        rest = trimmed;
    }

    for (syl, add_space) in syllables.iter_mut().zip(needs_space) {
        if add_space {
            syl.text.push(' ');
        }
    }
}

/// Parses a JSON response that may carry Apple TTML, Enhanced LRC, LyricsPlus JSON, or plain text.
fn parse_generic_lyrics_payload(val: &Value, provider: &str) -> Option<LyricDocument> {
    // Direct TTML field (`ttml`, `lyrics` containing `<tt` / `<p`)
    for key in ["ttml", "syncedLyrics", "lyrics", "lrc"] {
        if let Some(s) = val.get(key).and_then(Value::as_str) {
            if let Some(doc) = parse_text_auto(s, provider) {
                return Some(doc);
            }
        }
    }

    // Nested `data` object (e.g. BetterLyrics / LyricsPlus)
    if let Some(data) = val.get("data") {
        if let Some(doc) = parse_generic_lyrics_payload(data, provider) {
            return Some(doc);
        }
    }

    // LyricsPlus structured JSON `{ lyrics: [{ time, duration, text, syllabus: [{ time, duration, text }] }] }`
    if let Some(arr) = val.get("lyrics").and_then(Value::as_array) {
        let mut lines = Vec::new();
        let mut any_word = false;
        for item in arr {
            let text = item
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string();
            let start_ms = item.get("time").and_then(Value::as_u64);
            let dur_ms = item.get("duration").and_then(Value::as_u64);
            let end_ms = match (start_ms, dur_ms) {
                (Some(s), Some(d)) => Some(s + d),
                _ => item.get("endTime").and_then(Value::as_u64),
            };
            let is_backing = item
                .get("element")
                .and_then(|e| e.get("isBackground"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let agent = item
                .get("element")
                .and_then(|e| e.get("singer"))
                .and_then(Value::as_str)
                .map(ToString::to_string);

            let mut syllables = Vec::new();
            if let Some(syls) = item.get("syllabus").and_then(Value::as_array) {
                for syl in syls {
                    let stext = syl
                        .get("text")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    if let Some(s_ms) = syl.get("time").and_then(Value::as_u64) {
                        let e_ms = syl
                            .get("duration")
                            .and_then(Value::as_u64)
                            .map(|d| s_ms + d)
                            .unwrap_or(s_ms + 250);
                        if !stext.is_empty() {
                            syllables.push(LyricSyllable {
                                text: stext,
                                start_ms: s_ms,
                                end_ms: e_ms,
                            });
                        }
                    }
                }
            }
            reconcile_syllable_spaces(&mut syllables, &text);
            if !syllables.is_empty() {
                any_word = true;
            }
            if !text.is_empty() || !syllables.is_empty() {
                let final_text = if text.is_empty() {
                    syllables.iter().map(|s| s.text.as_str()).collect::<String>()
                } else {
                    text
                };
                lines.push(LyricLine {
                    text: final_text,
                    start_ms,
                    end_ms,
                    syllables,
                    is_backing,
                    agent,
                });
            }
        }
        if !lines.is_empty() {
            let sync_type = if any_word {
                LyricSyncType::WordSynced
            } else if has_valid_monotonic_line_sync(&lines) {
                LyricSyncType::LineSynced
            } else {
                for line in &mut lines {
                    line.start_ms = None;
                    line.end_ms = None;
                }
                LyricSyncType::Plain
            };
            return Some(LyricDocument {
                provider: provider.to_string(),
                sync_type,
                lines,
                raw_ttml: None,
            });
        }
    }

    None
}

fn parse_text_auto(raw: &str, provider: &str) -> Option<LyricDocument> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.contains("<tt") || trimmed.contains("<p ") || trimmed.contains("<p>") {
        if let Some(doc) = parse_ttml(trimmed, provider) {
            return Some(doc);
        }
    }
    if let Some(doc) = parse_lrc(trimmed, provider) {
        return Some(doc);
    }
    None
}

/// 1. `LRC_RED` — Direct ISRC TTML (`https://lrc.red/s/{ISRC}.ttml`) with `/search.json` fallback.
pub async fn fetch_lrc_red(
    http: &reqwest::Client,
    q: &NormalizedLyricsQuery,
) -> Option<LyricDocument> {
    let target_ms = q.effective_duration_ms();
    if let Some(isrc) = q.isrc.as_deref().filter(|s| is_valid_isrc(s)) {
        let url = format!("https://lrc.red/s/{isrc}.ttml");
        if let Ok(resp) = http.get(&url).send().await {
            if resp.status().is_success() {
                if let Ok(xml) = resp.text().await {
                    if ttml_body_duration_matches(&xml, target_ms) {
                        if let Some(doc) = parse_ttml(&xml, "lrc_red") {
                            return Some(doc);
                        }
                    }
                }
            }
        }
    }

    let search_q = format!("{} {}", q.title, q.artist);
    let resp = http
        .get("https://lrc.red/search.json")
        .query(&[("q", search_q.as_str())])
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    let hits = val
        .as_array()
        .or_else(|| val.get("results").and_then(Value::as_array))?;

    for hit in hits {
        if !lrc_red_hit_matches_query(hit, q) {
            continue;
        }
        let h_isrc = hit.get("isrc").and_then(Value::as_str).unwrap_or_default();

        let ttml_url = format!("https://lrc.red/s/{h_isrc}.ttml");
        if let Ok(ttml_resp) = http.get(&ttml_url).send().await {
            if ttml_resp.status().is_success() {
                if let Ok(xml) = ttml_resp.text().await {
                    if ttml_body_duration_matches(&xml, target_ms) {
                        if let Some(doc) = parse_ttml(&xml, "lrc_red") {
                            return Some(doc);
                        }
                    }
                }
            }
        }
    }
    None
}

/// Strictly validates a `lrc.red/search.json` hit for valid ISRC, title, artist, and duration.
pub(crate) fn lrc_red_hit_matches_query(hit: &Value, q: &NormalizedLyricsQuery) -> bool {
    let h_isrc = hit.get("isrc").and_then(Value::as_str).unwrap_or_default();
    if !is_valid_isrc(h_isrc) {
        return false;
    }
    let h_title = hit
        .get("title")
        .or_else(|| hit.get("name"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim();
    if !titles_match(&q.title, h_title) {
        return false;
    }
    let h_artist = hit
        .get("artist")
        .or_else(|| hit.get("artistName"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim();
    if !artists_match(&q.artist, h_artist) {
        return false;
    }
    if let (Some(target_ms), Some(hit_ms)) = (q.effective_duration_ms(), extract_duration_ms(hit)) {
        if !duration_within_tolerance_ms(target_ms, hit_ms) {
            return false;
        }
    }
    true
}

/// 2. `BINI_LYRICS` — Also used for 2.5s pre-race ISRC identification.
pub async fn fetch_bini_lyrics(
    http: &reqwest::Client,
    q: &NormalizedLyricsQuery,
) -> BiniIdentifyResult {
    let mut params: Vec<(&str, String)> = Vec::new();
    if let Some(isrc) = q.isrc.as_deref().filter(|s| is_valid_isrc(s)) {
        params.push(("isrc", isrc.to_string()));
    } else {
        params.push(("track", q.title.clone()));
        params.push(("artist", q.artist.clone()));
        if let Some(album) = q.album.as_deref().filter(|s| !s.is_empty()) {
            params.push(("album", album.to_string()));
        }
        if let Some(dur) = q.duration_secs.filter(|&d| d > 0) {
            params.push(("duration", dur.to_string()));
        }
    }

    let Ok(resp) = http
        .get("https://lyrics-api.binimum.org/")
        .query(&params)
        .send()
        .await
    else {
        return BiniIdentifyResult::default();
    };
    if !resp.status().is_success() {
        return BiniIdentifyResult::default();
    }

    let Ok(text) = resp.text().await else {
        return BiniIdentifyResult::default();
    };

    if let Ok(val) = serde_json::from_str::<Value>(&text) {
        if !metadata_matches_query(&val, q) {
            return BiniIdentifyResult::default();
        }
        let isrc = val
            .get("isrc")
            .or_else(|| val.pointer("/metadata/isrc"))
            .or_else(|| val.pointer("/track/isrc"))
            .and_then(Value::as_str)
            .filter(|s| is_valid_isrc(s))
            .map(ToString::to_string);
        let doc = parse_generic_lyrics_payload(&val, "bini_lyrics");
        return BiniIdentifyResult { isrc, doc };
    }

    if !ttml_body_duration_matches(&text, q.effective_duration_ms()) {
        return BiniIdentifyResult::default();
    }
    BiniIdentifyResult {
        isrc: None,
        doc: parse_text_auto(&text, "bini_lyrics"),
    }
}

/// 3. `BETTER_LYRICS` (`https://lyrics-api.boidu.dev/getLyrics`)
pub async fn fetch_better_lyrics(
    http: &reqwest::Client,
    q: &NormalizedLyricsQuery,
) -> Option<LyricDocument> {
    fetch_boidu_endpoint(
        http,
        "https://lyrics-api.boidu.dev/getLyrics",
        q,
        "better_lyrics",
    )
    .await
}

/// 4. `BETTER_LYRICS_PORTATO` (`https://lyrics-api.boidu.dev/qq/getLyrics`)
pub async fn fetch_better_lyrics_portato(
    http: &reqwest::Client,
    q: &NormalizedLyricsQuery,
) -> Option<LyricDocument> {
    fetch_boidu_endpoint(
        http,
        "https://lyrics-api.boidu.dev/qq/getLyrics",
        q,
        "better_lyrics_portato",
    )
    .await
}

async fn fetch_boidu_endpoint(
    http: &reqwest::Client,
    endpoint: &str,
    q: &NormalizedLyricsQuery,
    provider: &str,
) -> Option<LyricDocument> {
    let mut params: Vec<(&str, String)> = vec![
        ("s", q.title.clone()),
        ("a", q.artist.clone()),
    ];
    if let Some(dur) = q.duration_secs.filter(|&d| d > 0) {
        params.push(("d", dur.to_string()));
    }
    if let Some(album) = q.album.as_deref().filter(|s| !s.is_empty()) {
        params.push(("al", album.to_string()));
    }

    let resp = http.get(endpoint).query(&params).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body = resp.text().await.ok()?;
    if let Ok(val) = serde_json::from_str::<Value>(&body) {
        if !metadata_matches_query(&val, q) {
            return None;
        }
        return parse_generic_lyrics_payload(&val, provider);
    }
    if !ttml_body_duration_matches(&body, q.effective_duration_ms()) {
        return None;
    }
    parse_text_auto(&body, provider)
}

/// 5. `LYRICS_PLUS` — Races both active mirrors concurrently.
pub async fn fetch_lyrics_plus(
    http: &reqwest::Client,
    q: &NormalizedLyricsQuery,
) -> Option<LyricDocument> {
    const MIRRORS: [&str; 2] = [
        "https://lyricsplus.prjktla.my.id/v2/lyrics/get",
        "https://lyricsplus.binimum.org/v2/lyrics/get",
    ];

    let mut params: Vec<(&str, String)> = vec![
        ("title", q.title.clone()),
        ("artist", q.artist.clone()),
    ];
    if let Some(dur) = q.duration_secs.filter(|&d| d > 0) {
        params.push(("duration", dur.to_string()));
    }
    if let Some(album) = q.album.as_deref().filter(|s| !s.is_empty()) {
        params.push(("album", album.to_string()));
    }
    if let Some(isrc) = q.isrc.as_deref().filter(|s| is_valid_isrc(s)) {
        params.push(("isrc", isrc.to_string()));
    }

    let f0 = fetch_single_lyrics_plus(http, MIRRORS[0], &params, q);
    let f1 = fetch_single_lyrics_plus(http, MIRRORS[1], &params, q);
    let (r0, r1) = tokio::join!(f0, f1);
    r0.or(r1)
}

async fn fetch_single_lyrics_plus(
    http: &reqwest::Client,
    url: &str,
    params: &[(&str, String)],
    q: &NormalizedLyricsQuery,
) -> Option<LyricDocument> {
    let resp = http.get(url).query(params).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    if !metadata_matches_query(&val, q) {
        return None;
    }
    parse_generic_lyrics_payload(&val, "lyrics_plus")
}

/// 6. `UNISON` (`https://unison.boidu.dev/lyrics`)
pub async fn fetch_unison(
    http: &reqwest::Client,
    q: &NormalizedLyricsQuery,
) -> Option<LyricDocument> {
    let mut params: Vec<(&str, String)> = vec![
        ("song", q.title.clone()),
        ("artist", q.artist.clone()),
    ];
    if let Some(album) = q.album.as_deref().filter(|s| !s.is_empty()) {
        params.push(("album", album.to_string()));
    }
    if let Some(dur) = q.duration_secs.filter(|&d| d > 0) {
        params.push(("duration", dur.to_string()));
    }

    let resp = http
        .get("https://unison.boidu.dev/lyrics")
        .query(&params)
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body = resp.text().await.ok()?;
    if let Ok(val) = serde_json::from_str::<Value>(&body) {
        if !metadata_matches_query(&val, q) {
            return None;
        }
        if let Some(doc) = parse_generic_lyrics_payload(&val, "unison") {
            return Some(doc);
        }
        if let Some(plain) = val.get("plainLyrics").and_then(Value::as_str) {
            return parse_plain_lyrics(plain, "unison");
        }
        return None;
    }
    parse_text_auto(&body, "unison").or_else(|| parse_plain_lyrics(&body, "unison"))
}

/// 7. `YOUTUBE_TRANSCRIPT` (`POST /youtubei/v1/get_transcript`)
pub async fn fetch_youtube_transcript(
    innertube: &InnerTubeClient,
    q: &NormalizedLyricsQuery,
) -> Option<LyricDocument> {
    let video_id = q.video_id.as_deref().filter(|s| !s.trim().is_empty())?;
    let val = innertube.get_transcript(video_id).await.ok()?;

    let mut lines = Vec::new();
    collect_transcript_cue_groups(&val, &mut lines);
    if lines.is_empty() {
        return None;
    }
    let sync_type = if has_valid_monotonic_line_sync(&lines) {
        LyricSyncType::LineSynced
    } else {
        for line in &mut lines {
            line.start_ms = None;
            line.end_ms = None;
        }
        LyricSyncType::Plain
    };
    Some(LyricDocument {
        provider: "youtube_transcript".to_string(),
        sync_type,
        lines,
        raw_ttml: None,
    })
}

fn collect_transcript_cue_groups(val: &Value, out: &mut Vec<LyricLine>) {
    match val {
        Value::Object(map) => {
            if let Some(cue) = map.get("transcriptCueRenderer") {
                let text = cue
                    .pointer("/cue/simpleText")
                    .and_then(Value::as_str)
                    .or_else(|| {
                        cue.pointer("/cue/runs/0/text").and_then(Value::as_str)
                    })
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                let start_ms = cue
                    .get("startOffsetMs")
                    .and_then(|v| v.as_str().and_then(|s| s.parse().ok()).or_else(|| v.as_u64()));
                let dur_ms = cue
                    .get("durationMs")
                    .and_then(|v| v.as_str().and_then(|s| s.parse().ok()).or_else(|| v.as_u64()));
                if !text.is_empty() {
                    out.push(LyricLine {
                        text,
                        start_ms,
                        end_ms: match (start_ms, dur_ms) {
                            (Some(s), Some(d)) => Some(s + d),
                            _ => None,
                        },
                        syllables: Vec::new(),
                        is_backing: false,
                        agent: None,
                    });
                }
                return;
            }
            for child in map.values() {
                collect_transcript_cue_groups(child, out);
            }
        }
        Value::Array(arr) => {
            for item in arr {
                collect_transcript_cue_groups(item, out);
            }
        }
        _ => {}
    }
}

/// 8. `YOUTUBE_MUSIC` (`next` -> Lyrics tab `MPLYt...` -> anonymous `ANDROID_MUSIC` `browse_mobile`).
pub async fn fetch_youtube_music(
    innertube: &InnerTubeClient,
    q: &NormalizedLyricsQuery,
) -> Option<LyricDocument> {
    let video_id = q.video_id.as_deref().filter(|s| !s.trim().is_empty())?;
    let next_raw = innertube.next_raw(video_id).await.ok()?;
    let (browse_id, params) = find_lyrics_tab_endpoint(&next_raw)?;

    let mobile = innertube
        .browse_mobile(&browse_id, params.as_deref())
        .await
        .ok()?;

    parse_youtube_music_lyrics(&mobile)
}

/// Parses a JSON millisecond timestamp represented as a non-negative integer, float, or string.
fn parse_ms_value(v: &Value) -> Option<u64> {
    if let Some(ms) = v.as_u64() {
        return Some(ms);
    }
    if let Some(ms) = v.as_i64() {
        return u64::try_from(ms).ok();
    }
    if let Some(ms) = v.as_f64() {
        if ms.is_finite() && ms >= 0.0 {
            return Some(ms.round() as u64);
        }
        return None;
    }
    if let Some(s) = v.as_str() {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Ok(ms) = trimmed.parse::<u64>() {
            return Some(ms);
        }
        if let Ok(ms) = trimmed.parse::<f64>() {
            if ms.is_finite() && ms >= 0.0 {
                return Some(ms.round() as u64);
            }
        }
    }
    None
}

/// Enforces the line-sync invariant: every line must carry a parsed `start_ms: Some(...)`
/// timestamp in monotonically non-decreasing order, and multi-line documents must actually
/// advance in time (preventing all-zero or missing-timestamp payloads from claiming `LineSynced`).
pub(crate) fn has_valid_monotonic_line_sync(lines: &[LyricLine]) -> bool {
    if lines.is_empty() {
        return false;
    }
    let mut first: Option<u64> = None;
    let mut prev: Option<u64> = None;
    for line in lines {
        let Some(start) = line.start_ms else {
            return false;
        };
        if let Some(p) = prev {
            if start < p {
                return false;
            }
        } else {
            first = Some(start);
        }
        prev = Some(start);
    }
    if lines.len() > 1 {
        if let (Some(f), Some(last)) = (first, prev) {
            if last <= f {
                return false;
            }
        }
    }
    true
}

/// Parses a YouTube Music `ANDROID_MUSIC` `browse_mobile` response into a `LyricDocument`.
/// Only tags `LyricSyncType::LineSynced` when valid monotonic `start_ms` timestamps were parsed;
/// otherwise classifies as `LyricSyncType::Plain` so it cannot outrank real synced providers.
pub(crate) fn parse_youtube_music_lyrics(mobile: &Value) -> Option<LyricDocument> {
    // Primary: `timedLyricsData`
    let mut timed_lines = Vec::new();
    collect_timed_lyrics_data(mobile, &mut timed_lines);
    if !timed_lines.is_empty() {
        if has_valid_monotonic_line_sync(&timed_lines) {
            return Some(LyricDocument {
                provider: "youtube_music".to_string(),
                sync_type: LyricSyncType::LineSynced,
                lines: timed_lines,
                raw_ttml: None,
            });
        }
        for line in &mut timed_lines {
            line.start_ms = None;
            line.end_ms = None;
        }
        return Some(LyricDocument {
            provider: "youtube_music".to_string(),
            sync_type: LyricSyncType::Plain,
            lines: timed_lines,
            raw_ttml: None,
        });
    }

    // Fallback: `musicDescriptionShelfRenderer` plain text
    let mut plain = None;
    find_description_shelf_lyrics(mobile, &mut plain);
    plain.and_then(|text| parse_plain_lyrics(&text, "youtube_music"))
}

fn find_lyrics_tab_endpoint(val: &Value) -> Option<(String, Option<String>)> {
    match val {
        Value::Object(map) => {
            if let Some(tab) = map.get("tabRenderer") {
                let title = tab.get("title").and_then(Value::as_str).unwrap_or_default();
                let browse_id = tab
                    .pointer("/endpoint/browseEndpoint/browseId")
                    .and_then(Value::as_str);
                if title.eq_ignore_ascii_case("lyrics")
                    || browse_id.is_some_and(|id| id.starts_with("MPLYt"))
                {
                    if let Some(bid) = browse_id {
                        let params = tab
                            .pointer("/endpoint/browseEndpoint/params")
                            .and_then(Value::as_str)
                            .map(ToString::to_string);
                        return Some((bid.to_string(), params));
                    }
                }
            }
            for child in map.values() {
                if let Some(found) = find_lyrics_tab_endpoint(child) {
                    return Some(found);
                }
            }
            None
        }
        Value::Array(arr) => {
            for item in arr {
                if let Some(found) = find_lyrics_tab_endpoint(item) {
                    return Some(found);
                }
            }
            None
        }
        _ => None,
    }
}

fn collect_timed_lyrics_data(val: &Value, out: &mut Vec<LyricLine>) {
    match val {
        Value::Object(map) => {
            if let Some(arr) = map.get("timedLyricsData").and_then(Value::as_array) {
                for item in arr {
                    let text = item
                        .get("lyricLine")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .trim()
                        .to_string();
                    let start_ms = item
                        .pointer("/cueRange/startTimeMilliseconds")
                        .or_else(|| item.get("startTimeMilliseconds"))
                        .and_then(parse_ms_value);
                    let end_ms = item
                        .pointer("/cueRange/endTimeMilliseconds")
                        .or_else(|| item.get("endTimeMilliseconds"))
                        .and_then(parse_ms_value);
                    if !text.is_empty() {
                        out.push(LyricLine {
                            text,
                            start_ms,
                            end_ms,
                            syllables: Vec::new(),
                            is_backing: false,
                            agent: None,
                        });
                    }
                }
                return;
            }
            for child in map.values() {
                collect_timed_lyrics_data(child, out);
            }
        }
        Value::Array(arr) => {
            for item in arr {
                collect_timed_lyrics_data(item, out);
            }
        }
        _ => {}
    }
}

fn find_description_shelf_lyrics(val: &Value, out: &mut Option<String>) {
    if out.is_some() {
        return;
    }
    match val {
        Value::Object(map) => {
            if let Some(shelf) = map.get("musicDescriptionShelfRenderer") {
                if let Some(runs) = shelf.pointer("/description/runs").and_then(Value::as_array) {
                    let joined: String = runs
                        .iter()
                        .filter_map(|r| r.get("text").and_then(Value::as_str))
                        .collect();
                    if !joined.trim().is_empty() {
                        *out = Some(joined);
                        return;
                    }
                }
            }
            for child in map.values() {
                find_description_shelf_lyrics(child, out);
            }
        }
        Value::Array(arr) => {
            for item in arr {
                find_description_shelf_lyrics(item, out);
            }
        }
        _ => {}
    }
}

/// Validates a KuGou `/api/v3/search/song` item against title, artist, and duration so
/// unrelated songs sharing a title + approximate duration are never selected.
pub(crate) fn kugou_song_matches_query(song: &Value, q: &NormalizedLyricsQuery) -> bool {
    let song_title = song
        .get("songname")
        .or_else(|| song.get("songname_original"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let Some(title) = song_title else {
        return false;
    };
    if !titles_match(&q.title, title) {
        return false;
    }

    let filename = song
        .get("filename")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if is_instrumental_marker(filename) && !is_instrumental_marker(&q.title) {
        return false;
    }

    let singer = song
        .get("singername")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default();
    if !artists_match(&q.artist, singer) {
        return false;
    }

    if let (Some(target_ms), Some(song_ms)) = (q.effective_duration_ms(), extract_duration_ms(song)) {
        if !duration_within_tolerance_ms(target_ms, song_ms) {
            return false;
        }
    }
    true
}

/// Validates a KuGou `lyrics.kugou.com/search` candidate against title, artist, and duration.
pub(crate) fn kugou_candidate_matches_query(cand: &Value, q: &NormalizedLyricsQuery) -> bool {
    if let Some(song) = cand
        .get("song")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if !titles_match(&q.title, song) {
            return false;
        }
    }
    if let Some(singer) = cand
        .get("singer")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if !artists_match(&q.artist, singer) {
            return false;
        }
    }
    if let (Some(target_ms), Some(cand_ms)) = (q.effective_duration_ms(), extract_duration_ms(cand)) {
        if !duration_within_tolerance_ms(target_ms, cand_ms) {
            return false;
        }
    }
    true
}

/// 9. `KUGOU` (search -> lyrics search -> download base64 LRC).
pub async fn fetch_kugou(
    http: &reqwest::Client,
    q: &NormalizedLyricsQuery,
) -> Option<LyricDocument> {
    let keyword = match q.album.as_deref().filter(|s| !s.is_empty()) {
        Some(album) => format!("{} - {} {}", q.title, q.artist, album),
        None => format!("{} - {}", q.title, q.artist),
    };

    let search_resp = http
        .get("https://mobileservice.kugou.com/api/v3/search/song")
        .query(&[
            ("version", "9108"),
            ("plat", "0"),
            ("pagesize", "8"),
            ("showtype", "0"),
            ("keyword", keyword.as_str()),
        ])
        .send()
        .await
        .ok()?;
    if !search_resp.status().is_success() {
        return None;
    }
    let search_json: Value = search_resp.json().await.ok()?;
    let songs = search_json
        .pointer("/data/info")
        .and_then(Value::as_array)?;

    let mut chosen_hash: Option<String> = None;
    for song in songs {
        let Some(hash) = song.get("hash").and_then(Value::as_str) else {
            continue;
        };
        if !kugou_song_matches_query(song, q) {
            continue;
        }
        chosen_hash = Some(hash.to_string());
        break;
    }
    let hash = chosen_hash?;

    let cand_resp = http
        .get("https://lyrics.kugou.com/search")
        .query(&[
            ("ver", "1"),
            ("man", "yes"),
            ("client", "pc"),
            ("hash", hash.as_str()),
        ])
        .send()
        .await
        .ok()?;
    if !cand_resp.status().is_success() {
        return None;
    }
    let cand_json: Value = cand_resp.json().await.ok()?;
    let candidates = cand_json.get("candidates").and_then(Value::as_array)?;
    let chosen_cand = candidates
        .iter()
        .find(|cand| kugou_candidate_matches_query(cand, q))?;
    let id = chosen_cand.get("id").and_then(Value::as_str)?;
    let accesskey = chosen_cand.get("accesskey").and_then(Value::as_str)?;

    let dl_resp = http
        .get("https://lyrics.kugou.com/download")
        .query(&[
            ("fmt", "lrc"),
            ("charset", "utf8"),
            ("client", "pc"),
            ("ver", "1"),
            ("id", id),
            ("accesskey", accesskey),
        ])
        .send()
        .await
        .ok()?;
    if !dl_resp.status().is_success() {
        return None;
    }
    let dl_json: Value = dl_resp.json().await.ok()?;
    let content_b64 = dl_json.get("content").and_then(Value::as_str)?;
    let decoded = base64_decode(content_b64)?;
    let lrc_text = String::from_utf8(decoded).ok()?;
    parse_lrc(&lrc_text, "kugou")
}

/// Strictly validates an LRCLIB `/api/search` result: requires both `trackName` and
/// `artistName` to be present and match `q`, plus duration within 3000 ms.
pub(crate) fn lrclib_search_item_matches_query(item: &Value, q: &NormalizedLyricsQuery) -> bool {
    let title = item
        .get("trackName")
        .or_else(|| item.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default();
    if !titles_match(&q.title, title) {
        return false;
    }
    let artist = item
        .get("artistName")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default();
    if !artists_match(&q.artist, artist) {
        return false;
    }
    if let (Some(target), Some(cand)) = (q.effective_duration_ms(), extract_duration_ms(item)) {
        if !duration_within_tolerance_ms(target, cand) {
            return false;
        }
    }
    true
}

/// 10. `LRCLIB` — Exact `/api/get` (never sending `duration=0`) + `/api/search` fuzzy fallback.
pub async fn fetch_lrclib(
    http: &reqwest::Client,
    q: &NormalizedLyricsQuery,
) -> Option<LyricDocument> {
    let target_ms = q.effective_duration_ms();
    if let Some(dur) = q.duration_secs.filter(|&d| d > 0) {
        let mut params = vec![
            ("track_name", q.title.clone()),
            ("artist_name", q.artist.clone()),
            ("duration", dur.to_string()),
        ];
        if let Some(album) = q.album.as_deref().filter(|s| !s.is_empty()) {
            params.push(("album_name", album.to_string()));
        }
        if let Ok(resp) = http
            .get("https://lrclib.net/api/get")
            .query(&params)
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<Value>().await {
                    if metadata_matches_query(&val, q) {
                        if let Some(synced) = val.get("syncedLyrics").and_then(Value::as_str) {
                            if let Some(doc) = parse_lrc(synced, "lrclib") {
                                return Some(doc);
                            }
                        }
                    }
                }
            }
        }
    }

    // Fuzzy search fallback (strictly filtered by title, artist, and <= 3000 ms duration)
    let resp = http
        .get("https://lrclib.net/api/search")
        .query(&[
            ("track_name", q.title.as_str()),
            ("artist_name", q.artist.as_str()),
        ])
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let arr: Vec<Value> = resp.json().await.ok()?;
    let mut best_synced: Option<(u64, &str)> = None;
    for item in &arr {
        if !lrclib_search_item_matches_query(item, q) {
            continue;
        }
        let Some(synced) = item.get("syncedLyrics").and_then(Value::as_str) else {
            continue;
        };
        if synced.trim().is_empty() {
            continue;
        }
        let diff_ms = match (target_ms, extract_duration_ms(item)) {
            (Some(target), Some(cand)) => target.abs_diff(cand),
            _ => 0,
        };
        if best_synced.is_none_or(|(best_diff, _)| diff_ms < best_diff) {
            best_synced = Some((diff_ms, synced));
        }
    }
    best_synced.and_then(|(_, synced)| parse_lrc(synced, "lrclib"))
}

/// 11. `GENIUS` — Lazy plain-text fallback (called ONLY if all synced providers fail).
pub async fn fetch_genius(
    genius_http: &reqwest::Client,
    q: &NormalizedLyricsQuery,
) -> Option<LyricDocument> {
    let query = format!("{} {}", q.title, q.artist);
    let resp = genius_http
        .get("https://genius.com/api/search/multi")
        .query(&[("q", query.as_str())])
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    let sections = val.pointer("/response/sections").and_then(Value::as_array)?;
    let url = select_genius_song_url(sections, q)?;
    if !is_allowed_genius_url(&url) {
        return None;
    }
    let html_resp = genius_http.get(&url).send().await.ok()?;
    if !html_resp.status().is_success() {
        return None;
    }
    let bytes = read_body_bounded(html_resp, MAX_GENIUS_HTML_BYTES).await?;
    let html = String::from_utf8_lossy(&bytes);
    let extracted = extract_genius_lyrics_html(&html)?;
    parse_plain_lyrics(&strip_genius_header(&extracted), "genius")
}

/// Title tokens with parenthetical/bracketed segments (feat., remix tags) removed.
fn core_title_tokens(raw: &str) -> Vec<String> {
    let mut stripped = String::with_capacity(raw.len());
    let mut depth = 0usize;
    for c in raw.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => stripped.push(c),
            _ => {}
        }
    }
    let toks = norm_tokens(&stripped);
    if toks.is_empty() {
        norm_tokens(raw)
    } else {
        toks
    }
}

/// Strict title + artist validation of a Genius search hit `result` object.
pub(crate) fn genius_result_matches_query(result: &Value, q: &NormalizedLyricsQuery) -> bool {
    let title = result
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("");
    if !titles_match(&q.title, title) {
        return false;
    }
    if q.artist.trim().is_empty() {
        return true;
    }

    let mut candidate_artists: Vec<&str> = Vec::new();
    for key in ["artist_names", "primary_artist_names"] {
        if let Some(s) = result.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
            candidate_artists.push(s);
        }
    }
    if let Some(s) = result
        .pointer("/primary_artist/name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        candidate_artists.push(s);
    }
    if let Some(full) = result.get("full_title").and_then(Value::as_str) {
        if let Some((_, by_artist)) = full.rsplit_once(" by ") {
            let trimmed = by_artist.trim();
            if !trimmed.is_empty() {
                candidate_artists.push(trimmed);
            }
        }
    }

    candidate_artists
        .into_iter()
        .any(|cand| artists_match(&q.artist, cand))
}

/// Picks the first `song` hit that passes strict title + artist validation.
pub(crate) fn select_genius_song_url(
    sections: &[Value],
    q: &NormalizedLyricsQuery,
) -> Option<String> {
    for section in sections {
        if section.get("type").and_then(Value::as_str) != Some("song") {
            continue;
        }
        let Some(hits) = section.get("hits").and_then(Value::as_array) else {
            continue;
        };
        for hit in hits {
            let Some(result) = hit.get("result") else {
                continue;
            };
            if !genius_result_matches_query(result, q) {
                continue;
            }
            if let Some(url) = result.get("url").and_then(Value::as_str) {
                return Some(url.to_string());
            }
        }
    }
    None
}

/// Maximum Genius lyrics page size read into memory.
pub(crate) const MAX_GENIUS_HTML_BYTES: usize = 2 * 1024 * 1024;

/// Returns `true` only for `https` URLs without userinfo whose host is `genius.com` or `*.genius.com`.
pub(crate) fn is_allowed_genius_url(raw: &str) -> bool {
    let Ok(url) = url::Url::parse(raw.trim()) else {
        return false;
    };
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    let Some(url::Host::Domain(host)) = url.host() else {
        return false;
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    host == "genius.com" || host.ends_with(".genius.com")
}

/// Chunked body read that aborts (returns `None`) once `max_bytes` is exceeded; checks
/// `Content-Length` first so oversized bodies are never fully buffered.
pub(crate) async fn read_body_bounded(mut resp: reqwest::Response, max_bytes: usize) -> Option<Vec<u8>> {
    if resp.content_length().is_some_and(|l| l > max_bytes as u64) {
        return None;
    }
    let cap = resp
        .content_length()
        .map_or(0, |l| (l as usize).min(max_bytes));
    let mut buf = Vec::with_capacity(cap);
    while let Some(chunk) = resp.chunk().await.ok()? {
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            return None;
        }
        buf.extend_from_slice(&chunk);
    }
    Some(buf)
}

/// Extracts lyrics text from Genius `data-lyrics-container="true"` (or `div.lyrics`) HTML blocks.
pub fn extract_genius_lyrics_html(html: &str) -> Option<String> {
    let mut blocks = Vec::new();
    let mut cursor = 0usize;
    let marker = "data-lyrics-container=\"true\"";
    while let Some(rel) = html[cursor..].find(marker) {
        let pos = cursor + rel;
        let Some(open_end) = html[pos..].find('>') else {
            break;
        };
        let content_start = pos + open_end + 1;
        // Track nested <div> depth to find matching </div>.
        let mut depth = 1usize;
        let mut scan = content_start;
        let mut end_pos = None;
        while scan < html.len() {
            let next_open = html[scan..].find("<div");
            let next_close = html[scan..].find("</div>");
            match (next_open, next_close) {
                (Some(o), Some(c)) if o < c => {
                    depth += 1;
                    scan += o + 4;
                }
                (_, Some(c)) => {
                    depth -= 1;
                    if depth == 0 {
                        end_pos = Some(scan + c);
                        break;
                    }
                    scan += c + 6;
                }
                _ => break,
            }
        }
        if let Some(ep) = end_pos {
            blocks.push(html_block_to_plain_text(&html[content_start..ep]));
            cursor = ep + 6;
        } else {
            break;
        }
    }

    if blocks.is_empty() {
        return None;
    }
    let joined = blocks.join("\n");
    if joined.trim().is_empty() {
        None
    } else {
        Some(joined)
    }
}

fn html_block_to_plain_text(html: &str) -> String {
    let with_breaks = html
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("<br>", "\n");
    let mut out = String::with_capacity(with_breaks.len());
    let mut in_tag = false;
    for ch in with_breaks.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    unescape_xml(&out)
}

/// Orchestrates the parallel lyrics provider race according to the user's persisted
/// `LyricsSourcesConfig` priority order and per-source enablement flags.
#[allow(clippy::too_many_arguments)]
pub async fn run_configured_lyrics_race(
    http: &reqwest::Client,
    genius_http: &reqwest::Client,
    innertube: Option<&InnerTubeClient>,
    normalized: &mut NormalizedLyricsQuery,
    sources_config: &LyricsSourcesConfig,
    prefer_syllable_sync: bool,
    provider_timeout: Duration,
    bini_identify_timeout: Duration,
    genius_timeout: Duration,
) -> Option<LyricDocument> {
    let normalized_cfg = sources_config.normalized();
    let enabled_order: Vec<LyricsProviderKind> = normalized_cfg
        .sources
        .iter()
        .filter(|s| s.enabled)
        .filter_map(|s| LyricsProviderKind::from_source_id(&s.id))
        .collect();

    if enabled_order.is_empty() {
        return None;
    }

    let bini_enabled = enabled_order.contains(&LyricsProviderKind::BiniLyrics);
    let genius_enabled = enabled_order.contains(&LyricsProviderKind::Genius);

    let mut candidates: Vec<(LyricsProviderKind, LyricDocument)> = Vec::new();
    let mut bini_already_queried = false;

    // Pre-race BiniLyrics ISRC identification (<= 2.5s) only when BiniLyrics is enabled
    // and ISRC is unknown, so LRC_RED can hit `/s/{ISRC}.ttml` directly.
    if bini_enabled && normalized.isrc.is_none() {
        bini_already_queried = true;
        if let Ok(ident) = timeout(bini_identify_timeout, fetch_bini_lyrics(http, normalized)).await
        {
            if let Some(isrc) = ident.isrc {
                normalized.isrc = Some(isrc);
            }
            if let Some(doc) = ident.doc {
                if timeline_fits_duration(
                    LyricsProviderKind::BiniLyrics,
                    &doc,
                    normalized.effective_duration_ms(),
                ) {
                    candidates.push((LyricsProviderKind::BiniLyrics, doc));
                }
            }
        }
    }

    let top_word_provider = enabled_order
        .iter()
        .copied()
        .find(|kind| kind.is_word_capable());

    // If BiniLyrics is the top-priority word-capable provider and already returned WordSynced
    // during pre-race identification, we can return immediately without launching other providers.
    if let Some(top_word) = top_word_provider {
        if candidates
            .iter()
            .any(|(k, d)| *k == top_word && d.sync_type == LyricSyncType::WordSynced)
        {
            return select_winning_lyrics_with_priority(candidates, &enabled_order);
        }
    }

    // Launch all enabled synced providers concurrently in a JoinSet.
    let mut join_set: JoinSet<(LyricsProviderKind, Option<LyricDocument>)> = JoinSet::new();
    let mut remaining_word_capable = 0usize;

    for &kind in &enabled_order {
        if kind == LyricsProviderKind::Genius {
            continue;
        }
        if kind == LyricsProviderKind::BiniLyrics && bini_already_queried {
            continue;
        }

        match kind {
            LyricsProviderKind::LrcRed => {
                remaining_word_capable += 1;
                let http = http.clone();
                let q = normalized.clone();
                join_set.spawn(async move {
                    let res = timeout(provider_timeout, fetch_lrc_red(&http, &q))
                        .await
                        .ok()
                        .flatten();
                    (LyricsProviderKind::LrcRed, res)
                });
            }
            LyricsProviderKind::BiniLyrics => {
                remaining_word_capable += 1;
                let http = http.clone();
                let q = normalized.clone();
                join_set.spawn(async move {
                    let res = timeout(provider_timeout, fetch_bini_lyrics(&http, &q))
                        .await
                        .ok()
                        .and_then(|r| r.doc);
                    (LyricsProviderKind::BiniLyrics, res)
                });
            }
            LyricsProviderKind::BetterLyrics => {
                remaining_word_capable += 1;
                let http = http.clone();
                let q = normalized.clone();
                join_set.spawn(async move {
                    let res = timeout(provider_timeout, fetch_better_lyrics(&http, &q))
                        .await
                        .ok()
                        .flatten();
                    (LyricsProviderKind::BetterLyrics, res)
                });
            }
            LyricsProviderKind::BetterLyricsPortato => {
                remaining_word_capable += 1;
                let http = http.clone();
                let q = normalized.clone();
                join_set.spawn(async move {
                    let res = timeout(provider_timeout, fetch_better_lyrics_portato(&http, &q))
                        .await
                        .ok()
                        .flatten();
                    (LyricsProviderKind::BetterLyricsPortato, res)
                });
            }
            LyricsProviderKind::LyricsPlus => {
                remaining_word_capable += 1;
                let http = http.clone();
                let q = normalized.clone();
                join_set.spawn(async move {
                    let res = timeout(provider_timeout, fetch_lyrics_plus(&http, &q))
                        .await
                        .ok()
                        .flatten();
                    (LyricsProviderKind::LyricsPlus, res)
                });
            }
            LyricsProviderKind::Unison => {
                remaining_word_capable += 1;
                let http = http.clone();
                let q = normalized.clone();
                join_set.spawn(async move {
                    let res = timeout(provider_timeout, fetch_unison(&http, &q))
                        .await
                        .ok()
                        .flatten();
                    (LyricsProviderKind::Unison, res)
                });
            }
            LyricsProviderKind::YouTubeTranscript => {
                if let (Some(it), true) = (innertube.cloned(), normalized.video_id.is_some()) {
                    let q = normalized.clone();
                    join_set.spawn(async move {
                        let res = timeout(provider_timeout, fetch_youtube_transcript(&it, &q))
                            .await
                            .ok()
                            .flatten();
                        (LyricsProviderKind::YouTubeTranscript, res)
                    });
                }
            }
            LyricsProviderKind::YouTubeMusic => {
                if let (Some(it), true) = (innertube.cloned(), normalized.video_id.is_some()) {
                    let q = normalized.clone();
                    join_set.spawn(async move {
                        let res = timeout(provider_timeout, fetch_youtube_music(&it, &q))
                            .await
                            .ok()
                            .flatten();
                        (LyricsProviderKind::YouTubeMusic, res)
                    });
                }
            }
            LyricsProviderKind::KuGou => {
                let http = http.clone();
                let q = normalized.clone();
                join_set.spawn(async move {
                    let res = timeout(provider_timeout, fetch_kugou(&http, &q))
                        .await
                        .ok()
                        .flatten();
                    (LyricsProviderKind::KuGou, res)
                });
            }
            LyricsProviderKind::LrcLib => {
                let http = http.clone();
                let q = normalized.clone();
                join_set.spawn(async move {
                    let res = timeout(provider_timeout, fetch_lrclib(&http, &q))
                        .await
                        .ok()
                        .flatten();
                    (LyricsProviderKind::LrcLib, res)
                });
            }
            LyricsProviderKind::Genius => {}
        }
    }

    while let Some(joined) = join_set.join_next().await {
        if let Ok((kind, maybe_doc)) = joined {
            if kind.is_word_capable() && remaining_word_capable > 0 {
                remaining_word_capable -= 1;
            }
            if let Some(doc) = maybe_doc {
                if timeline_fits_duration(kind, &doc, normalized.effective_duration_ms()) {
                    let is_top_word =
                        Some(kind) == top_word_provider && doc.sync_type == LyricSyncType::WordSynced;
                    candidates.push((kind, doc));
                    if is_top_word {
                        join_set.abort_all();
                        break;
                    }
                }
            }
            let has_synced = candidates
                .iter()
                .any(|(_, d)| d.sync_type != LyricSyncType::Plain);
            if has_synced && (!prefer_syllable_sync || remaining_word_capable == 0) {
                join_set.abort_all();
                break;
            }
        }
    }

    let mut winner = select_winning_lyrics_with_priority(candidates, &enabled_order);

    // Lazy Genius plain-text fallback: only invoked if Genius is enabled and all other providers returned nothing.
    if winner.is_none() && genius_enabled {
        if let Ok(Some(genius_doc)) =
            timeout(genius_timeout, fetch_genius(genius_http, normalized)).await
        {
            winner = Some(genius_doc);
        }
    }

    winner
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn test_genius_rejects_unrelated_hit_and_accepts_match() {
        let q = NormalizedLyricsQuery {
            title: "Dumes (feat. Wawes)".to_string(),
            artist: "Denny Caknan".to_string(),
            album: None,
            duration_ms: None,
            ..sample_query(None)
        };
        let sections = serde_json::json!([{"type": "song", "hits": [
            {"result": {"title": "Dreams", "artist_names": "Fleetwood Mac", "url": "https://genius.com/fm-dreams-lyrics"}},
            {"result": {"title": "Dumes", "artist_names": "Denny Caknan & Wawes", "url": "https://genius.com/dc-dumes-lyrics"}}
        ]}]);
        let arr = sections.as_array().unwrap();
        assert_eq!(
            select_genius_song_url(arr, &q).as_deref(),
            Some("https://genius.com/dc-dumes-lyrics")
        );
        let only_wrong = serde_json::json!([{"type": "song", "hits": [
            {"result": {"title": "Dumb", "artist_names": "Nirvana", "url": "https://genius.com/x"}},
            {"result": {"title": "Dumes", "artist_names": "Someone Else", "url": "https://genius.com/y"}}
        ]}]);
        assert!(select_genius_song_url(only_wrong.as_array().unwrap(), &q).is_none());
    }

    #[test]
    fn test_genius_url_host_validation() {
        for ok in [
            "https://genius.com/Artist-song-lyrics",
            "https://www.genius.com/x",
            "https://api.genius.com/x",
        ] {
            assert!(is_allowed_genius_url(ok), "{ok}");
        }
        for bad in [
            "http://genius.com/x",
            "https://genius.com.evil.com/x",
            "https://notgenius.com/x",
            "https://genius.com@evil.com/x",
            "https://u:p@genius.com/x",
            "https://169.254.169.254/",
            "file:///etc/passwd",
        ] {
            assert!(!is_allowed_genius_url(bad), "{bad}");
        }
    }

    async fn serve_body(body: Vec<u8>, chunked: bool) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            if let Ok((mut s, _)) = listener.accept().await {
                let mut buf = [0u8; 2048];
                let _ = s.read(&mut buf).await;
                if chunked {
                    let _ = s
                        .write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n")
                        .await;
                    for part in body.chunks(4096) {
                        let head = format!("{:x}\r\n", part.len());
                        if s.write_all(head.as_bytes()).await.is_err()
                            || s.write_all(part).await.is_err()
                            || s.write_all(b"\r\n").await.is_err()
                        {
                            return;
                        }
                    }
                    let _ = s.write_all(b"0\r\n\r\n").await;
                } else {
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = s.write_all(head.as_bytes()).await;
                    let _ = s.write_all(&body).await;
                }
            }
        });
        format!("http://{addr}/")
    }

    #[tokio::test]
    async fn test_genius_read_body_bounded() {
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let url = serve_body(vec![1u8; 1000], false).await;
        let resp = client.get(&url).send().await.unwrap();
        assert_eq!(read_body_bounded(resp, 2000).await.unwrap().len(), 1000);

        let big = MAX_GENIUS_HTML_BYTES + 1;
        let url = serve_body(vec![1u8; big], false).await;
        let resp = client.get(&url).send().await.unwrap();
        assert!(read_body_bounded(resp, MAX_GENIUS_HTML_BYTES).await.is_none());

        let url = serve_body(vec![1u8; big], true).await;
        let resp = client.get(&url).send().await.unwrap();
        assert!(read_body_bounded(resp, MAX_GENIUS_HTML_BYTES).await.is_none());
    }

    fn sample_query(duration_ms: Option<u64>) -> NormalizedLyricsQuery {
        NormalizedLyricsQuery {
            title: "Blinding Lights".to_string(),
            artist: "The Weeknd".to_string(),
            album: Some("After Hours".to_string()),
            duration_ms,
            duration_secs: duration_ms.map(|ms| (ms + 500) / 1000),
            video_id: Some("fHI8X4OXluQ".to_string()),
            isrc: None,
        }
    }

    #[test]
    fn test_strict_3000ms_duration_tolerance() {
        assert!(duration_within_tolerance_ms(200_000, 200_000));
        assert!(duration_within_tolerance_ms(200_000, 203_000));
        assert!(duration_within_tolerance_ms(200_000, 197_000));
        assert!(!duration_within_tolerance_ms(200_000, 203_001));
        assert!(!duration_within_tolerance_ms(200_000, 196_999));
        // Long-intro Music Video (262s) vs Official Audio (200s) MUST be rejected.
        assert!(!duration_within_tolerance_ms(200_000, 262_000));
    }

    #[test]
    fn test_metadata_matches_query_rejects_duration_mismatch_over_3000ms() {
        let q = sample_query(Some(200_000));

        let within = json!({
            "metadata": {
                "title": "Blinding Lights",
                "artist": "The Weeknd",
                "durationMs": 202_800
            }
        });
        assert!(metadata_matches_query(&within, &q));

        let too_long_mv = json!({
            "metadata": {
                "title": "Blinding Lights",
                "artist": "The Weeknd",
                "duration": 205
            }
        });
        assert!(!metadata_matches_query(&too_long_mv, &q));
    }

    #[test]
    fn test_ttml_body_duration_matches_3000ms() {
        let ttml_ok = r#"<tt><body dur="03:22.000"><div><p begin="1000ms">Hi</p></div></body></tt>"#;
        let ttml_mv = r#"<tt><body dur="04:22.000"><div><p begin="1000ms">Hi</p></div></body></tt>"#;
        assert!(ttml_body_duration_matches(ttml_ok, Some(200_000)));
        assert!(!ttml_body_duration_matches(ttml_mv, Some(200_000)));
    }

    #[test]
    fn test_metadata_matches_query_rejects_filler_word_artist_false_positives() {
        let q = sample_query(Some(200_000));

        // Cover artist sharing only filler word "The" must be rejected.
        let cover_the = json!({
            "trackName": "Blinding Lights",
            "artistName": "The Covers",
            "duration": 200
        });
        assert!(!metadata_matches_query(&cover_the, &q));

        // Unrelated artist sharing only filler words ("feat", "official", "topic", "and") must be rejected.
        let q_feat = NormalizedLyricsQuery {
            title: "Save Your Tears".to_string(),
            artist: "The Weeknd feat. Ariana Grande".to_string(),
            album: None,
            duration_ms: Some(215_000),
            duration_secs: Some(215),
            video_id: None,
            isrc: None,
        };
        let cover_feat = json!({
            "trackName": "Save Your Tears",
            "artistName": "Acoustic Sessions feat. Official Topic",
            "duration": 215
        });
        assert!(!metadata_matches_query(&cover_feat, &q_feat));

        // Actual artist match (with or without extra featured artist) must pass.
        let exact_artist = json!({
            "trackName": "Blinding Lights",
            "artistName": "The Weeknd",
            "duration": 200
        });
        assert!(metadata_matches_query(&exact_artist, &q));

        // Payloads that intentionally omit metadata fields must still be accepted.
        let bare_payload = json!({
            "lyrics": [
                { "time": 1000, "duration": 2000, "text": "I've been tryna call" }
            ]
        });
        assert!(metadata_matches_query(&bare_payload, &q));
    }

    #[test]
    fn test_structured_json_syllabus_reconciles_inter_word_spaces() {
        let payload = json!({
            "lyrics": [
                {
                    "time": 1000,
                    "duration": 2500,
                    "text": "But you been could've",
                    "syllabus": [
                        { "time": 1000, "duration": 300, "text": "But" },
                        { "time": 1300, "duration": 300, "text": "you" },
                        { "time": 1600, "duration": 400, "text": "been" },
                        { "time": 2000, "duration": 400, "text": "could" },
                        { "time": 2400, "duration": 400, "text": "'ve" }
                    ]
                },
                {
                    "time": 4000,
                    "duration": 1500,
                    "text": "Different text entirely",
                    "syllabus": [
                        { "time": 4000, "duration": 500, "text": "Alpha" },
                        { "time": 4500, "duration": 500, "text": "Beta" }
                    ]
                }
            ]
        });

        let doc = parse_generic_lyrics_payload(&payload, "unison").unwrap();
        assert_eq!(doc.sync_type, LyricSyncType::WordSynced);
        assert_eq!(doc.lines.len(), 2);

        let syl_texts: Vec<&str> = doc.lines[0]
            .syllables
            .iter()
            .map(|s| s.text.as_str())
            .collect();
        assert_eq!(syl_texts, vec!["But ", "you ", "been ", "could", "'ve"]);
        let reconstructed: String = doc.lines[0]
            .syllables
            .iter()
            .map(|s| s.text.as_str())
            .collect();
        assert_eq!(reconstructed, "But you been could've");

        // When line.text does not match syllabus tokens, syllables must remain untouched.
        let untouched: Vec<&str> = doc.lines[1]
            .syllables
            .iter()
            .map(|s| s.text.as_str())
            .collect();
        assert_eq!(untouched, vec!["Alpha", "Beta"]);
    }

    #[test]
    fn test_youtube_music_timed_lyrics_parsing_and_plain_downgrade() {
        // 1. Valid ANDROID_MUSIC timedLyricsData with string timestamps -> LineSynced
        let valid_strings = json!({
            "contents": {
                "elementRenderer": {
                    "newElement": {
                        "type": {
                            "componentType": {
                                "model": {
                                    "timedLyricsModel": {
                                        "lyricsData": {
                                            "timedLyricsData": [
                                                {
                                                    "lyricLine": "First timed line",
                                                    "cueRange": {
                                                        "startTimeMilliseconds": "2210",
                                                        "endTimeMilliseconds": "7440"
                                                    }
                                                },
                                                {
                                                    "lyricLine": "Second timed line",
                                                    "cueRange": {
                                                        "startTimeMilliseconds": "7440",
                                                        "endTimeMilliseconds": "12000"
                                                    }
                                                }
                                            ]
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        });
        let doc = parse_youtube_music_lyrics(&valid_strings).expect("valid timed lyrics");
        assert_eq!(doc.provider, "youtube_music");
        assert_eq!(doc.sync_type, LyricSyncType::LineSynced);
        assert_eq!(doc.lines.len(), 2);
        assert_eq!(doc.lines[0].start_ms, Some(2210));
        assert_eq!(doc.lines[0].end_ms, Some(7440));
        assert_eq!(doc.lines[1].start_ms, Some(7440));
        assert_eq!(doc.lines[1].end_ms, Some(12000));

        // 2. Valid timedLyricsData with numeric timestamps -> LineSynced
        let valid_numbers = json!({
            "timedLyricsData": [
                {
                    "lyricLine": "Numeric one",
                    "cueRange": {
                        "startTimeMilliseconds": 1200,
                        "endTimeMilliseconds": 3400
                    }
                },
                {
                    "lyricLine": "Numeric two",
                    "cueRange": {
                        "startTimeMilliseconds": 3400,
                        "endTimeMilliseconds": 6000
                    }
                }
            ]
        });
        let num_doc = parse_youtube_music_lyrics(&valid_numbers).expect("numeric timed lyrics");
        assert_eq!(num_doc.sync_type, LyricSyncType::LineSynced);
        assert_eq!(num_doc.lines[0].start_ms, Some(1200));
        assert_eq!(num_doc.lines[1].end_ms, Some(6000));

        // 3. Untimed `timedLyricsData` (no `cueRange`, as returned by YTM for plain tracks) -> Plain
        let untimed = json!({
            "timedLyricsData": [
                { "lyricLine": "Yeah" },
                { "lyricLine": "I've been tryna call" },
                { "lyricLine": "I've been on my own for long enough" }
            ]
        });
        let plain_doc = parse_youtube_music_lyrics(&untimed).expect("untimed lyrics");
        assert_eq!(plain_doc.provider, "youtube_music");
        assert_eq!(plain_doc.sync_type, LyricSyncType::Plain);
        assert_eq!(plain_doc.lines.len(), 3);
        assert!(plain_doc.lines.iter().all(|l| l.start_ms.is_none() && l.end_ms.is_none()));

        // Must never beat a true synced provider (even lower-priority LrcLib) in winner selection.
        let winner = select_winning_lyrics_with_priority(
            vec![
                (LyricsProviderKind::YouTubeMusic, plain_doc),
                (
                    LyricsProviderKind::LrcLib,
                    LyricDocument {
                        provider: "lrclib".to_string(),
                        sync_type: LyricSyncType::LineSynced,
                        lines: vec![
                            LyricLine {
                                text: "Yeah".to_string(),
                                start_ms: Some(1000),
                                end_ms: Some(3000),
                                syllables: Vec::new(),
                                is_backing: false,
                                agent: None,
                            },
                            LyricLine {
                                text: "I've been tryna call".to_string(),
                                start_ms: Some(3000),
                                end_ms: Some(6000),
                                syllables: Vec::new(),
                                is_backing: false,
                                agent: None,
                            },
                        ],
                        raw_ttml: None,
                    },
                ),
            ],
            LyricsProviderKind::default_priority(),
        )
        .expect("winner");
        assert_eq!(winner.provider, "lrclib");
        assert_eq!(winner.sync_type, LyricSyncType::LineSynced);

        // 4. All-zero timestamps or non-monotonic timestamps -> downgrade to Plain
        let all_zero = json!({
            "timedLyricsData": [
                { "lyricLine": "Line 1", "cueRange": { "startTimeMilliseconds": "0" } },
                { "lyricLine": "Line 2", "cueRange": { "startTimeMilliseconds": "0" } }
            ]
        });
        let zero_doc = parse_youtube_music_lyrics(&all_zero).expect("all-zero doc");
        assert_eq!(zero_doc.sync_type, LyricSyncType::Plain);
        assert!(zero_doc.lines.iter().all(|l| l.start_ms.is_none()));

        let non_monotonic = json!({
            "timedLyricsData": [
                { "lyricLine": "Later", "cueRange": { "startTimeMilliseconds": "9000" } },
                { "lyricLine": "Earlier", "cueRange": { "startTimeMilliseconds": "2000" } }
            ]
        });
        let bad_order = parse_youtube_music_lyrics(&non_monotonic).expect("non-monotonic doc");
        assert_eq!(bad_order.sync_type, LyricSyncType::Plain);
        assert!(bad_order.lines.iter().all(|l| l.start_ms.is_none()));
    }

    #[test]
    fn test_strict_artist_validation_rejects_same_title_different_artist() {
        let q = NormalizedLyricsQuery {
            title: "Slow".to_string(),
            artist: "Jane & The Boy".to_string(),
            album: Some("Slow".to_string()),
            duration_ms: Some(160_000),
            duration_secs: Some(160),
            video_id: Some("abc123".to_string()),
            isrc: None,
        };

        // Direct artist matching checks.
        assert!(artists_match("Jane & The Boy", "Jane & The Boy"));
        assert!(artists_match("Jane & The Boy", "Jane and The Boy"));
        assert!(artists_match("Jane & The Boy", "Jane & The Boy feat. Guest"));
        assert!(artists_match("The Weeknd", "The Weeknd, Ariana Grande"));
        assert!(artists_match("Denny Caknan", "Denny Caknan & Wawes"));
        assert!(artists_match("Ne-Yo", "NeYo"));

        assert!(!artists_match("Jane & The Boy", "Kylie Minogue"));
        assert!(!artists_match("Jane & The Boy", "Boy Pablo"));
        assert!(!artists_match("Jane & The Boy", "The Boy"));
        assert!(!artists_match("Jane & The Boy", "Jane Doe"));
        assert!(!artists_match("Jane & The Boy", ""));
        assert!(!artists_match("Lil Wayne", "Lil Nas X"));

        // KuGou song search: same title + identical duration but wrong artist MUST be rejected.
        let kugou_wrong_artist = json!({
            "hash": "deadbeef",
            "songname": "Slow",
            "singername": "Boy Pablo",
            "filename": "Boy Pablo - Slow",
            "duration": 160
        });
        assert!(!kugou_song_matches_query(&kugou_wrong_artist, &q));

        let kugou_other_artist = json!({
            "hash": "deadbeef",
            "songname": "Slow",
            "singername": "Kylie Minogue",
            "filename": "Kylie Minogue - Slow",
            "duration": 160
        });
        assert!(!kugou_song_matches_query(&kugou_other_artist, &q));

        // KuGou instrumental version of the same song MUST be rejected for vocal query.
        let kugou_instrumental = json!({
            "hash": "29eddf48",
            "songname": "Slow (Instrumental Version)",
            "songname_original": "Slow",
            "singername": "Jane & The Boy",
            "filename": "Jane & The Boy - Slow (Instrumental Version)",
            "duration": 160
        });
        assert!(!kugou_song_matches_query(&kugou_instrumental, &q));

        // KuGou genuine match MUST be accepted.
        let kugou_exact = json!({
            "hash": "ac8ed9b3",
            "songname": "Slow",
            "singername": "Jane & The Boy",
            "filename": "Jane & The Boy - Slow",
            "duration": 160
        });
        assert!(kugou_song_matches_query(&kugou_exact, &q));

        // KuGou lyrics candidate stage must also reject mismatched singer.
        let kugou_cand_wrong = json!({
            "id": "1",
            "accesskey": "abc",
            "song": "Slow",
            "singer": "Someone Else",
            "duration": 160_000
        });
        assert!(!kugou_candidate_matches_query(&kugou_cand_wrong, &q));

        let kugou_cand_ok = json!({
            "id": "2",
            "accesskey": "def",
            "song": "Slow",
            "singer": "Jane & The Boy",
            "duration": 160_470
        });
        assert!(kugou_candidate_matches_query(&kugou_cand_ok, &q));

        // LRCLIB search: same title + matching duration but different/empty artist MUST be rejected.
        let lrclib_wrong = json!({
            "trackName": "Slow",
            "artistName": "Matoma",
            "duration": 160,
            "syncedLyrics": "[00:05.00] Now I'm candy crushing"
        });
        assert!(!lrclib_search_item_matches_query(&lrclib_wrong, &q));

        let lrclib_empty_artist = json!({
            "trackName": "Slow",
            "artistName": "",
            "duration": 160
        });
        assert!(!lrclib_search_item_matches_query(&lrclib_empty_artist, &q));

        let lrclib_ok = json!({
            "trackName": "Slow",
            "artistName": "Jane & The Boy",
            "duration": 160
        });
        assert!(lrclib_search_item_matches_query(&lrclib_ok, &q));

        // LRC_RED search hit: different or empty artist MUST be rejected.
        let lrc_red_wrong = json!({
            "isrc": "USRC17607839",
            "title": "Slow",
            "artist": "Boy Pablo",
            "duration": 160
        });
        assert!(!lrc_red_hit_matches_query(&lrc_red_wrong, &q));

        let lrc_red_empty = json!({
            "isrc": "USRC17607839",
            "title": "Slow",
            "artist": "",
            "duration": 160
        });
        assert!(!lrc_red_hit_matches_query(&lrc_red_empty, &q));

        let lrc_red_ok = json!({
            "isrc": "USRC17607839",
            "title": "Slow",
            "artist": "Jane and The Boy",
            "duration": 160
        });
        assert!(lrc_red_hit_matches_query(&lrc_red_ok, &q));
    }
}
