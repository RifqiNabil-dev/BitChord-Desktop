use crate::models::{LyricDocument, LyricLine, LyricSyllable, LyricSyncType};

const B64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Pure-Rust RFC 4648 Base64 encoder (used for InnerTube `get_transcript` protobuf params).
pub fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;

        out.push(B64_ALPHABET[((triple >> 18) & 0x3F) as usize] as char);
        out.push(B64_ALPHABET[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64_ALPHABET[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(B64_ALPHABET[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Pure-Rust RFC 4648 Base64 decoder (used for KuGou LRC responses).
pub fn base64_decode(input: &str) -> Option<Vec<u8>> {
    let mut vals = Vec::with_capacity(input.len());
    for b in input.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\r' | b'\n' | b' ' | b'\t' => continue,
            _ => return None,
        };
        vals.push(v);
    }

    let mut out = Vec::with_capacity((vals.len() * 3) / 4);
    for chunk in vals.chunks(4) {
        if chunk.len() < 2 {
            break;
        }
        out.push((chunk[0] << 2) | (chunk[1] >> 4));
        if chunk.len() > 2 {
            out.push((chunk[1] << 4) | (chunk[2] >> 2));
        }
        if chunk.len() > 3 {
            out.push((chunk[2] << 6) | chunk[3]);
        }
    }
    Some(out)
}

/// Validates standard 12-character ISRC (`[A-Z]{2}[A-Z0-9]{3}\d{7}`).
pub fn is_valid_isrc(candidate: &str) -> bool {
    let bytes = candidate.trim().as_bytes();
    if bytes.len() != 12 {
        return false;
    }
    bytes[0..2].iter().all(|b| b.is_ascii_uppercase())
        && bytes[2..5].iter().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        && bytes[5..12].iter().all(|b| b.is_ascii_digit())
}

/// Strips packaging tags (`[Official Video]`, `(feat. ...)`, `(Official Audio)`, etc.)
/// while preserving meaningful version markers (`Remix`, `Live`, `Acoustic`, `Instrumental`).
pub fn clean_track_title(title: &str) -> String {
    let mut s = title.trim().to_string();
    let keep_markers = [
        "remix",
        "live",
        "acoustic",
        "instrumental",
        "unplugged",
        "sped up",
        "slowed",
        "demo",
        "cover",
    ];
    let strip_markers = [
        "official video",
        "official music video",
        "official audio",
        "official lyric video",
        "lyric video",
        "lyrics",
        "music video",
        "visualizer",
        "audio",
        "hd",
        "4k",
        "hq",
        "feat.",
        "feat ",
        "ft.",
        "ft ",
        "featuring",
        "with ",
        "explicit",
        "clean",
    ];

    for (open, close) in [('(', ')'), ('[', ']')] {
        let mut out = String::with_capacity(s.len());
        let mut rest = s.as_str();
        while let Some(start) = rest.find(open) {
            out.push_str(&rest[..start]);
            let after_open = &rest[start + 1..];
            if let Some(end) = after_open.find(close) {
                let inner = &after_open[..end];
                let lower = inner.to_ascii_lowercase();
                let should_keep = keep_markers.iter().any(|m| lower.contains(m));
                let should_strip = !should_keep
                    && strip_markers.iter().any(|m| lower.contains(m));
                if !should_strip {
                    out.push(open);
                    out.push_str(inner);
                    out.push(close);
                }
                rest = &after_open[end + 1..];
            } else {
                out.push_str(&rest[start..]);
                rest = "";
                break;
            }
        }
        out.push_str(rest);
        s = out;
    }

    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Strips `" - Topic"` and extra whitespace from YouTube Music artist names.
pub fn clean_artist_name(artist: &str) -> String {
    let trimmed = artist.trim();
    let stripped = trimmed
        .strip_suffix(" - Topic")
        .or_else(|| trimmed.strip_suffix(" - topic"))
        .unwrap_or(trimmed);
    stripped.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Parses a timestamp expression used in LRC (`mm:ss.xx`, `mm:ss.xxx`, `mm:ss`) or TTML
/// (`HH:MM:SS.mmm`, `MM:SS.mmm`, `SS.mmm`, `12.34s`, `12340ms`) into milliseconds.
pub fn parse_timestamp_ms(raw: &str) -> Option<u64> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let lower = s.to_ascii_lowercase();
    if let Some(ms_str) = lower.strip_suffix("ms") {
        return ms_str
            .trim()
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .map(|v| v.max(0.0).round() as u64);
    }
    if let Some(sec_str) = lower.strip_suffix('s') {
        return sec_str
            .trim()
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .map(|v| (v.max(0.0) * 1000.0).round() as u64);
    }

    let parts: Vec<&str> = s.split(':').collect();
    match parts.len() {
        1 => {
            let secs = parts[0].replace(',', ".").parse::<f64>().ok()?;
            Some((secs.max(0.0) * 1000.0).round() as u64)
        }
        2 => {
            let mins = parts[0].trim().parse::<u64>().ok()?;
            let secs = parts[1].trim().replace(',', ".").parse::<f64>().ok()?;
            Some(mins * 60_000 + (secs.max(0.0) * 1000.0).round() as u64)
        }
        3 => {
            let hours = parts[0].trim().parse::<u64>().ok()?;
            let mins = parts[1].trim().parse::<u64>().ok()?;
            let secs = parts[2].trim().replace(',', ".").parse::<f64>().ok()?;
            Some(hours * 3_600_000 + mins * 60_000 + (secs.max(0.0) * 1000.0).round() as u64)
        }
        _ => None,
    }
}

/// Unescapes standard XML/HTML character entities.
pub fn unescape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';') {
            let entity = &after[..semi];
            let decoded = match entity {
                "amp" => Some("&".to_string()),
                "lt" => Some("<".to_string()),
                "gt" => Some(">".to_string()),
                "quot" => Some("\"".to_string()),
                "apos" => Some("'".to_string()),
                "nbsp" => Some(" ".to_string()),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                        .map(|c| c.to_string())
                }
                _ if entity.starts_with('#') => entity[1..]
                    .parse::<u32>()
                    .ok()
                    .and_then(char::from_u32)
                    .map(|c| c.to_string()),
                _ => None,
            };
            if let Some(ch) = decoded {
                out.push_str(&ch);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}

fn extract_xml_attr(tag: &str, attr_name: &str) -> Option<String> {
    let bytes = tag.as_bytes();
    let needle = attr_name.as_bytes();
    let mut i = 0;
    while i + needle.len() < bytes.len() {
        if &bytes[i..i + needle.len()] == needle {
            let prev_ok = i == 0
                || bytes[i - 1].is_ascii_whitespace()
                || bytes[i - 1] == b':'
                || bytes[i - 1] == b'<';
            let mut j = i + needle.len();
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if prev_ok && j < bytes.len() && bytes[j] == b'=' {
                j += 1;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                    let quote = bytes[j];
                    let val_start = j + 1;
                    if let Some(rel_end) = bytes[val_start..].iter().position(|&b| b == quote) {
                        return Some(unescape_xml(&tag[val_start..val_start + rel_end]));
                    }
                }
            }
        }
        i += 1;
    }
    None
}

fn strip_xml_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    unescape_xml(&out)
}

/// Parses Apple Music / `lrc.red` / `Bini` / `BetterLyrics` TTML XML into a `LyricDocument`.
///
/// Supports `<p begin="..." end="..." ttm:agent="...">`, nested word/syllable
/// `<span begin="..." end="...">` tags, and `ttm:role="x-bg"` backing vocal sections.
pub fn parse_ttml(xml: &str, provider: &str) -> Option<LyricDocument> {
    if !xml.contains("<p") {
        return None;
    }

    let mut lines: Vec<LyricLine> = Vec::new();
    let mut any_syllables = false;
    let mut cursor = 0usize;

    while let Some(rel_start) = xml[cursor..].find("<p") {
        let p_start = cursor + rel_start;
        let after_p = p_start + 2;
        if let Some(next_ch) = xml.as_bytes().get(after_p) {
            if !next_ch.is_ascii_whitespace() && *next_ch != b'>' && *next_ch != b'/' {
                cursor = after_p;
                continue;
            }
        }
        let Some(rel_open_end) = xml[p_start..].find('>') else {
            break;
        };
        let open_end = p_start + rel_open_end;
        let open_tag = &xml[p_start..=open_end];
        if open_tag.ends_with("/>") {
            cursor = open_end + 1;
            continue;
        }
        let Some(rel_close) = xml[open_end + 1..].find("</p>") else {
            break;
        };
        let inner = &xml[open_end + 1..open_end + 1 + rel_close];
        cursor = open_end + 1 + rel_close + 4;

        let p_begin = extract_xml_attr(open_tag, "begin").and_then(|v| parse_timestamp_ms(&v));
        let p_dur = extract_xml_attr(open_tag, "dur").and_then(|v| parse_timestamp_ms(&v));
        let p_end = extract_xml_attr(open_tag, "end")
            .and_then(|v| parse_timestamp_ms(&v))
            .or_else(|| p_begin.zip(p_dur).map(|(b, d)| b.saturating_add(d)));
        let agent = extract_xml_attr(open_tag, "ttm:agent")
            .or_else(|| extract_xml_attr(open_tag, "agent"));
        let p_is_backing = extract_xml_attr(open_tag, "ttm:role")
            .or_else(|| extract_xml_attr(open_tag, "role"))
            .is_some_and(|r| r.eq_ignore_ascii_case("x-bg"));

        let mut main_syllables: Vec<LyricSyllable> = Vec::new();
        let mut bg_syllables: Vec<LyricSyllable> = Vec::new();
        let mut main_text = String::new();
        let mut bg_text = String::new();

        parse_ttml_spans(
            inner,
            p_is_backing,
            &mut main_text,
            &mut main_syllables,
            &mut bg_text,
            &mut bg_syllables,
        );

        let cleaned_main = main_text.split_whitespace().collect::<Vec<_>>().join(" ");
        if let Some(last) = main_syllables.last_mut() {
            last.text = last.text.trim_end().to_string();
        }
        if !cleaned_main.is_empty() {
            fill_missing_ttml_syllable_ends(&mut main_syllables, p_end);
            if !main_syllables.is_empty() {
                any_syllables = true;
            }
            let start_ms = p_begin.or_else(|| main_syllables.first().map(|s| s.start_ms));
            let end_ms = p_end.or_else(|| main_syllables.last().map(|s| s.end_ms));
            lines.push(LyricLine {
                text: cleaned_main,
                start_ms,
                end_ms,
                syllables: main_syllables,
                is_backing: p_is_backing,
                agent: agent.clone(),
            });
        }

        let cleaned_bg = bg_text.split_whitespace().collect::<Vec<_>>().join(" ");
        if let Some(last) = bg_syllables.last_mut() {
            last.text = last.text.trim_end().to_string();
        }
        if !cleaned_bg.is_empty() {
            fill_missing_ttml_syllable_ends(&mut bg_syllables, p_end);
            if !bg_syllables.is_empty() {
                any_syllables = true;
            }
            let start_ms = bg_syllables.first().map(|s| s.start_ms).or(p_begin);
            let end_ms = bg_syllables.last().map(|s| s.end_ms).or(p_end);
            lines.push(LyricLine {
                text: cleaned_bg,
                start_ms,
                end_ms,
                syllables: bg_syllables,
                is_backing: true,
                agent,
            });
        }
    }

    if lines.is_empty() {
        return None;
    }

    let sync_type = if any_syllables {
        LyricSyncType::WordSynced
    } else if lines.iter().any(|l| l.start_ms.is_some()) {
        LyricSyncType::LineSynced
    } else {
        LyricSyncType::Plain
    };

    Some(LyricDocument {
        provider: provider.to_string(),
        sync_type,
        lines,
        raw_ttml: Some(xml.to_string()),
    })
}

fn append_inter_span_text(syllables: &mut [LyricSyllable], decoded: &str) {
    let Some(last) = syllables.last_mut() else {
        return;
    };
    if decoded.is_empty() {
        return;
    }

    let mut prev_ws = last.text.chars().last().is_some_and(char::is_whitespace);
    for ch in decoded.chars() {
        if ch.is_whitespace() {
            if !prev_ws {
                last.text.push(' ');
                prev_ws = true;
            }
        } else {
            last.text.push(ch);
            prev_ws = false;
        }
    }
}

fn parse_ttml_spans(
    inner: &str,
    in_backing: bool,
    main_text: &mut String,
    main_syllables: &mut Vec<LyricSyllable>,
    bg_text: &mut String,
    bg_syllables: &mut Vec<LyricSyllable>,
) {
    let mut idx = 0usize;
    while idx < inner.len() {
        if let Some(rel_lt) = inner[idx..].find('<') {
            let text_chunk = &inner[idx..idx + rel_lt];
            if !text_chunk.is_empty() {
                let decoded = unescape_xml(text_chunk);
                if in_backing {
                    bg_text.push_str(&decoded);
                    append_inter_span_text(bg_syllables, &decoded);
                } else {
                    main_text.push_str(&decoded);
                    append_inter_span_text(main_syllables, &decoded);
                }
            }
            let tag_start = idx + rel_lt;
            let Some(rel_gt) = inner[tag_start..].find('>') else {
                break;
            };
            let tag_end = tag_start + rel_gt;
            let tag = &inner[tag_start..=tag_end];

            if tag.starts_with("<span") && !tag.ends_with("/>") {
                // Find matching </span> accounting for nested spans.
                let content_start = tag_end + 1;
                let mut depth = 1usize;
                let mut scan = content_start;
                let mut close_pos = None;
                while scan < inner.len() {
                    let next_open = inner[scan..].find("<span");
                    let next_close = inner[scan..].find("</span>");
                    match (next_open, next_close) {
                        (Some(o), Some(c)) if o < c => {
                            depth += 1;
                            scan += o + 5;
                        }
                        (_, Some(c)) => {
                            depth -= 1;
                            if depth == 0 {
                                close_pos = Some(scan + c);
                                break;
                            }
                            scan += c + 7;
                        }
                        _ => break,
                    }
                }
                if let Some(cpos) = close_pos {
                    let span_inner = &inner[content_start..cpos];
                    let span_role = extract_xml_attr(tag, "ttm:role")
                        .or_else(|| extract_xml_attr(tag, "role"));
                    let is_bg_span = in_backing
                        || span_role
                            .as_deref()
                            .is_some_and(|r| r.eq_ignore_ascii_case("x-bg"));
                    let span_begin =
                        extract_xml_attr(tag, "begin").and_then(|v| parse_timestamp_ms(&v));
                    let span_dur =
                        extract_xml_attr(tag, "dur").and_then(|v| parse_timestamp_ms(&v));
                    let span_end = extract_xml_attr(tag, "end")
                        .and_then(|v| parse_timestamp_ms(&v))
                        .or_else(|| span_begin.zip(span_dur).map(|(b, d)| b.saturating_add(d)));

                    if span_inner.contains("<span") {
                        parse_ttml_spans(
                            span_inner,
                            is_bg_span,
                            main_text,
                            main_syllables,
                            bg_text,
                            bg_syllables,
                        );
                    } else {
                        let word = strip_xml_tags(span_inner);
                        if !word.is_empty() {
                            if is_bg_span {
                                bg_text.push_str(&word);
                                if let Some(s) = span_begin {
                                    bg_syllables.push(LyricSyllable {
                                        text: word,
                                        start_ms: s,
                                        end_ms: span_end.unwrap_or(s).max(s),
                                    });
                                }
                            } else {
                                main_text.push_str(&word);
                                if let Some(s) = span_begin {
                                    main_syllables.push(LyricSyllable {
                                        text: word,
                                        start_ms: s,
                                        end_ms: span_end.unwrap_or(s).max(s),
                                    });
                                }
                            }
                        }
                    }
                    idx = cpos + 7;
                    continue;
                }
            } else if tag.starts_with("<br") {
                if in_backing {
                    bg_text.push(' ');
                    append_inter_span_text(bg_syllables, " ");
                } else {
                    main_text.push(' ');
                    append_inter_span_text(main_syllables, " ");
                }
            }
            idx = tag_end + 1;
        } else {
            let decoded = unescape_xml(&inner[idx..]);
            if in_backing {
                bg_text.push_str(&decoded);
                append_inter_span_text(bg_syllables, &decoded);
            } else {
                main_text.push_str(&decoded);
                append_inter_span_text(main_syllables, &decoded);
            }
            break;
        }
    }
}

fn fill_missing_ttml_syllable_ends(syllables: &mut [LyricSyllable], line_end: Option<u64>) {
    for i in 0..syllables.len() {
        if syllables[i].end_ms <= syllables[i].start_ms {
            let inferred_end = syllables
                .get(i + 1)
                .map(|next| next.start_ms)
                .or(line_end)
                .unwrap_or(syllables[i].start_ms + 300);
            syllables[i].end_ms = inferred_end.max(syllables[i].start_ms);
        }
    }
}

fn parse_lrc_offset_tag(tag: &str) -> Option<i64> {
    let (key, raw_val) = tag.split_once(':')?;
    if !key.trim().eq_ignore_ascii_case("offset") {
        return None;
    }
    let cleaned = raw_val
        .trim()
        .trim_end_matches("ms")
        .trim_end_matches("MS")
        .trim();
    cleaned.parse::<i64>().ok()
}

/// Parses standard LRC (`[mm:ss.xx]line`) and Enhanced LRC (`<mm:ss.xx>word`) into a `LyricDocument`.
pub fn parse_lrc(input: &str, provider: &str) -> Option<LyricDocument> {
    // Pre-scan for `[offset:+/-ms]` so offset tags placed anywhere in the file (even at the bottom)
    // are consistently applied to all standard LRC lines and Enhanced LRC word timestamps.
    let mut offset_ms: i64 = 0;
    for raw_line in input.lines() {
        let mut rest = raw_line.trim();
        while rest.starts_with('[') {
            let Some(close) = rest.find(']') else {
                break;
            };
            if let Some(val) = parse_lrc_offset_tag(&rest[1..close]) {
                offset_ms = val;
            }
            rest = &rest[close + 1..];
        }
    }

    let mut entries: Vec<LyricLine> = Vec::new();
    let mut any_word_synced = false;

    for raw_line in input.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }

        // Filter KuGou instrumental notice (`纯音乐.*欣赏`).
        if trimmed.contains("纯音乐") && trimmed.contains("欣赏") {
            continue;
        }

        // Extract leading `[...]` tags.
        let mut rest = trimmed;
        let mut timestamps: Vec<u64> = Vec::new();
        let mut is_metadata_tag = false;

        while rest.starts_with('[') {
            let Some(close) = rest.find(']') else {
                break;
            };
            let tag = &rest[1..close];
            if let Some(val) = parse_lrc_offset_tag(tag) {
                offset_ms = val;
                is_metadata_tag = true;
            } else if let Some(ts) = parse_timestamp_ms(tag) {
                timestamps.push(ts);
            } else if tag.contains(':')
                && tag
                    .split(':')
                    .next()
                    .is_some_and(|k| k.chars().all(|c| c.is_ascii_alphabetic()))
            {
                is_metadata_tag = true;
            } else {
                break;
            }
            rest = &rest[close + 1..];
        }

        if timestamps.is_empty() {
            if is_metadata_tag {
                continue;
            }
            continue;
        }

        let body = rest.trim();
        if body.is_empty() {
            continue;
        }

        // Filter common KuGou/LRC credit lines at the very start.
        if is_credit_header_line(body) {
            continue;
        }

        let (plain_text, syllables) = parse_enhanced_lrc_words(body, offset_ms);
        if !syllables.is_empty() {
            any_word_synced = true;
        }
        let text = plain_text.trim().to_string();
        if text.is_empty() {
            continue;
        }

        for ts in timestamps {
            let adjusted = (ts as i64 - offset_ms).max(0) as u64;
            entries.push(LyricLine {
                text: text.clone(),
                start_ms: Some(adjusted),
                end_ms: syllables.last().map(|s| s.end_ms),
                syllables: syllables.clone(),
                is_backing: false,
                agent: None,
            });
        }
    }

    if entries.is_empty() {
        return None;
    }

    entries.sort_by_key(|l| l.start_ms.unwrap_or(u64::MAX));

    // Fill missing `end_ms` from the following line's `start_ms`.
    for i in 0..entries.len() {
        if entries[i].end_ms.is_none() {
            if let Some(next_start) = entries.get(i + 1).and_then(|n| n.start_ms) {
                entries[i].end_ms = Some(next_start);
            }
        }
        // Also fill the last syllable's end_ms if it equals start_ms and line has end_ms.
        let line_end = entries[i].end_ms;
        if let (Some(last), Some(le)) = (entries[i].syllables.last_mut(), line_end) {
            if last.end_ms <= last.start_ms && le > last.start_ms {
                last.end_ms = le;
            }
        }
    }

    Some(LyricDocument {
        provider: provider.to_string(),
        sync_type: if any_word_synced {
            LyricSyncType::WordSynced
        } else {
            LyricSyncType::LineSynced
        },
        lines: entries,
        raw_ttml: None,
    })
}

fn parse_enhanced_lrc_words(body: &str, offset_ms: i64) -> (String, Vec<LyricSyllable>) {
    if !body.contains('<') || !body.contains('>') {
        return (body.to_string(), Vec::new());
    }

    let mut plain = String::with_capacity(body.len());
    let mut raw_tokens: Vec<(u64, String)> = Vec::new();
    let mut rest = body;

    while let Some(open) = rest.find('<') {
        let prefix = &rest[..open];
        if !prefix.is_empty() {
            if let Some(last) = raw_tokens.last_mut() {
                last.1.push_str(prefix);
            }
            plain.push_str(prefix);
        }
        let after_open = &rest[open + 1..];
        let Some(close) = after_open.find('>') else {
            plain.push_str(&rest[open..]);
            break;
        };
        let tag = &after_open[..close];
        if let Some(ts) = parse_timestamp_ms(tag) {
            let adjusted = (ts as i64 - offset_ms).max(0) as u64;
            raw_tokens.push((adjusted, String::new()));
        } else {
            plain.push('<');
            plain.push_str(tag);
            plain.push('>');
        }
        rest = &after_open[close + 1..];
    }

    if !rest.is_empty() {
        if let Some(last) = raw_tokens.last_mut() {
            last.1.push_str(rest);
        }
        plain.push_str(rest);
    }

    if raw_tokens.is_empty() {
        return (body.to_string(), Vec::new());
    }

    let mut syllables: Vec<LyricSyllable> = Vec::with_capacity(raw_tokens.len());
    for i in 0..raw_tokens.len() {
        let (start_ms, ref text) = raw_tokens[i];
        if text.trim().is_empty() {
            if !text.is_empty() {
                if let Some(last) = syllables.last_mut() {
                    if !last.text.chars().last().is_some_and(char::is_whitespace) {
                        last.text.push(' ');
                    }
                }
            }
            continue;
        }
        let end_ms = raw_tokens
            .get(i + 1)
            .map(|(next_start, _)| (*next_start).max(start_ms))
            .unwrap_or(start_ms + 400);
        syllables.push(LyricSyllable {
            text: text.clone(),
            start_ms,
            end_ms,
        });
    }

    if let Some(last) = syllables.last_mut() {
        last.text = last.text.trim_end().to_string();
    }

    (plain, syllables)
}

fn is_credit_header_line(line: &str) -> bool {
    let prefixes = [
        "作词：", "作曲：", "编曲：", "制作人：", "混音：", "母带：",
        "词：", "曲：", "Ti:", "Ar:", "Al:", "By:",
    ];
    prefixes.iter().any(|p| line.starts_with(p))
}

/// If `line` starts with `<digits> Contributor(s)`, returns the text following the first
/// `Lyrics` marker (possibly empty); `None` if the line is not a Genius contributor header.
fn genius_contributor_header_remainder(line: &str) -> Option<&str> {
    let t = line.trim_start();
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let rest = t[digits..].trim_start();
    if !rest.to_ascii_lowercase().starts_with("contributor") {
        return None;
    }
    match rest.find("Lyrics") {
        Some(i) => Some(&rest[i + "Lyrics".len()..]),
        None => Some(""),
    }
}

/// Strips trailing Genius `"Embed"` / `"<digits>Embed"` footer noise from scraped lyrics.
fn strip_genius_embed_footer(text: &str) -> String {
    let trimmed = text.trim_end();
    let Some(before_embed) = trimmed.strip_suffix("Embed") else {
        return text.to_string();
    };
    before_embed
        .trim_end_matches(|c: char| c.is_ascii_digit())
        .trim_end()
        .to_string()
}

/// Strips Genius page header noise (`"N Contributors ... Lyrics"`, translation lists and
/// `"... Read More"` descriptions) and trailing `"Embed"` / `"<digits>Embed"` footers.
pub fn strip_genius_header(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    // Only inspect the first few non-empty lines so real lyrics are never cut.
    let mut seen = 0usize;
    let mut without_header: Option<String> = None;
    for (idx, line) in lines.iter().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        seen += 1;
        if seen > 8 {
            break;
        }
        if let Some(rem) = genius_contributor_header_remainder(line) {
            let mut kept: Vec<&str> = Vec::new();
            let rem = rem.trim();
            // Description blurb ending in "Read More" precedes the lyrics.
            let mut tail_start = idx + 1;
            if !rem.is_empty() && !rem.ends_with("Read More") {
                kept.push(rem);
            }
            if !rem.ends_with("Read More") {
                if let Some(pos) = lines[tail_start..]
                    .iter()
                    .take(6)
                    .position(|l| l.trim_end().ends_with("Read More"))
                {
                    tail_start += pos + 1;
                }
            }
            kept.extend(lines[tail_start..].iter().copied());
            without_header = Some(kept.join("\n"));
            break;
        }
    }
    match without_header {
        Some(cleaned) => strip_genius_embed_footer(&cleaned),
        None => strip_genius_embed_footer(text),
    }
}

/// Converts plain-text lyrics (e.g. Genius or YouTube Music description) into a `LyricDocument`.
pub fn parse_plain_lyrics(text: &str, provider: &str) -> Option<LyricDocument> {
    let lines: Vec<LyricLine> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| LyricLine {
            text: l.to_string(),
            start_ms: None,
            end_ms: None,
            syllables: Vec::new(),
            is_backing: false,
            agent: None,
        })
        .collect();

    if lines.is_empty() {
        return None;
    }

    Some(LyricDocument {
        provider: provider.to_string(),
        sync_type: LyricSyncType::Plain,
        lines,
        raw_ttml: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_strip_genius_header_variants() {
        let a = "1 ContributorDumes (feat. Wawes) Lyrics\n[Intro]\nHallo Welt";
        assert_eq!(strip_genius_header(a), "[Intro]\nHallo Welt");
        let b = "12 Contributors\nTranslationsEnglish\nDumes Lyrics\n[Verse]\nzeile";
        // No inline "Lyrics" on contributor line: header line is dropped only.
        assert!(strip_genius_header(b).ends_with("[Verse]\nzeile"));
        let c = "3 ContributorsSong Lyrics\nA blurb about it… Read More\n[Verse 1]\nline one";
        assert_eq!(strip_genius_header(c), "[Verse 1]\nline one");
        let d = "No header here\nline two";
        assert_eq!(strip_genius_header(d), d);
    }

    #[test]
    fn test_strip_genius_embed_footer_variants() {
        assert_eq!(
            strip_genius_header("1 ContributorDumes Lyrics\n[Verse 1]\nHallo Welt12Embed"),
            "[Verse 1]\nHallo Welt"
        );
        assert_eq!(
            strip_genius_header("Line one\nLine two\n42Embed\n"),
            "Line one\nLine two"
        );
        assert_eq!(
            strip_genius_header("Line one\nLine twoEmbed"),
            "Line one\nLine two"
        );
        assert_eq!(
            strip_genius_header("Line one\nDon't embed this"),
            "Line one\nDon't embed this"
        );
    }

    #[test]
    fn test_base64_roundtrip() {
        let raw = b"BitChord-Lyrics-Test-12345";
        let encoded = base64_encode(raw);
        let decoded = base64_decode(&encoded).unwrap();
        assert_eq!(decoded, raw);
    }

    #[test]
    fn test_clean_title_and_artist() {
        assert_eq!(
            clean_track_title("Blinding Lights (Official Audio) [4K]"),
            "Blinding Lights"
        );
        assert_eq!(
            clean_track_title("Blinding Lights (Acoustic) [Official Video]"),
            "Blinding Lights (Acoustic)"
        );
        assert_eq!(clean_artist_name("The Weeknd - Topic"), "The Weeknd");
        assert!(is_valid_isrc("USUG11904206"));
        assert!(!is_valid_isrc("INVALID"));
    }

    #[test]
    fn test_parse_standard_and_enhanced_lrc() {
        let lrc = r#"
[ti:Test Song]
[ar:Test Artist]
[00:12.50]Hello world
[00:16.00]Second line
"#;
        let doc = parse_lrc(lrc, "lrclib").unwrap();
        assert_eq!(doc.sync_type, LyricSyncType::LineSynced);
        assert_eq!(doc.lines.len(), 2);
        assert_eq!(doc.lines[0].start_ms, Some(12_500));
        assert_eq!(doc.lines[0].end_ms, Some(16_000));
        assert_eq!(doc.lines[0].text, "Hello world");

        let enhanced = "[00:05.00]<00:05.00>One <00:05.50>two <00:06.10>three";
        let edoc = parse_lrc(enhanced, "unison").unwrap();
        assert_eq!(edoc.sync_type, LyricSyncType::WordSynced);
        assert_eq!(edoc.lines[0].syllables.len(), 3);
        assert_eq!(edoc.lines[0].syllables[0].start_ms, 5_000);
        assert_eq!(edoc.lines[0].syllables[0].end_ms, 5_500);
        assert_eq!(edoc.lines[0].syllables[1].text, "two ");
    }

    #[test]
    fn test_parse_apple_ttml_word_synced_and_backing_vocals() {
        let ttml = r#"
<tt xmlns="http://www.w3.org/ns/ttml" xmlns:ttm="http://www.w3.org/ns/ttml#metadata">
  <body>
    <div>
      <p begin="00:10.000" end="00:13.500" ttm:agent="v1">
        <span begin="00:10.000" end="00:10.800">Hello </span>
        <span begin="00:10.800" end="00:12.000">world &amp; stars</span>
        <span ttm:role="x-bg"><span begin="00:12.100" end="00:13.400">(yeah yeah)</span></span>
      </p>
    </div>
  </body>
</tt>
"#;
        let doc = parse_ttml(ttml, "lrc_red").unwrap();
        assert_eq!(doc.sync_type, LyricSyncType::WordSynced);
        assert_eq!(doc.lines.len(), 2);
        assert_eq!(doc.lines[0].text, "Hello world & stars");
        assert!(!doc.lines[0].is_backing);
        assert_eq!(doc.lines[0].agent.as_deref(), Some("v1"));
        assert_eq!(doc.lines[0].syllables.len(), 2);
        assert_eq!(doc.lines[1].text, "(yeah yeah)");
        assert!(doc.lines[1].is_backing);
        assert_eq!(doc.lines[1].syllables.len(), 1);
    }

    #[test]
    fn test_lrc_offset_positive_negative_and_enhanced_words() {
        // Positive offset (+500ms) shifts timestamps earlier by 500ms.
        let lrc_pos = r#"
[OFFSET:+500]
[00:10.00]First line
[00:14.50]<00:14.50>Word <00:15.20>two
"#;
        let doc_pos = parse_lrc(lrc_pos, "lrclib").unwrap();
        assert_eq!(doc_pos.sync_type, LyricSyncType::WordSynced);
        assert_eq!(doc_pos.lines[0].start_ms, Some(9_500));
        assert_eq!(doc_pos.lines[1].start_ms, Some(14_000));
        assert_eq!(doc_pos.lines[1].syllables[0].start_ms, 14_000);
        assert_eq!(doc_pos.lines[1].syllables[1].start_ms, 14_700);

        // Negative offset (-750ms) placed at the bottom of the file shifts timestamps later by 750ms.
        let lrc_neg = r#"
[00:05.00]Line one
[00:08.00]<00:08.00>Alpha <00:08.60>Beta
[offset:-750ms]
"#;
        let doc_neg = parse_lrc(lrc_neg, "kugou").unwrap();
        assert_eq!(doc_neg.lines[0].start_ms, Some(5_750));
        assert_eq!(doc_neg.lines[1].start_ms, Some(8_750));
        assert_eq!(doc_neg.lines[1].syllables[0].start_ms, 8_750);
        assert_eq!(doc_neg.lines[1].syllables[1].start_ms, 9_350);
    }

    #[test]
    fn test_parse_apple_ttml_millisecond_begin_and_dur() {
        let ttml = r#"
<tt xmlns="http://www.w3.org/ns/ttml">
  <body dur="200000ms">
    <div>
      <p begin="12340ms" dur="2200ms">
        <span begin="12340ms" end="13100ms">Hello </span>
        <span begin="13100ms" dur="650ms">world</span>
      </p>
    </div>
  </body>
</tt>
"#;
        let doc = parse_ttml(ttml, "lrc_red").unwrap();
        assert_eq!(doc.sync_type, LyricSyncType::WordSynced);
        assert_eq!(doc.lines.len(), 1);
        assert_eq!(doc.lines[0].start_ms, Some(12_340));
        assert_eq!(doc.lines[0].end_ms, Some(14_540));
        assert_eq!(doc.lines[0].syllables.len(), 2);
        assert_eq!(doc.lines[0].syllables[0].start_ms, 12_340);
        assert_eq!(doc.lines[0].syllables[0].end_ms, 13_100);
        assert_eq!(doc.lines[0].syllables[1].start_ms, 13_100);
        assert_eq!(doc.lines[0].syllables[1].end_ms, 13_750);
    }

    #[test]
    fn test_parse_ttml_preserves_inter_span_spaces_and_adjacent_contractions() {
        let ttml = r#"
<tt xmlns="http://www.w3.org/ns/ttml" xmlns:ttm="http://www.w3.org/ns/ttml#metadata">
  <body>
    <div>
      <p begin="00:01.000" end="00:03.500" ttm:agent="v2">
        <span begin="00:01.000" end="00:01.300">But</span> <span begin="00:01.300" end="00:01.600">you</span> <span begin="00:01.600" end="00:02.000">been</span> <span begin="00:02.000" end="00:02.400">could</span><span begin="00:02.400" end="00:02.800">'ve</span>
      </p>
      <p begin="00:04.000" end="00:06.000">
        <span begin="00:04.000" end="00:04.500">Line</span><br/><span begin="00:04.600" end="00:05.000">break</span>
        <span ttm:role="x-bg"><span begin="00:05.100" end="00:05.400">(oh</span> <span begin="00:05.400" end="00:05.800">yeah)</span> </span>
      </p>
    </div>
  </body>
</tt>
"#;
        let doc = parse_ttml(ttml, "lrc_red").unwrap();
        assert_eq!(doc.sync_type, LyricSyncType::WordSynced);
        assert_eq!(doc.lines.len(), 3);

        let line0 = &doc.lines[0];
        let syl_texts: Vec<&str> = line0.syllables.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(syl_texts, vec!["But ", "you ", "been ", "could", "'ve"]);
        let reconstructed: String = line0.syllables.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(reconstructed, "But you been could've");
        assert_eq!(line0.text, "But you been could've");

        let line1 = &doc.lines[1];
        let br_texts: Vec<&str> = line1.syllables.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(br_texts, vec!["Line ", "break"]);

        let bg_line = &doc.lines[2];
        assert!(bg_line.is_backing);
        let bg_texts: Vec<&str> = bg_line.syllables.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(bg_texts, vec!["(oh ", "yeah)"]);
    }

    #[test]
    fn test_parse_ttml_preserves_inter_span_punctuation() {
        let ttml = r#"
<tt xmlns="http://www.w3.org/ns/ttml">
  <body>
    <div>
      <p begin="00:10.000" end="00:12.000">
        <span begin="00:10.000" end="00:10.500">touch</span>, <span begin="00:10.600" end="00:11.200">touch</span>
      </p>
    </div>
  </body>
</tt>
"#;
        let doc = parse_ttml(ttml, "lrc_red").unwrap();
        assert_eq!(doc.lines.len(), 1);
        let syl_texts: Vec<&str> = doc.lines[0]
            .syllables
            .iter()
            .map(|s| s.text.as_str())
            .collect();
        assert_eq!(syl_texts, vec!["touch, ", "touch"]);
        let reconstructed: String = doc.lines[0]
            .syllables
            .iter()
            .map(|s| s.text.as_str())
            .collect();
        assert_eq!(reconstructed, "touch, touch");
    }

    #[test]
    fn test_parse_enhanced_lrc_preserves_timestamped_whitespace_token() {
        let enhanced = "[00:05.00]<00:05.00>But<00:05.20> <00:05.30>you<00:05.80> ";
        let doc = parse_lrc(enhanced, "unison").unwrap();
        assert_eq!(doc.sync_type, LyricSyncType::WordSynced);
        assert_eq!(doc.lines.len(), 1);
        let syl_texts: Vec<&str> = doc.lines[0]
            .syllables
            .iter()
            .map(|s| s.text.as_str())
            .collect();
        assert_eq!(syl_texts, vec!["But ", "you"]);
        assert_eq!(doc.lines[0].syllables[0].start_ms, 5_000);
        assert_eq!(doc.lines[0].syllables[0].end_ms, 5_200);
        assert_eq!(doc.lines[0].syllables[1].start_ms, 5_300);
        assert_eq!(doc.lines[0].syllables[1].end_ms, 5_800);
    }
}
