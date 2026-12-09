use color_thief::{get_palette, ColorFormat};

use crate::error::{CoreError, CoreResult};
use crate::models::{PaletteColors, RgbColor};

/// Extracts 3-4 dominant colors from raw album artwork image bytes.
pub fn extract_palette_from_bytes(bytes: &[u8]) -> CoreResult<PaletteColors> {
    if bytes.is_empty() {
        return Err(CoreError::Palette("Empty image buffer".to_string()));
    }

    let img = image::load_from_memory(bytes)
        .map_err(|e| CoreError::Palette(format!("Failed to decode artwork image: {e}")))?;
    let thumb = img.thumbnail(128, 128).to_rgb8();
    let palette = get_palette(thumb.as_raw(), ColorFormat::Rgb, 10, 4)
        .map_err(|e| CoreError::Palette(format!("Color quantization failed: {e:?}")))?;

    let colors: Vec<RgbColor> = palette
        .into_iter()
        .take(4)
        .map(|c| RgbColor {
            r: c.r,
            g: c.g,
            b: c.b,
        })
        .collect();

    if colors.is_empty() {
        return Err(CoreError::Palette(
            "No dominant colors could be extracted".to_string(),
        ));
    }

    let hex_colors = colors.iter().map(|c| c.to_hex()).collect();
    Ok(PaletteColors { colors, hex_colors })
}
