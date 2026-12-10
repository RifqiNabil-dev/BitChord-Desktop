use std::collections::BTreeSet;

use crate::models::{AddonTrack, Track};

/// Version markers that MUST match identically in both directions.
const VERSION_MARKERS: &[&str] = &[
    "remix",
    "live",
    "acoustic",
    "instrumental",
    "karaoke",
    "sped",
    "speed",
    "speedup",
    "spedup",
    "fast",
    "slowed",
    "slow",
    "reverb",
    "nightcore",
    "cover",
    "tribute",
    "lullaby",
    "acapella",
    "pitched",
    "8d",
    "chopped",
    "screwed",
    "extended",
];

/// Neutral packaging phrases that do not veto a match.
const NEUTRAL_LABELS: &[&str] = &[
    "album version",
    "radio edit",
    "deluxe version",
    "deluxe edition",
    "deluxe",
    "remastered",
    "remaster",
    "explicit",
    "clean",
    "official audio",
    "official video",
    "official music video",
    "official lyric video",
    "lyric video",
    "lyrics",
    "audio",
    "hd",
    "4k",
    "hq",
    "single version",
];

/// Configuration for `TrackMatcher` gates and tolerances.
#[derive(Debug, Clone, Copy)]
pub struct MatchConfig {
    /// Strict duration tolerance for automatic add-on substitution (default: `4.0` seconds).
    pub duration_tolerance_secs: f64,
    /// Hard maximum duration difference for non-video tracks.
    pub hard_max_duration_diff_secs: f64,
    /// Hard maximum duration difference for music videos when artist matches.
    pub video_max_duration_diff_secs: f64,
}

impl Default for MatchConfig {
    fn default() -> Self {
        Self {
            duration_tolerance_secs: 4.0,
            hard_max_duration_diff_secs: 30.0,
            video_max_duration_diff_secs: 90.0,
        }
    }
}

/// Normalized representation of a track title for strict comparison.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedTitle {
    pub core: String,
    pub words: Vec<String>,
    pub versions: BTreeSet<String>,
    pub context: BTreeSet<String>,
    pub paren_segments: Vec<String>,
}

/// Detailed match evaluation result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchEvaluation {
    pub score: i32,
}

/// Normalizes common full-width Unicode forms and CJK brackets into ASCII equivalents.
fn normalize_unicode_basic(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            // Full-width ASCII variants (FF01..=FF5E -> 21..=7E)
            '\u{FF01}'..='\u{FF5E}' => {
                if let Some(ascii) = char::from_u32((ch as u32) - 0xFEE0) {
                    out.push(ascii);
                }
            }
            '\u{3000}' => out.push(' '),
            '「' | '『' | '【' | '〔' | '[' | '{' => out.push('('),
            '」' | '』' | '】' | '〕' | ']' | '}' => out.push(')'),
            '’' | '‘' | '`' => out.push('\''),
            '“' | '”' => out.push('"'),
            '–' | '—' | '−' => out.push('-'),
            other => out.push(other),
        }
    }
    out
}

fn clean_alnum_words(text: &str) -> Vec<String> {
    let folded = text.replace('&', " and ");
    let mut words = Vec::new();
    let mut current = String::new();

    for ch in folded.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                current.push(lc);
            }
        } else if ch == '\'' {
            // Keep contractions joined (e.g. don't -> dont)
        } else if !current.is_empty() {
            words.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

fn strip_feat_clause(text: &str) -> String {
    let lower = text.to_lowercase();
    for marker in [" feat. ", " feat ", " ft. ", " ft ", " featuring ", " part. "] {
        if let Some(idx) = lower.find(marker) {
            return text[..idx].trim().to_string();
        }
    }
    text.trim().to_string()
}

fn is_neutral_segment(seg_lower: &str) -> bool {
    let trimmed = seg_lower.trim();
    if trimmed.is_empty() || trimmed.starts_with("from ") || trimmed.starts_with("feat") || trimmed.starts_with("ft.") || trimmed.starts_with("ft ") {
        return true;
    }
    if NEUTRAL_LABELS.iter().any(|&lbl| trimmed == lbl) {
        return true;
    }
    // e.g. "2017 remaster" / "2020 remastered"
    if trimmed.contains("remaster") {
        return true;
    }
    false
}

fn extract_versions_from_words(words: &[String], versions: &mut BTreeSet<String>) {
    for w in words {
        if w == "a" || w == "cappella" {
            continue;
        }
        if matches!(w.as_str(), "sped" | "speed" | "speedup" | "spedup" | "fast") {
            versions.insert("sped".to_string());
            continue;
        }
        if matches!(w.as_str(), "slowed" | "slow") {
            versions.insert("slowed".to_string());
            continue;
        }
        for &marker in VERSION_MARKERS {
            if w == marker || (marker == "acapella" && w == "acappella") {
                versions.insert(marker.to_string());
            }
        }
    }
    // Check two-word "a cappella" / "sped up" / "speed up"
    for pair in words.windows(2) {
        if pair[0] == "a" && (pair[1] == "cappella" || pair[1] == "capella") {
            versions.insert("acapella".to_string());
        } else if (pair[0] == "sped" || pair[0] == "speed") && pair[1] == "up" {
            versions.insert("sped".to_string());
        }
    }
}

/// Parses and normalizes a raw track title into core words, version markers, and context tokens.
pub fn parse_title(raw: &str) -> ParsedTitle {
    let normalized = normalize_unicode_basic(raw);
    let mut main_part = String::new();
    let mut paren_segments = Vec::new();
    let mut current_paren = String::new();
    let mut depth: usize = 0;

    for ch in normalized.chars() {
        match ch {
            '(' => {
                if depth > 0 {
                    current_paren.push(' ');
                }
                depth += 1;
            }
            ')' => {
                if depth > 0 {
                    depth -= 1;
                    if depth == 0 {
                        let seg = current_paren.trim().to_string();
                        if !seg.is_empty() {
                            paren_segments.push(seg);
                        }
                        current_paren.clear();
                    }
                }
            }
            _ => {
                if depth > 0 {
                    current_paren.push(ch);
                } else {
                    main_part.push(ch);
                }
            }
        }
    }
    if !current_paren.trim().is_empty() {
        paren_segments.push(current_paren.trim().to_string());
    }

    // Also split trailing " - <suffix>" if suffix looks like a version/packaging tag
    let mut trailing_segments = Vec::new();
    let mut base_main = main_part.trim().to_string();
    if let Some((left, right)) = base_main.rsplit_once(" - ") {
        let right_owned = right.trim().to_string();
        let left_owned = left.trim().to_string();
        let right_lower = right_owned.to_lowercase();
        let right_words = clean_alnum_words(&right_lower);
        let has_version = right_words
            .iter()
            .any(|w| VERSION_MARKERS.contains(&w.as_str()));
        if has_version || is_neutral_segment(&right_lower) {
            base_main = left_owned;
            trailing_segments.push(right_owned);
        }
    }

    let base_no_feat = strip_feat_clause(&base_main);
    let words = clean_alnum_words(&base_no_feat);
    let core = words.join(" ");

    let mut versions = BTreeSet::new();
    let mut context = BTreeSet::new();

    // Check versions in core title as well (e.g. "Song Name Live")
    extract_versions_from_words(&words, &mut versions);

    for seg in paren_segments.iter().chain(trailing_segments.iter()) {
        let seg_lower = seg.to_lowercase();
        let seg_words = clean_alnum_words(&seg_lower);
        let before = versions.len();
        extract_versions_from_words(&seg_words, &mut versions);
        if versions.len() == before && !is_neutral_segment(&seg_lower) {
            for w in seg_words {
                if w.len() >= 2 {
                    context.insert(w);
                }
            }
        }
    }

    ParsedTitle {
        core,
        words,
        versions,
        context,
        paren_segments,
    }
}

/// Cleans an artist string into normalized individual artist names.
pub fn split_artists(raw: &str) -> Vec<String> {
    let normalized = normalize_unicode_basic(raw)
        .replace(" - Topic", "")
        .replace(" - topic", "");
    let replaced = normalized
        .replace(" feat. ", ",")
        .replace(" ft. ", ",")
        .replace(" featuring ", ",")
        .replace(" & ", ",")
        .replace(" x ", ",")
        .replace(" X ", ",")
        .replace(';', ",")
        .replace('/', ",");

    let mut out = Vec::new();
    for part in replaced.split(',') {
        let cleaned = clean_alnum_words(part).join(" ");
        if !cleaned.is_empty() && !out.contains(&cleaned) {
            out.push(cleaned);
        }
    }
    out
}

/// Generates prioritized search queries for an add-on `/search` endpoint.
pub fn build_queries(title: &str, artist: &str) -> Vec<String> {
    let parsed = parse_title(title);
    let mut searchable = parsed.core.clone();
    for ver in &parsed.versions {
        if !parsed.words.iter().any(|w| w == ver) {
            searchable.push(' ');
            searchable.push_str(ver);
        }
    }
    let searchable = searchable.trim().to_string();
    if searchable.is_empty() {
        return Vec::new();
    }

    let artists = split_artists(artist);
    let mut queries = Vec::new();
    if let Some(primary) = artists.first() {
        queries.push(format!("{searchable} {primary}"));
    }
    if !queries.iter().any(|q| q == &searchable) {
        queries.push(searchable);
    }
    queries
}

fn core_matches(target: &ParsedTitle, cand: &ParsedTitle) -> bool {
    if target.core.is_empty() || cand.core.is_empty() {
        return false;
    }
    if target.core == cand.core {
        return true;
    }
    // Cross-script parenthetical translation match
    for seg in &target.paren_segments {
        let seg_core = clean_alnum_words(seg).join(" ");
        if !seg_core.is_empty() && seg_core == cand.core {
            return true;
        }
    }
    for seg in &cand.paren_segments {
        let seg_core = clean_alnum_words(seg).join(" ");
        if !seg_core.is_empty() && seg_core == target.core {
            return true;
        }
    }
    // Containment when both core titles are longer than 3 chars
    if target.core.len() > 3 && cand.core.len() > 3 {
        if target.core.contains(&cand.core) || cand.core.contains(&target.core) {
            return true;
        }
    }
    false
}

/// Evaluates whether an add-on candidate matches the target YouTube Music track.
pub struct TrackMatcher;

impl TrackMatcher {
    pub fn evaluate(
        target: &Track,
        candidate: &AddonTrack,
        config: &MatchConfig,
    ) -> Option<MatchEvaluation> {
        let target_title = parse_title(&target.title);
        let cand_title = parse_title(&candidate.title);

        // Hard Gate 1: Core title must match.
        if !core_matches(&target_title, &cand_title) {
            return None;
        }

        // Hard Gate 2: Version markers (live/remix/acoustic/instrumental/etc.) must be identical both ways.
        if target_title.versions != cand_title.versions {
            return None;
        }

        // Compute duration difference in seconds (if both sides report duration).
        let duration_diff_secs = match (target.duration_ms, candidate.duration) {
            (Some(target_ms), Some(cand_secs)) if target_ms > 0 && cand_secs > 0.0 => {
                Some(((target_ms as f64 / 1000.0) - cand_secs).abs())
            }
            _ => None,
        };

        // Hard Gate 3: Artist check.
        let mut target_artists = if !target.artists.is_empty() {
            target
                .artists
                .iter()
                .flat_map(|a| split_artists(&a.name))
                .collect::<Vec<_>>()
        } else {
            split_artists(&target.artist)
        };
        target_artists.sort();
        target_artists.dedup();

        let cand_artists = split_artists(&candidate.artist);
        let artist_exact = !target_artists.is_empty()
            && !cand_artists.is_empty()
            && target_artists.iter().all(|a| cand_artists.contains(a))
            && cand_artists.iter().all(|a| target_artists.contains(a));
        let artist_shared = target_artists.iter().any(|ta| {
            cand_artists
                .iter()
                .any(|ca| ca == ta || (ta.len() > 3 && ca.contains(ta)) || (ca.len() > 3 && ta.contains(ca)))
        });

        let artist_score = if artist_exact {
            25
        } else if artist_shared {
            10
        } else {
            // Credits disagree exception: only allowed if !is_video and duration within ±2s.
            let within_two_secs = duration_diff_secs.is_some_and(|d| d <= 2.0);
            if !target.is_video && within_two_secs {
                -30
            } else {
                return None;
            }
        };

        // Hard Gate 4: Duration tolerance (strict ±4s default for auto-substitution).
        let duration_score = if let Some(diff) = duration_diff_secs {
            let effective_max = if target.is_video && artist_shared {
                config
                    .duration_tolerance_secs
                    .max(config.video_max_duration_diff_secs)
            } else {
                config
                    .duration_tolerance_secs
                    .min(config.hard_max_duration_diff_secs)
            };
            if diff > effective_max {
                return None;
            }
            if diff <= 3.0 {
                40
            } else if diff <= 30.0 {
                15
            } else {
                0
            }
        } else {
            0
        };

        // Hard Gate 2b: Reject sped-up / slowed / remix / nightcore / karaoke / instrumental
        // versions disguised only in the candidate's album title (common on Tidal/Qobuz singles).
        if !candidate.album.trim().is_empty() {
            let cand_album_parsed = parse_title(&candidate.album);
            let target_album_versions = target
                .album_name
                .as_deref()
                .map(|a| parse_title(a).versions)
                .unwrap_or_default();
            for v in &cand_album_parsed.versions {
                if !target_title.versions.contains(v) && !target_album_versions.contains(v) {
                    return None;
                }
            }
        }

        // Optional tie-breakers: album & context.
        let mut score = 100 + artist_score + duration_score;

        if let Some(target_album) = &target.album_name {
            let ta = clean_alnum_words(target_album).join(" ");
            let ca = clean_alnum_words(&candidate.album).join(" ");
            if !ta.is_empty() && ta == ca {
                score += 35;
            }
        }

        if !target_title.context.is_empty()
            && target_title
                .context
                .iter()
                .any(|c| cand_title.context.contains(c))
        {
            score += 20;
        }

        Some(MatchEvaluation { score })
    }

    /// Selects the highest-scoring matching candidate index and score.
    pub fn pick_best(
        target: &Track,
        candidates: &[AddonTrack],
        config: &MatchConfig,
    ) -> Option<(usize, i32)> {
        candidates
            .iter()
            .enumerate()
            .filter_map(|(idx, cand)| {
                Self::evaluate(target, cand, config).map(|eval| (idx, eval.score))
            })
            .max_by_key(|&(_, score)| score)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ArtistRef, QueueTier};

    fn make_target(title: &str, artist: &str, duration_ms: Option<u64>) -> Track {
        Track {
            video_id: "vid1".to_string(),
            title: title.to_string(),
            artist: artist.to_string(),
            artists: vec![ArtistRef {
                name: artist.to_string(),
                browse_id: None,
            }],
            album_id: None,
            album_name: Some("OK Computer".to_string()),
            duration_ms,
            thumbnail_url: None,
            is_video: false,
            is_explicit: None,
            queue_tier: QueueTier::Context,
            queue_entry_id: None,
            playback_source: None,
        }
    }

    fn make_candidate(title: &str, artist: &str, duration: Option<f64>) -> AddonTrack {
        AddonTrack {
            id: "tidal:1".to_string(),
            title: title.to_string(),
            artist: artist.to_string(),
            album: "OK Computer".to_string(),
            duration,
            artwork_url: None,
            album_artwork_url: None,
            format: "flac".to_string(),
            audio_quality: "LOSSLESS".to_string(),
            audio_mode: None,
            audio_modes: vec![],
            atmos: None,
            stream_url: None,
        }
    }

    #[test]
    fn test_title_normalization_and_version_veto() {
        let target = make_target("Let Down (2017 Remaster)", "Radiohead", Some(299_000));
        let studio = make_candidate("Let Down", "Radiohead", Some(299.0));
        let live = make_candidate("Let Down (Live)", "Radiohead", Some(299.0));
        let remix = make_candidate("Let Down - Club Remix", "Radiohead", Some(299.0));

        let cfg = MatchConfig::default();
        assert!(TrackMatcher::evaluate(&target, &studio, &cfg).is_some());
        assert!(TrackMatcher::evaluate(&target, &live, &cfg).is_none());
        assert!(TrackMatcher::evaluate(&target, &remix, &cfg).is_none());
    }

    #[test]
    fn test_duration_tolerance_4_seconds() {
        let target = make_target("Let Down", "Radiohead", Some(299_000));
        let ok_cand = make_candidate("Let Down", "Radiohead", Some(302.5));
        let bad_cand = make_candidate("Let Down", "Radiohead", Some(305.0));

        let cfg = MatchConfig::default();
        assert!(TrackMatcher::evaluate(&target, &ok_cand, &cfg).is_some());
        assert!(TrackMatcher::evaluate(&target, &bad_cand, &cfg).is_none());
    }

    #[test]
    fn test_build_queries_strips_packaging_keeps_version() {
        let q = build_queries("Let Down (Official Audio) (Acoustic)", "Radiohead - Topic");
        assert_eq!(q[0], "let down acoustic radiohead");
        assert_eq!(q[1], "let down acoustic");
    }
}
