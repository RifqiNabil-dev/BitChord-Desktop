use std::fs::File;
use std::io::{Cursor, Read};
use std::path::Path;

use symphonia::core::codecs::CODEC_TYPE_NULL;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::{MetadataOptions, MetadataRevision, StandardTagKey, StandardVisualKey};
use symphonia::core::probe::Hint;

use crate::audio::decoder::classify_codec;

/// Extracted audio tag metadata and technical telemetry for a local or network file.
#[derive(Debug, Clone, Default)]
pub struct ExtractedMetadata {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub track_number: Option<u32>,
    pub duration_ms: Option<u64>,
    pub codec: Option<String>,
    pub sample_rate_hz: Option<u32>,
    pub bit_depth: Option<u8>,
    pub channels: Option<u8>,
    pub bitrate_kbps: Option<u32>,
    pub artwork_data_url: Option<String>,
}

/// Standard RFC 4648 Base64 encoder (pure Rust, zero extra dependencies).
pub fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut chunks = input.chunks_exact(3);
    for chunk in &mut chunks {
        let n = ((chunk[0] as u32) << 16) | ((chunk[1] as u32) << 8) | (chunk[2] as u32);
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        out.push(TABLE[(n & 0x3F) as usize] as char);
    }
    let rem = chunks.remainder();
    if rem.len() == 1 {
        let n = (rem[0] as u32) << 16;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push('=');
        out.push('=');
    } else if rem.len() == 2 {
        let n = ((rem[0] as u32) << 16) | ((rem[1] as u32) << 8);
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        out.push('=');
    }
    out
}

/// Standard RFC 4648 Base64 decoder (ignores ASCII whitespace).
pub fn base64_decode(input: &str) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }

    let cleaned: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if cleaned.len() % 4 != 0 {
        return None;
    }

    let mut out = Vec::with_capacity((cleaned.len() / 4) * 3);
    for chunk in cleaned.chunks_exact(4) {
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        out.push((a << 2) | (b >> 4));
        if chunk[2] != b'=' {
            let c = val(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if chunk[3] != b'=' {
                let d = val(chunk[3])?;
                out.push((c << 6) | d);
            }
        }
    }
    Some(out)
}

/// Derives a clean fallback title from a filename (stripping extension and leading track numbers).
pub fn fallback_title_from_filename(filename: &str) -> String {
    let stem = Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(filename)
        .trim();
    if stem.is_empty() {
        return "Untitled Track".to_string();
    }
    stem.to_string()
}

/// Parses a track number tag such as `"3"`, `"03/12"`, or `"3 of 10"`.
fn parse_track_number(raw: &str) -> Option<u32> {
    let trimmed = raw.trim();
    let head = trimmed
        .split(['/', ' ', '-'])
        .next()
        .unwrap_or(trimmed)
        .trim();
    head.parse::<u32>().ok().filter(|&n| n > 0)
}

/// Compacts embedded cover artwork into a lightweight data URL (`<= 320px` JPEG when large)
/// so SQLite and WebView2 stay well within the `<80 MB RAM` target.
fn encode_artwork_data_url(data: &[u8], media_type: &str) -> Option<String> {
    if data.is_empty() {
        return None;
    }

    // If image is large (> 96 KiB), downscale to 320x320 JPEG for fast UI rendering.
    if data.len() > 96 * 1024 {
        if let Ok(img) = image::load_from_memory(data) {
            let thumb = img.thumbnail(320, 320);
            let mut buf = Cursor::new(Vec::new());
            if thumb
                .write_to(&mut buf, image::ImageFormat::Jpeg)
                .is_ok()
            {
                let encoded = base64_encode(&buf.into_inner());
                return Some(format!("data:image/jpeg;base64,{encoded}"));
            }
        }
    }

    let mime = match media_type.trim().to_ascii_lowercase().as_str() {
        "image/png" => "image/png",
        "image/webp" => "image/webp",
        "image/jpeg" | "image/jpg" => "image/jpeg",
        _ => {
            if data.starts_with(&[0x89, b'P', b'N', b'G']) {
                "image/png"
            } else if data.starts_with(b"RIFF") && data.len() > 12 && &data[8..12] == b"WEBP" {
                "image/webp"
            } else {
                "image/jpeg"
            }
        }
    };
    let encoded = base64_encode(data);
    Some(format!("data:{mime};base64,{encoded}"))
}

fn apply_revision(meta: &mut ExtractedMetadata, rev: &MetadataRevision) {
    let mut album_artist: Option<String> = None;

    for tag in rev.tags() {
        let val = tag.value.to_string();
        let trimmed = val.trim();
        if trimmed.is_empty() {
            continue;
        }
        match tag.std_key {
            Some(StandardTagKey::TrackTitle) => {
                if meta.title.is_empty() {
                    meta.title = trimmed.to_string();
                }
            }
            Some(StandardTagKey::Artist) => {
                if meta.artist.is_empty() {
                    meta.artist = trimmed.to_string();
                }
            }
            Some(StandardTagKey::AlbumArtist) => {
                if album_artist.is_none() {
                    album_artist = Some(trimmed.to_string());
                }
            }
            Some(StandardTagKey::Album) => {
                if meta.album.is_none() {
                    meta.album = Some(trimmed.to_string());
                }
            }
            Some(StandardTagKey::TrackNumber) => {
                if meta.track_number.is_none() {
                    meta.track_number = parse_track_number(trimmed);
                }
            }
            _ => {
                let key = tag.key.trim().to_ascii_uppercase();
                match key.as_str() {
                    "TITLE" | "TIT2" | "©NAM" if meta.title.is_empty() => {
                        meta.title = trimmed.to_string();
                    }
                    "ARTIST" | "TPE1" | "©ART" if meta.artist.is_empty() => {
                        meta.artist = trimmed.to_string();
                    }
                    "ALBUMARTIST" | "TPE2" | "AART" if album_artist.is_none() => {
                        album_artist = Some(trimmed.to_string());
                    }
                    "ALBUM" | "TALB" | "©ALB" if meta.album.is_none() => {
                        meta.album = Some(trimmed.to_string());
                    }
                    "TRACKNUMBER" | "TRCK" | "TRKN" if meta.track_number.is_none() => {
                        meta.track_number = parse_track_number(trimmed);
                    }
                    _ => {}
                }
            }
        }
    }

    if meta.artist.is_empty() {
        if let Some(aa) = album_artist {
            meta.artist = aa;
        }
    }

    if meta.artwork_data_url.is_none() && !rev.visuals().is_empty() {
        let preferred = rev
            .visuals()
            .iter()
            .find(|v| v.usage == Some(StandardVisualKey::FrontCover))
            .or_else(|| rev.visuals().first());
        if let Some(vis) = preferred {
            meta.artwork_data_url = encode_artwork_data_url(&vis.data, &vis.media_type);
        }
    }
}

/// Extracts metadata from any `MediaSource` via Symphonia probe, with fallback to filename.
fn probe_with_symphonia(
    media_source: Box<dyn MediaSource>,
    extension: Option<&str>,
    fallback_filename: &str,
    total_file_size: Option<u64>,
) -> Option<ExtractedMetadata> {
    let byte_len = total_file_size.or_else(|| media_source.byte_len());
    let mss = MediaSourceStream::new(media_source, Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = extension {
        hint.with_extension(ext);
    }

    let mut probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .ok()?;

    let mut meta = ExtractedMetadata::default();

    // Read container-level tags first (e.g. ID3v2), then format-level tags (Vorbis, FLAC, MP4 ilst).
    if let Some(mut container_meta) = probed.metadata.get() {
        if let Some(rev) = container_meta.skip_to_latest() {
            apply_revision(&mut meta, rev);
        }
    }
    if let Some(rev) = probed.format.metadata().current() {
        apply_revision(&mut meta, rev);
    }

    if let Some(track) = probed
        .format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
    {
        let params = &track.codec_params;
        let (codec_name, _) = classify_codec(params.codec);
        meta.codec = if codec_name != "UNKNOWN" {
            Some(codec_name.to_string())
        } else {
            extension.map(|e| e.to_ascii_uppercase())
        };
        meta.sample_rate_hz = params.sample_rate;
        meta.bit_depth = params
            .bits_per_sample
            .or(params.bits_per_coded_sample)
            .and_then(|b| u8::try_from(b).ok())
            .filter(|&b| b > 0);
        meta.channels = params
            .channels
            .map(|c| c.count() as u8)
            .filter(|&c| c > 0);

        let duration_secs = match (params.n_frames, params.time_base, params.sample_rate) {
            (Some(frames), Some(tb), _) if frames > 0 => {
                let t = tb.calc_time(frames);
                Some(t.seconds as f64 + t.frac)
            }
            (Some(frames), None, Some(sr)) if frames > 0 && sr > 0 => {
                Some(frames as f64 / sr as f64)
            }
            _ => None,
        };
        if let Some(secs) = duration_secs {
            if secs.is_finite() && secs >= 0.0 {
                meta.duration_ms = Some((secs * 1000.0).round() as u64);
                if let Some(bytes) = byte_len {
                    if secs > 0.1 {
                        meta.bitrate_kbps =
                            Some(((bytes as f64 * 8.0) / secs / 1000.0).round() as u32);
                    }
                }
            }
        }
    }

    finalize_fallbacks(&mut meta, extension, fallback_filename);
    Some(meta)
}

/// Pure-Rust RIFF/WAVE header & `LIST`/`INFO` tag parser for `.wav` files.
pub fn parse_wav_metadata(
    bytes: &[u8],
    fallback_filename: &str,
    total_file_size: Option<u64>,
) -> Option<ExtractedMetadata> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }

    let mut meta = ExtractedMetadata {
        codec: Some("WAV".to_string()),
        ..Default::default()
    };

    let mut offset = 12usize;
    let mut byte_rate: Option<u32> = None;
    let mut data_size: Option<u64> = None;

    while offset + 8 <= bytes.len() {
        let chunk_id = &bytes[offset..offset + 4];
        let chunk_len = u32::from_le_bytes([
            bytes[offset + 4],
            bytes[offset + 5],
            bytes[offset + 6],
            bytes[offset + 7],
        ]) as usize;
        let payload_start = offset + 8;
        let payload_end = payload_start.saturating_add(chunk_len).min(bytes.len());

        if chunk_id == b"fmt " && payload_end >= payload_start + 16 {
            let p = &bytes[payload_start..payload_end];
            let channels = u16::from_le_bytes([p[2], p[3]]);
            let sample_rate = u32::from_le_bytes([p[4], p[5], p[6], p[7]]);
            let br = u32::from_le_bytes([p[8], p[9], p[10], p[11]]);
            let bps = u16::from_le_bytes([p[14], p[15]]);
            if channels > 0 {
                meta.channels = u8::try_from(channels).ok();
            }
            if sample_rate > 0 {
                meta.sample_rate_hz = Some(sample_rate);
            }
            if bps > 0 {
                meta.bit_depth = u8::try_from(bps).ok();
            }
            if br > 0 {
                byte_rate = Some(br);
                meta.bitrate_kbps = Some((br * 8) / 1000);
            }
        } else if chunk_id == b"data" {
            data_size = Some(chunk_len as u64);
        } else if chunk_id == b"LIST"
            && payload_end >= payload_start + 4
            && &bytes[payload_start..payload_start + 4] == b"INFO"
        {
            let mut sub = payload_start + 4;
            while sub + 8 <= payload_end {
                let id = &bytes[sub..sub + 4];
                let slen = u32::from_le_bytes([
                    bytes[sub + 4],
                    bytes[sub + 5],
                    bytes[sub + 6],
                    bytes[sub + 7],
                ]) as usize;
                let sstart = sub + 8;
                let send = sstart.saturating_add(slen).min(payload_end);
                let text = String::from_utf8_lossy(&bytes[sstart..send])
                    .trim_matches(|c: char| c == '\0' || c.is_whitespace())
                    .to_string();
                if !text.is_empty() {
                    match id {
                        b"INAM" if meta.title.is_empty() => meta.title = text,
                        b"IART" if meta.artist.is_empty() => meta.artist = text,
                        b"IPRD" if meta.album.is_none() => meta.album = Some(text),
                        b"ITRK" | b"TRCK" if meta.track_number.is_none() => {
                            meta.track_number = parse_track_number(&text);
                        }
                        _ => {}
                    }
                }
                sub = sstart.saturating_add(slen + (slen & 1));
            }
        }

        let advance = chunk_len.saturating_add(chunk_len & 1);
        offset = match payload_start.checked_add(advance) {
            Some(next) if next > offset => next,
            _ => break,
        };
    }

    if let Some(br) = byte_rate.filter(|&b| b > 0) {
        let effective_data = data_size.or_else(|| total_file_size.map(|s| s.saturating_sub(44)));
        if let Some(ds) = effective_data {
            let secs = ds as f64 / br as f64;
            if secs.is_finite() && secs >= 0.0 {
                meta.duration_ms = Some((secs * 1000.0).round() as u64);
            }
        }
    }

    finalize_fallbacks(&mut meta, Some("wav"), fallback_filename);
    Some(meta)
}

fn finalize_fallbacks(
    meta: &mut ExtractedMetadata,
    extension: Option<&str>,
    fallback_filename: &str,
) {
    if meta.title.trim().is_empty() {
        meta.title = fallback_title_from_filename(fallback_filename);
    }
    if meta.artist.trim().is_empty() {
        meta.artist = "Unknown Artist".to_string();
    }
    if meta.codec.is_none() {
        meta.codec = extension.map(|e| e.to_ascii_uppercase());
    }
}

/// Extracts metadata from a local or SMB filesystem audio file.
pub fn extract_metadata_from_file(path: &Path) -> ExtractedMetadata {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());
    let filename = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Untitled Track");
    let file_size = std::fs::metadata(path).ok().map(|m| m.len());

    if ext.as_deref() == Some("wav") {
        if let Ok(mut f) = File::open(path) {
            // Read up to 256 KiB of header/LIST-INFO chunks (or whole file if smaller).
            let mut buf = vec![0u8; 256 * 1024];
            if let Ok(n) = f.read(&mut buf) {
                buf.truncate(n);
                if let Some(meta) = parse_wav_metadata(&buf, filename, file_size) {
                    return meta;
                }
            }
        }
    }

    if let Ok(file) = File::open(path) {
        if let Some(meta) =
            probe_with_symphonia(Box::new(file), ext.as_deref(), filename, file_size)
        {
            return meta;
        }
    }

    let mut fallback = ExtractedMetadata::default();
    finalize_fallbacks(&mut fallback, ext.as_deref(), filename);
    fallback
}

/// Extracts metadata from an in-memory buffer (used for WebDAV partial-range probing and tests).
pub fn extract_metadata_from_bytes(
    bytes: &[u8],
    extension: Option<&str>,
    fallback_filename: &str,
    total_file_size: Option<u64>,
) -> ExtractedMetadata {
    let ext_lower = extension.map(|s| s.to_ascii_lowercase());
    if ext_lower.as_deref() == Some("wav") {
        if let Some(meta) = parse_wav_metadata(bytes, fallback_filename, total_file_size) {
            return meta;
        }
    }

    if let Some(meta) = probe_with_symphonia(
        Box::new(Cursor::new(bytes.to_vec())),
        ext_lower.as_deref(),
        fallback_filename,
        total_file_size,
    ) {
        return meta;
    }

    let mut fallback = ExtractedMetadata::default();
    finalize_fallbacks(&mut fallback, ext_lower.as_deref(), fallback_filename);
    fallback
}
