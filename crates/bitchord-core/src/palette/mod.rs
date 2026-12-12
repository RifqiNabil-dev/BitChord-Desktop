use std::f32::consts::PI;
use std::io::Cursor;
use std::sync::Arc;
use std::time::Duration;

use color_thief::{get_palette, ColorFormat};
use reqwest::header::LOCATION;
use reqwest::redirect::Policy;
use url::Url;

use crate::addons::{validate_public_http_url_and_dns, PublicOnlyDnsResolver};
use crate::error::{CoreError, CoreResult};
use crate::models::{BackdropTrio, PaletteColors, RgbColor};

/// Maximum downloaded or base64-decoded artwork payload accepted for palette extraction (5 MiB).
pub const MAX_PALETTE_IMAGE_BYTES: usize = 5 * 1024 * 1024;
/// Maximum manual redirect hops followed when downloading artwork.
pub const MAX_PALETTE_REDIRECTS: usize = 3;
/// Maximum artwork width or height in pixels to prevent OOM / decompression bombs.
pub const MAX_PALETTE_IMAGE_DIM: u32 = 8192;
/// Maximum total decoded artwork pixel count (`width * height`) to prevent OOM / decompression bombs.
pub const MAX_PALETTE_IMAGE_PIXELS: u64 = 25_000_000;

/// Achromatic guard threshold for individual samples (saturation < 0.12 is never boosted).
pub const ACHROMATIC_SAMPLE_SAT_THRESHOLD: f32 = 0.12;
/// Achromatic guard threshold for overall artwork average saturation.
pub const ACHROMATIC_AVG_SAT_THRESHOLD: f32 = 0.08;
/// Soft-knee luminance ceiling for legibility under white lyrics.
pub const LUMINANCE_SOFT_KNEE_CEILING: f32 = 0.44;

/// Converts normalized RGB `[0.0..=1.0]` to HSL `(h, s, l)` in `[0.0..=1.0]`.
pub fn rgb_to_hsl(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d < 1e-4 {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - r).abs() < 1e-6 {
        ((g - b) / d + if g < b { 6.0 } else { 0.0 }) / 6.0
    } else if (max - g).abs() < 1e-6 {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    (h.rem_euclid(1.0), s.clamp(0.0, 1.0), l.clamp(0.0, 1.0))
}

/// Converts HSL `(h, s, l)` in `[0.0..=1.0]` to normalized RGB `[0.0..=1.0]`.
pub fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [f32; 3] {
    if s <= 1e-4 {
        let c = l.clamp(0.0, 1.0);
        return [c, c, c];
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let hue = |mut t: f32| -> f32 {
        if t < 0.0 {
            t += 1.0;
        } else if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    [
        hue(h + 1.0 / 3.0).clamp(0.0, 1.0),
        hue(h).clamp(0.0, 1.0),
        hue(h - 1.0 / 3.0).clamp(0.0, 1.0),
    ]
}

/// Computes perceptual Rec.709 luminance `Y = 0.2126 R + 0.7152 G + 0.0722 B`.
#[inline]
pub fn rec709_luminance(rgb: [f32; 3]) -> f32 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

/// Shapes an HSL color so perceptual Rec.709 luminance lands cleanly at `target_luma`
/// across hues (preventing bright yellows from washing out white lyrics or deep blues
/// from collapsing into black).
pub fn shape_hsl_rec709(h: f32, s: f32, target_luma: f32) -> [f32; 3] {
    let target = target_luma.clamp(0.05, LUMINANCE_SOFT_KNEE_CEILING);
    let mut l = target;
    let mut rgb = hsl_to_rgb(h, s, l);
    for _ in 0..2 {
        let y = rec709_luminance(rgb);
        if y > 1e-4 {
            l = (l + (target - y) * 0.75).clamp(0.05, 0.72);
            rgb = hsl_to_rgb(h, s, l);
        }
    }
    // Enforce soft-knee luminance ceiling so white lyrics always remain legible.
    let y = rec709_luminance(rgb);
    if y > LUMINANCE_SOFT_KNEE_CEILING {
        let scale = LUMINANCE_SOFT_KNEE_CEILING / y;
        rgb = [
            (rgb[0] * scale).clamp(0.0, 1.0),
            (rgb[1] * scale).clamp(0.0, 1.0),
            (rgb[2] * scale).clamp(0.0, 1.0),
        ];
    }
    rgb
}

/// Applies the Achromatic Guard to a single extracted palette swatch:
/// samples with saturation `< 0.12` are never boosted, while chromatic colors get
/// clamped into a safe Rec.709 luminance band.
pub fn refine_dominant_swatch(color: RgbColor) -> RgbColor {
    let [r, g, b] = color.to_normalized();
    let (h, s, l) = rgb_to_hsl(r, g, b);
    if s < ACHROMATIC_SAMPLE_SAT_THRESHOLD {
        // Achromatic guard: preserve neutral tint without boosting saturation.
        let clamped_s = s.min(0.08);
        let clamped_l = l.clamp(0.10, 0.42);
        let rgb = hsl_to_rgb(h, clamped_s, clamped_l);
        return RgbColor::from_normalized(rgb[0], rgb[1], rgb[2]);
    }
    let target_luma = l.clamp(0.14, 0.38);
    let rgb = shape_hsl_rec709(h, s.clamp(0.20, 0.80), target_luma);
    RgbColor::from_normalized(rgb[0], rgb[1], rgb[2])
}

/// Computes `BackdropTrio` (`deep`, `prim`, `acc`) directly from raw RGBA8 pixels.
///
/// Mirrors BitChord's `meshPalette.ts` + `ArtworkPalette.kt` rules:
/// - Midtone-chroma weighted 12-bin hue histogram to ignore black/white borders.
/// - Achromatic guard (`avg_s < 0.08` or low chromatic weight or dominant `s < 0.12`)
///   keeps B&W/grayscale artwork as refined charcoal instead of boosting into red/maroon.
/// - Rec.709 luminance targets: `deep` `0.07..=0.12`, `prim` `0.17..=0.27`, `acc` `0.28..=0.40`.
pub fn extract_backdrop_trio_from_rgba(rgba: &[u8]) -> BackdropTrio {
    const BINS: usize = 12;
    #[derive(Clone, Copy, Default)]
    struct Bin {
        w: f32,
        r: f32,
        g: f32,
        b: f32,
    }

    let mut bins = [Bin::default(); BINS];
    let mut sum_r = 0.0_f32;
    let mut sum_g = 0.0_f32;
    let mut sum_b = 0.0_f32;
    let mut sum_l = 0.0_f32;
    let mut sum_s = 0.0_f32;
    let mut count = 0_u32;

    for px in rgba.chunks_exact(4) {
        // Skip nearly transparent pixels.
        if px[3] < 16 {
            continue;
        }
        let r = px[0] as f32 / 255.0;
        let g = px[1] as f32 / 255.0;
        let b = px[2] as f32 / 255.0;
        let (h, s, l) = rgb_to_hsl(r, g, b);
        sum_r += r;
        sum_g += g;
        sum_b += b;
        sum_l += l;
        sum_s += s;
        count += 1;

        // Achromatic guard: skip samples with saturation < 0.12 from chromatic hue bins.
        if s < ACHROMATIC_SAMPLE_SAT_THRESHOLD {
            continue;
        }

        let midtone = (PI * l).sin();
        let w = s * s * midtone;
        if w > 0.008 {
            let idx = ((h * BINS as f32).floor() as usize) % BINS;
            bins[idx].w += w;
            bins[idx].r += r * w;
            bins[idx].g += g * w;
            bins[idx].b += b * w;
        }
    }

    if count == 0 {
        return BackdropTrio::FALLBACK;
    }

    let n = count as f32;
    let avg_l = sum_l / n;
    let avg_s = sum_s / n;

    let mut best_idx = 0;
    for i in 1..BINS {
        if bins[i].w > bins[best_idx].w {
            best_idx = i;
        }
    }
    let best = bins[best_idx];

    // Achromatic / black-and-white cover: keep refined neutral charcoal tones.
    if best.w / n < 0.012 || avg_s < ACHROMATIC_AVG_SAT_THRESHOLD {
        let (nh, ns, _) = rgb_to_hsl(sum_r / n, sum_g / n, sum_b / n);
        let s = ns.min(0.07);
        let k: f32 = if avg_l < 0.18 { 0.78 } else { 1.0 };
        let deep = hsl_to_rgb(nh, s, (0.08_f32 * k).clamp(0.07, 0.12));
        let prim = hsl_to_rgb(nh, s, (0.17_f32 * k).clamp(0.14, 0.27));
        let acc = hsl_to_rgb(nh, s, (0.30_f32 * k).clamp(0.24, 0.40));
        return BackdropTrio {
            deep: RgbColor::from_normalized(deep[0], deep[1], deep[2]),
            prim: RgbColor::from_normalized(prim[0], prim[1], prim[2]),
            acc: RgbColor::from_normalized(acc[0], acc[1], acc[2]),
        };
    }

    let (ph, ps, pl) = rgb_to_hsl(best.r / best.w, best.g / best.w, best.b / best.w);

    // Pick a distinct harmonious secondary hue (>= 60 deg away) if prominent enough;
    // otherwise use an analogous hue shift (+21.6 deg).
    let mut second_idx: Option<usize> = None;
    for i in 0..BINS {
        let diff = i.abs_diff(best_idx);
        let dist = diff.min(BINS - diff);
        if dist < 2 {
            continue;
        }
        if bins[i].w >= best.w * 0.25
            && second_idx.is_none_or(|cur| bins[i].w > bins[cur].w)
        {
            second_idx = Some(i);
        }
    }

    let (ah, as_, al) = if let Some(idx) = second_idx {
        let b = bins[idx];
        rgb_to_hsl(b.r / b.w, b.g / b.w, b.b / b.w)
    } else {
        ((ph + 0.06).rem_euclid(1.0), ps, pl)
    };

    let dark_scale = if avg_l < 0.18 {
        0.72 + (avg_l / 0.18) * 0.28
    } else {
        1.0
    };

    let deep_rgb = shape_hsl_rec709(
        ph,
        (ps * 0.85).clamp(0.24, 0.58),
        (0.08 + pl * 0.05).clamp(0.07, 0.12) * dark_scale,
    );
    let prim_rgb = shape_hsl_rec709(
        ph,
        (ps * 1.12).clamp(0.42, 0.76),
        (0.18 + pl * 0.10).clamp(0.17, 0.27) * dark_scale,
    );
    let acc_rgb = shape_hsl_rec709(
        ah,
        (as_ * 1.18).clamp(0.48, 0.84),
        (0.28 + al * 0.12).clamp(0.28, 0.40) * dark_scale,
    );

    BackdropTrio {
        deep: RgbColor::from_normalized(deep_rgb[0], deep_rgb[1], deep_rgb[2]),
        prim: RgbColor::from_normalized(prim_rgb[0], prim_rgb[1], prim_rgb[2]),
        acc: RgbColor::from_normalized(acc_rgb[0], acc_rgb[1], acc_rgb[2]),
    }
}

/// Extracts 3-4 dominant colors and a Rec.709-clamped `BackdropTrio` from raw artwork bytes.
pub fn extract_palette_from_bytes(bytes: &[u8]) -> CoreResult<PaletteColors> {
    if bytes.is_empty() {
        return Err(CoreError::Palette("Empty image buffer".to_string()));
    }
    if bytes.len() > MAX_PALETTE_IMAGE_BYTES {
        return Err(CoreError::Palette(format!(
            "Artwork image payload exceeds maximum allowed size of {MAX_PALETTE_IMAGE_BYTES} bytes"
        )));
    }

    // Inspect image dimensions from header metadata before full pixel allocation (anti-decompression-bomb).
    let reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| CoreError::Palette(format!("Failed to inspect artwork image format: {e}")))?;
    let (width, height) = reader
        .into_dimensions()
        .map_err(|e| CoreError::Palette(format!("Failed to read artwork image dimensions: {e}")))?;
    let total_pixels = (width as u64).saturating_mul(height as u64);
    if width == 0
        || height == 0
        || width > MAX_PALETTE_IMAGE_DIM
        || height > MAX_PALETTE_IMAGE_DIM
        || total_pixels > MAX_PALETTE_IMAGE_PIXELS
    {
        return Err(CoreError::Palette(format!(
            "Artwork image dimensions {width}x{height} ({total_pixels} px) exceed safe limits ({MAX_PALETTE_IMAGE_DIM}px max side, {MAX_PALETTE_IMAGE_PIXELS}px max total)"
        )));
    }

    let img = image::load_from_memory(bytes)
        .map_err(|e| CoreError::Palette(format!("Failed to decode artwork image: {e}")))?;

    // Downsample to <= 128px for color-thief quantization & <= 64px for smooth BackdropTrio.
    let thumb_rgb = img.thumbnail(128, 128).to_rgb8();
    let thumb_rgba = img.thumbnail(64, 64).to_rgba8();
    let backdrop = extract_backdrop_trio_from_rgba(thumb_rgba.as_raw());

    // color-thief needs max_colors in 2..=255; request 5 and take up to 4 refined swatches.
    let raw_palette = get_palette(thumb_rgb.as_raw(), ColorFormat::Rgb, 10, 5)
        .unwrap_or_default();

    let mut colors: Vec<RgbColor> = raw_palette
        .into_iter()
        .take(4)
        .map(|c| {
            refine_dominant_swatch(RgbColor {
                r: c.r,
                g: c.g,
                b: c.b,
            })
        })
        .collect();

    // Guarantee at least 3 colors even on solid/monochrome covers using the BackdropTrio.
    if colors.len() < 3 {
        colors = vec![backdrop.deep, backdrop.prim, backdrop.acc];
    }

    let hex_colors = colors.iter().map(|c| c.to_hex()).collect();
    Ok(PaletteColors {
        colors,
        hex_colors,
        backdrop,
    })
}

/// Builds an SSRF-hardened `reqwest::Client` for artwork palette downloads
/// (`Policy::none()` + [`PublicOnlyDnsResolver`]).
pub fn build_palette_http_client() -> CoreResult<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .redirect(Policy::none())
        .dns_resolver(Arc::new(PublicOnlyDnsResolver))
        .build()
        .map_err(CoreError::Network)
}

async fn validate_palette_url(url: &Url, allow_loopback: bool) -> CoreResult<()> {
    if allow_loopback {
        if !matches!(url.scheme(), "http" | "https") || url.host().is_none() {
            return Err(CoreError::InvalidInput(
                "Unsupported or invalid artwork URL".to_string(),
            ));
        }
        return Ok(());
    }
    validate_public_http_url_and_dns(url).await
}

async fn read_palette_bytes_bounded(mut resp: reqwest::Response) -> CoreResult<Vec<u8>> {
    if let Some(len) = resp.content_length() {
        if len > MAX_PALETTE_IMAGE_BYTES as u64 {
            return Err(CoreError::Palette(format!(
                "Artwork response too large ({len} bytes > {MAX_PALETTE_IMAGE_BYTES} byte limit)"
            )));
        }
    }

    let initial_cap = resp
        .content_length()
        .map(|l| (l as usize).min(64 * 1024))
        .unwrap_or(0);
    let mut buf = Vec::with_capacity(initial_cap);
    while let Some(chunk) = resp.chunk().await? {
        if buf.len().saturating_add(chunk.len()) > MAX_PALETTE_IMAGE_BYTES {
            return Err(CoreError::Palette(format!(
                "Artwork response exceeded {MAX_PALETTE_IMAGE_BYTES} byte limit"
            )));
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

async fn extract_palette_from_url_inner(
    http: &reqwest::Client,
    artwork_url: &str,
    allow_loopback: bool,
) -> CoreResult<PaletteColors> {
    let mut current_url = Url::parse(artwork_url.trim())
        .map_err(|e| CoreError::InvalidInput(format!("Invalid artwork URL: {e}")))?;
    validate_palette_url(&current_url, allow_loopback).await?;

    let resp = 'redirects: {
        for _hop in 0..=MAX_PALETTE_REDIRECTS {
            let resp = http.get(current_url.clone()).send().await?;
            if resp.status().is_redirection() {
                if let Some(loc) = resp.headers().get(LOCATION).and_then(|v| v.to_str().ok()) {
                    let next_url = current_url.join(loc).map_err(|e| {
                        CoreError::Palette(format!("Invalid artwork redirect URL: {e}"))
                    })?;
                    validate_palette_url(&next_url, allow_loopback).await?;
                    current_url = next_url;
                    continue;
                }
            }
            break 'redirects resp;
        }
        return Err(CoreError::Palette(format!(
            "Too many redirects (>{MAX_PALETTE_REDIRECTS}) while downloading artwork"
        )));
    };

    if !resp.status().is_success() {
        return Err(CoreError::Palette(format!(
            "Artwork download returned HTTP {}",
            resp.status()
        )));
    }
    let bytes = read_palette_bytes_bounded(resp).await?;
    extract_palette_from_bytes(&bytes)
}

/// Downloads an artwork URL (or decodes an inline `data:image/...;base64,...` URI)
/// and extracts its `PaletteColors` + `BackdropTrio`.
pub async fn extract_palette_from_url(
    _http: &reqwest::Client,
    artwork_url: &str,
) -> CoreResult<PaletteColors> {
    if let Some(rest) = artwork_url.strip_prefix("data:") {
        let Some((_, b64)) = rest.split_once(";base64,") else {
            return Err(CoreError::Palette(
                "Embedded artwork data URI must use base64 encoding".to_string(),
            ));
        };
        let non_ws_len = b64.bytes().filter(|b| !b.is_ascii_whitespace()).count();
        let max_b64_len = MAX_PALETTE_IMAGE_BYTES.div_ceil(3) * 4;
        if non_ws_len > max_b64_len {
            return Err(CoreError::Palette(format!(
                "Embedded artwork data URI exceeds {MAX_PALETTE_IMAGE_BYTES} byte limit"
            )));
        }
        let bytes = crate::local_library::metadata::base64_decode(b64).ok_or_else(|| {
            CoreError::Palette("Invalid base64 payload in embedded artwork data URI".to_string())
        })?;
        if bytes.len() > MAX_PALETTE_IMAGE_BYTES {
            return Err(CoreError::Palette(format!(
                "Decoded embedded artwork exceeds {MAX_PALETTE_IMAGE_BYTES} byte limit"
            )));
        }
        return extract_palette_from_bytes(&bytes);
    }

    let safe_http = build_palette_http_client()?;
    extract_palette_from_url_inner(&safe_http, artwork_url, false).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, ImageFormat, Rgb};
    use std::io::Cursor;

    fn encode_solid_png(r: u8, g: u8, b: u8) -> Vec<u8> {
        let img: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_pixel(32, 32, Rgb([r, g, b]));
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn test_achromatic_guard_keeps_grayscale_neutral() {
        let png = encode_solid_png(140, 140, 140);
        let palette = extract_palette_from_bytes(&png).unwrap();
        assert!(palette.colors.len() >= 3);

        for c in [
            palette.backdrop.deep,
            palette.backdrop.prim,
            palette.backdrop.acc,
        ] {
            let [r, g, b] = c.to_normalized();
            let (_, s, _) = rgb_to_hsl(r, g, b);
            assert!(
                s <= 0.08,
                "achromatic cover should never boost saturation, got s={s} for {c:?}"
            );
        }
    }

    #[test]
    fn test_rec709_luminance_clamping_for_bright_yellow() {
        let png = encode_solid_png(255, 240, 20);
        let palette = extract_palette_from_bytes(&png).unwrap();

        let deep_y = palette.backdrop.deep.rec709_luminance();
        let prim_y = palette.backdrop.prim.rec709_luminance();
        let acc_y = palette.backdrop.acc.rec709_luminance();

        assert!(deep_y <= 0.16, "deep luma too bright: {deep_y}");
        assert!(prim_y <= 0.34, "prim luma too bright: {prim_y}");
        assert!(
            acc_y <= LUMINANCE_SOFT_KNEE_CEILING + 0.02,
            "acc luma exceeded soft-knee ceiling: {acc_y}"
        );
        assert!(deep_y < prim_y && prim_y < acc_y);
    }

    #[test]
    fn test_chromatic_two_tone_artwork_extracts_3_to_4_colors() {
        let mut img: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::new(48, 48);
        for (x, y, px) in img.enumerate_pixels_mut() {
            if x < 24 && y < 24 {
                *px = Rgb([220, 40, 70]);
            } else if x >= 24 && y < 24 {
                *px = Rgb([35, 110, 225]);
            } else if x < 24 {
                *px = Rgb([30, 190, 140]);
            } else {
                *px = Rgb([20, 20, 30]);
            }
        }
        let mut buf = Cursor::new(Vec::new());
        img.write_to(&mut buf, ImageFormat::Png).unwrap();

        let palette = extract_palette_from_bytes(&buf.into_inner()).unwrap();
        assert!((3..=4).contains(&palette.colors.len()));
        assert_eq!(palette.colors.len(), palette.hex_colors.len());
        assert!(palette.hex_colors[0].starts_with('#'));
    }

    fn png_crc32(data: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in data {
            crc ^= b as u32;
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            }
        }
        !crc
    }

    fn patch_png_dimensions(png: &[u8], width: u32, height: u32) -> Vec<u8> {
        let mut out = png.to_vec();
        out[16..20].copy_from_slice(&width.to_be_bytes());
        out[20..24].copy_from_slice(&height.to_be_bytes());
        let crc = png_crc32(&out[12..29]);
        out[29..33].copy_from_slice(&crc.to_be_bytes());
        out
    }

    #[test]
    fn test_extract_palette_rejects_oversized_dimensions_and_pixel_bombs() {
        let base_png = encode_solid_png(120, 40, 200);

        for (w, h) in [(8193, 1), (1, 8193), (6000, 6000)] {
            let bombed = patch_png_dimensions(&base_png, w, h);
            let err = extract_palette_from_bytes(&bombed)
                .expect_err(&format!("expected {w}x{h} image to be rejected"));
            assert!(
                err.to_string().contains("exceed safe limits"),
                "unexpected error for {w}x{h}: {err}"
            );
        }
    }

    #[tokio::test]
    async fn test_extract_palette_from_url_rejects_ssrf_and_oversized_data_uri() {
        let client = build_palette_http_client().unwrap();

        for blocked in [
            "http://127.0.0.1/art.png",
            "http://localhost:8080/art.png",
            "http://169.254.169.254/latest/meta-data/",
            "http://192.168.1.10/art.png",
            "http://[::1]/art.png",
            "file:///etc/passwd",
            "ftp://example.com/art.png",
        ] {
            let res = extract_palette_from_url(&client, blocked).await;
            assert!(res.is_err(), "expected SSRF/scheme blocked: {blocked}");
        }

        // Valid small data URI succeeds
        let small_png = encode_solid_png(80, 140, 220);
        let b64 = crate::local_library::metadata::base64_encode(&small_png);
        let ok_uri = format!("data:image/png;base64,{b64}");
        assert!(extract_palette_from_url(&client, &ok_uri).await.is_ok());

        // Oversized (> 5 MiB) base64 data URI is rejected before decoding
        let oversized_b64 = "A".repeat((MAX_PALETTE_IMAGE_BYTES / 3 + 10) * 4);
        let bad_uri = format!("data:image/png;base64,{oversized_b64}");
        let err = extract_palette_from_url(&client, &bad_uri)
            .await
            .expect_err("expected >5 MiB data URI to fail");
        assert!(err.to_string().contains("byte limit"));
    }

    #[tokio::test]
    async fn test_extract_palette_redirect_hop_and_body_limits() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let small_png = encode_solid_png(40, 180, 90);

        async fn spawn_http_server(
            responses: Vec<Vec<u8>>,
        ) -> (u16, tokio::task::JoinHandle<()>) {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let handle = tokio::spawn(async move {
                for resp in responses {
                    if let Ok((mut sock, _)) = listener.accept().await {
                        let mut req_buf = [0u8; 2048];
                        let _ = sock.read(&mut req_buf).await;
                        let _ = sock.write_all(&resp).await;
                        let _ = sock.shutdown().await;
                    }
                }
            });
            (port, handle)
        }

        // 1. Three redirects succeed (within MAX_PALETTE_REDIRECTS = 3)
        let mut ok_body_resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            small_png.len()
        )
        .into_bytes();
        ok_body_resp.extend_from_slice(&small_png);
        let redir = b"HTTP/1.1 302 Found\r\nLocation: /next\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec();
        let (port, handle) =
            spawn_http_server(vec![redir.clone(), redir.clone(), redir.clone(), ok_body_resp])
                .await;

        let test_client = reqwest::Client::builder()
            .redirect(Policy::none())
            .no_proxy()
            .build()
            .unwrap();

        let res = extract_palette_from_url_inner(
            &test_client,
            &format!("http://127.0.0.1:{port}/start"),
            true,
        )
        .await;
        assert!(res.is_ok(), "3 redirects should succeed: {res:?}");
        let _ = handle.await;

        // 2. Four redirects fail (> MAX_PALETTE_REDIRECTS)
        let (port4, handle4) =
            spawn_http_server(vec![redir.clone(), redir.clone(), redir.clone(), redir.clone()])
                .await;
        let err4 = extract_palette_from_url_inner(
            &test_client,
            &format!("http://127.0.0.1:{port4}/start"),
            true,
        )
        .await
        .expect_err("4 redirects must fail");
        assert!(err4.to_string().contains("Too many redirects"));
        let _ = handle4.await;

        // 3. Content-Length > 5 MiB fails
        let huge_cl = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            MAX_PALETTE_IMAGE_BYTES + 1
        )
        .into_bytes();
        let (port_cl, handle_cl) = spawn_http_server(vec![huge_cl]).await;
        let err_cl = extract_palette_from_url_inner(
            &test_client,
            &format!("http://127.0.0.1:{port_cl}/huge"),
            true,
        )
        .await
        .expect_err("oversized Content-Length must fail");
        assert!(err_cl.to_string().contains("too large"));
        let _ = handle_cl.await;

        // 4. Streaming body > 5 MiB without Content-Length fails
        let mut huge_stream = b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n".to_vec();
        huge_stream.resize(huge_stream.len() + MAX_PALETTE_IMAGE_BYTES + 64, 0u8);
        let (port_st, handle_st) = spawn_http_server(vec![huge_stream]).await;
        let err_st = extract_palette_from_url_inner(
            &test_client,
            &format!("http://127.0.0.1:{port_st}/stream"),
            true,
        )
        .await
        .expect_err("oversized stream must fail");
        assert!(err_st.to_string().contains("byte limit"));
        let _ = handle_st.await;
    }
}
