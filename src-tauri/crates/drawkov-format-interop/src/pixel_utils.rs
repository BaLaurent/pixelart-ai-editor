//! Pixel-conversion helpers shared between ORA and Aseprite exporters.
//!
//! Uses the canonical indexed-pixel convention from `drawkov_model`
//! (`encode_index`/`decode_index`): an indexed pixel is `[idx_lo, idx_hi, 0, 255]`
//! and `[0, 0, 0, 0]` = transparent / no pixel.

use drawkov_model::{ColorMode, PixelBuffer};
use image::RgbaImage;

/// Resolve a raw PixelBuffer value to RGBA.
///
/// Indexed pixels (`[idx_lo, idx_hi, 0, 255]`) are resolved through `palette`.
/// Out-of-range indices and transparent pixels (`[0,0,0,0]`) return transparent.
#[inline]
pub fn resolve_pixel(raw: [u8; 4], color_mode: ColorMode, palette: &[[u8; 4]]) -> [u8; 4] {
    if raw == [0, 0, 0, 0] {
        return [0, 0, 0, 0];
    }
    match color_mode {
        ColorMode::Rgba => raw,
        ColorMode::Indexed => {
            let idx = drawkov_model::decode_index(raw);
            palette.get(idx as usize).copied().unwrap_or([0, 0, 0, 0])
        }
    }
}

/// Convert a `PixelBuffer` to a full-canvas `RgbaImage`, resolving indexed pixels.
pub fn buffer_to_rgba_image(
    buf: &PixelBuffer,
    color_mode: ColorMode,
    palette: &[[u8; 4]],
) -> RgbaImage {
    let (w, h) = buf.dims();
    let mut img = RgbaImage::new(w, h);
    for (x, y, raw) in buf.iter_nonempty() {
        let rgba = resolve_pixel(raw, color_mode, palette);
        img.put_pixel(x, y, image::Rgba(rgba));
    }
    img
}

/// Convert an `RgbaImage` to a `PixelBuffer` (RGBA mode, transparent pixels skipped).
pub fn rgba_image_to_buffer(img: &RgbaImage) -> PixelBuffer {
    let (w, h) = img.dimensions();
    let mut buf = PixelBuffer::new(w, h);
    for (x, y, px) in img.enumerate_pixels() {
        if px.0[3] > 0 {
            buf.set(x, y, px.0);
        }
    }
    buf
}

/// Flatten `PixelBuffer` to raw bytes for a compressed Aseprite cel.
///
/// - RGBA mode  → 4 bytes per pixel (r, g, b, a).
/// - Indexed mode → 1 byte per pixel (palette index 0..255 from `idx_lo`).
///   Transparent pixels emit index 0 (the Aseprite transparent colour index).
pub fn buffer_to_raw_bytes(buf: &PixelBuffer, color_mode: ColorMode) -> Vec<u8> {
    let (w, h) = buf.dims();
    match color_mode {
        ColorMode::Rgba => {
            let mut out = vec![0u8; (w * h * 4) as usize];
            for (x, y, rgba) in buf.iter_nonempty() {
                let off = (y * w + x) as usize * 4;
                out[off..off + 4].copy_from_slice(&rgba);
            }
            out
        }
        ColorMode::Indexed => {
            let mut out = vec![0u8; (w * h) as usize];
            for (x, y, raw) in buf.iter_nonempty() {
                if raw[3] > 0 {
                    out[(y * w + x) as usize] = raw[0]; // idx_lo
                }
            }
            out
        }
    }
}

/// Encode a full-canvas `RgbaImage` as PNG bytes.
pub fn encode_png(img: &RgbaImage) -> Result<Vec<u8>, image::ImageError> {
    let mut buf = std::io::Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Png)?;
    Ok(buf.into_inner())
}
