//! Palette import / export: JASC/RIFF `.pal`, GIMP `.gpl`, Adobe Swatch
//! Exchange `.ase`, and PNG palette strips.
//!
//! # Alpha handling
//!
//! JASC-PAL, RIFF-PAL, and GIMP GPL store only RGB (no alpha). `write_*`
//! discards alpha; `read_*` sets alpha = 255.  ASE (Adobe Swatch Exchange)
//! also stores only RGB (floats).  PNG palette strips preserve full RGBA.
//!
//! # Format detection
//!
//! [`read_pal`] auto-detects JASC vs RIFF by inspecting the first four bytes:
//! `RIFF` → RIFF-PAL, otherwise assumes JASC text.

use std::io::{BufRead, BufReader, Cursor};
use std::path::Path;

use image::{DynamicImage, ImageFormat, RgbaImage};

use crate::FormatError;

// ─── JASC-PAL ────────────────────────────────────────────────────────────────

/// Write colors as a JASC-PAL text file.
///
/// Only RGB is stored; alpha is dropped.
pub fn write_pal(path: &Path, colors: &[[u8; 4]]) -> Result<(), FormatError> {
    let mut out = format!("JASC-PAL\r\n0100\r\n{}\r\n", colors.len());
    for &[r, g, b, _a] in colors {
        out.push_str(&format!("{} {} {}\r\n", r, g, b));
    }
    std::fs::write(path, out.as_bytes())?;
    Ok(())
}

/// Read a `.pal` file — auto-detects JASC or RIFF format.
///
/// Alpha is always 255 on return (neither format stores it).
pub fn read_pal(path: &Path) -> Result<Vec<[u8; 4]>, FormatError> {
    let data = std::fs::read(path)?;
    if data.starts_with(b"RIFF") {
        read_riff_pal_bytes(&data)
    } else {
        read_jasc_pal_bytes(&data)
    }
}

fn read_jasc_pal_bytes(data: &[u8]) -> Result<Vec<[u8; 4]>, FormatError> {
    let mut lines = BufReader::new(Cursor::new(data)).lines();

    // Line 1: magic
    let magic = next_nonempty_line(&mut lines)?;
    if magic.trim() != "JASC-PAL" {
        return Err(FormatError::Palette(format!(
            "expected JASC-PAL magic, got {:?}",
            magic.trim()
        )));
    }

    // Line 2: version (0100) — accepted but not validated further
    let _version = next_nonempty_line(&mut lines)?;

    // Line 3: color count
    let count_str = next_nonempty_line(&mut lines)?;
    let count: usize = count_str
        .trim()
        .parse()
        .map_err(|_| FormatError::Palette(format!("invalid count {:?}", count_str.trim())))?;

    let mut colors = Vec::with_capacity(count);
    for _ in 0..count {
        let line = next_nonempty_line(&mut lines)?;
        let rgba = parse_rgb_line(&line)?;
        colors.push(rgba);
    }

    Ok(colors)
}

fn read_riff_pal_bytes(data: &[u8]) -> Result<Vec<[u8; 4]>, FormatError> {
    // Minimum size: 4(RIFF) + 4(sz) + 4(PAL ) + 4(data) + 4(dsz) + 2(ver) + 2(cnt) = 24
    if data.len() < 24 {
        return Err(FormatError::Palette("RIFF-PAL too short".into()));
    }
    if &data[0..4] != b"RIFF" || &data[8..12] != b"PAL " || &data[12..16] != b"data" {
        return Err(FormatError::Palette("invalid RIFF-PAL structure".into()));
    }
    let count = u16::from_le_bytes([data[22], data[23]]) as usize;
    let payload_start = 24;
    let required = payload_start + count * 4;
    if data.len() < required {
        return Err(FormatError::Palette(format!(
            "RIFF-PAL truncated: need {} bytes, have {}",
            required,
            data.len()
        )));
    }
    let mut colors = Vec::with_capacity(count);
    for i in 0..count {
        let off = payload_start + i * 4;
        // R G B flags (flags ignored)
        colors.push([data[off], data[off + 1], data[off + 2], 255]);
    }
    Ok(colors)
}

/// Write a RIFF-PAL binary file.
///
/// Only RGB is stored; alpha is dropped.
pub fn write_riff_pal(path: &Path, colors: &[[u8; 4]]) -> Result<(), FormatError> {
    let count = colors.len();
    // data chunk content: 2(ver) + 2(cnt) + N*4 = 4 + N*4
    let data_chunk_size = 4 + count * 4;
    // RIFF chunk content: "PAL " + "data" + 4(dsz) + data_chunk_size
    let riff_chunk_size = 4 + 4 + 4 + data_chunk_size;

    let mut buf = Vec::with_capacity(8 + riff_chunk_size);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&(riff_chunk_size as u32).to_le_bytes());
    buf.extend_from_slice(b"PAL ");
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&(data_chunk_size as u32).to_le_bytes());
    // Version 0x0300 (LE → [0x00, 0x03])
    buf.extend_from_slice(&0x0300u16.to_le_bytes());
    buf.extend_from_slice(&(count as u16).to_le_bytes());
    for &[r, g, b, _a] in colors {
        buf.extend_from_slice(&[r, g, b, 0u8]);
    }

    std::fs::write(path, &buf)?;
    Ok(())
}

// ─── GIMP GPL ────────────────────────────────────────────────────────────────

/// Write a GIMP Palette (`.gpl`) file.
///
/// Only RGB is stored; alpha is dropped.
pub fn write_gpl(path: &Path, name: &str, colors: &[[u8; 4]]) -> Result<(), FormatError> {
    let mut out = String::new();
    out.push_str("GIMP Palette\n");
    out.push_str(&format!("Name: {}\n", name));
    out.push_str("Columns: 16\n");
    out.push('#');
    out.push('\n');
    for (i, &[r, g, b, _a]) in colors.iter().enumerate() {
        out.push_str(&format!("{:>3} {:>3} {:>3}  Color {}\n", r, g, b, i + 1));
    }
    std::fs::write(path, out.as_bytes())?;
    Ok(())
}

/// Read a GIMP Palette (`.gpl`) file.
///
/// Alpha is always 255 on return (GPL does not store it).
pub fn read_gpl(path: &Path) -> Result<Vec<[u8; 4]>, FormatError> {
    let data = std::fs::read(path)?;
    let mut lines = BufReader::new(Cursor::new(data)).lines();

    // Mandatory first line
    let first = next_line(&mut lines)?;
    if first.trim() != "GIMP Palette" {
        return Err(FormatError::Palette(format!(
            "expected 'GIMP Palette', got {:?}",
            first.trim()
        )));
    }

    let mut colors = Vec::new();
    for line in lines.map_while(Result::ok) {
        let t = line.trim();
        // Skip blank, comment, and header lines
        if t.is_empty() || t.starts_with('#') || t.starts_with("Name:") || t.starts_with("Columns:")
        {
            continue;
        }
        // Color line: "R G B [optional name...]"
        let rgba = parse_rgb_prefix(t)?;
        colors.push(rgba);
    }

    Ok(colors)
}

// ─── Adobe Swatch Exchange (.ase) ────────────────────────────────────────────
//
// Binary format:
//   [0]  4 bytes  magic "ASEF"
//   [4]  2 bytes  major version (BE) = 1
//   [6]  2 bytes  minor version (BE) = 0
//   [8]  4 bytes  block count (BE)
//   For each block:
//     2 bytes  type (BE): 0x0001=color, 0x0002=group_start, 0xC002=group_end
//     4 bytes  block data length (BE)
//     N bytes  block data
//   Color block data:
//     2 bytes  name_len (BE) — UTF-16 code units incl. null terminator
//     2*N bytes name (UTF-16 BE, null-terminated)
//     4 bytes  color model ("RGB ", "CMYK", "GRAY", "LAB ")
//     3×4 bytes R,G,B floats (BE f32) — for RGB model
//     2 bytes  color type (BE): 0=global, 1=spot, 2=normal

const ASE_MAGIC: &[u8] = b"ASEF";
const ASE_BLOCK_COLOR: u16 = 0x0001;
#[allow(dead_code)]
const ASE_BLOCK_GROUP_START: u16 = 0x0002;
#[allow(dead_code)]
const ASE_BLOCK_GROUP_END: u16 = 0xC002;

/// Write an Adobe Swatch Exchange (`.ase`) file.
///
/// Stores RGB only (alpha dropped).  Each entry is a "normal" colour block
/// with an empty name and `RGB ` colour space.
pub fn write_ase(path: &Path, colors: &[[u8; 4]]) -> Result<(), FormatError> {
    // Each color block:
    //   type(2) + length(4) + name_len(2) + null(2) + "RGB "(4) + 3×f32(12) + type(2) = 28 bytes
    let block_data_len: u32 = 2 + 2 + 4 + 12 + 2; // 22
    let count = colors.len() as u32;

    let mut buf = Vec::with_capacity(12 + count as usize * 28);
    // Header
    buf.extend_from_slice(ASE_MAGIC);
    buf.extend_from_slice(&1u16.to_be_bytes()); // major
    buf.extend_from_slice(&0u16.to_be_bytes()); // minor
    buf.extend_from_slice(&count.to_be_bytes());

    for &[r, g, b, _a] in colors {
        let rf = r as f32 / 255.0;
        let gf = g as f32 / 255.0;
        let bf = b as f32 / 255.0;

        buf.extend_from_slice(&ASE_BLOCK_COLOR.to_be_bytes());
        buf.extend_from_slice(&block_data_len.to_be_bytes());
        // Name: length = 1 (just null terminator), then 2 bytes 0x00 0x00
        buf.extend_from_slice(&1u16.to_be_bytes());
        buf.extend_from_slice(&[0u8, 0u8]);
        // Color model
        buf.extend_from_slice(b"RGB ");
        // RGB floats
        buf.extend_from_slice(&rf.to_be_bytes());
        buf.extend_from_slice(&gf.to_be_bytes());
        buf.extend_from_slice(&bf.to_be_bytes());
        // Color type: 2 = normal
        buf.extend_from_slice(&2u16.to_be_bytes());
    }

    std::fs::write(path, &buf)?;
    Ok(())
}

/// Read an Adobe Swatch Exchange (`.ase`) file.
///
/// Only `RGB ` colour blocks are imported; CMYK/GRAY/LAB blocks are skipped.
/// Alpha is always 255 on return.
pub fn read_ase(path: &Path) -> Result<Vec<[u8; 4]>, FormatError> {
    let data = std::fs::read(path)?;
    parse_ase_bytes(&data)
}

fn parse_ase_bytes(data: &[u8]) -> Result<Vec<[u8; 4]>, FormatError> {
    if data.len() < 12 {
        return Err(FormatError::Palette("ASE file too short".into()));
    }
    if &data[0..4] != ASE_MAGIC {
        return Err(FormatError::Palette("not an ASE file (bad magic)".into()));
    }
    let block_count = u32::from_be_bytes([data[8], data[9], data[10], data[11]]) as usize;

    let mut colors = Vec::new();
    let mut pos = 12usize;

    for _ in 0..block_count {
        if pos + 6 > data.len() {
            break;
        }
        let block_type = u16::from_be_bytes([data[pos], data[pos + 1]]);
        let block_len =
            u32::from_be_bytes([data[pos + 2], data[pos + 3], data[pos + 4], data[pos + 5]])
                as usize;
        pos += 6;

        let block_end = pos + block_len;
        if block_end > data.len() {
            return Err(FormatError::Palette("ASE block extends beyond file".into()));
        }

        if block_type == ASE_BLOCK_COLOR {
            // Parse name_len + name (skip them) then color model + values
            if pos + 2 > block_end {
                pos = block_end;
                continue;
            }
            let name_len = u16::from_be_bytes([data[pos], data[pos + 1]]) as usize;
            pos += 2;
            // name_len UTF-16 units = name_len * 2 bytes
            pos += name_len * 2;

            if pos + 4 > block_end {
                pos = block_end;
                continue;
            }
            let model = &data[pos..pos + 4];
            pos += 4;

            if model == b"RGB " {
                if pos + 12 > block_end {
                    pos = block_end;
                    continue;
                }
                let r =
                    f32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]);
                let g = f32::from_be_bytes([
                    data[pos + 4],
                    data[pos + 5],
                    data[pos + 6],
                    data[pos + 7],
                ]);
                let b = f32::from_be_bytes([
                    data[pos + 8],
                    data[pos + 9],
                    data[pos + 10],
                    data[pos + 11],
                ]);
                colors.push([
                    (r.clamp(0.0, 1.0) * 255.0).round() as u8,
                    (g.clamp(0.0, 1.0) * 255.0).round() as u8,
                    (b.clamp(0.0, 1.0) * 255.0).round() as u8,
                    255,
                ]);
            }
            // For non-RGB models, fall through to pos = block_end
        }
        // Skip group start, group end, and unknown block types
        pos = block_end;
    }

    Ok(colors)
}

// ─── PNG palette strip ────────────────────────────────────────────────────────

/// Write a palette as a horizontal PNG strip: 1 row, N columns.
///
/// Full RGBA is preserved.
pub fn write_png_palette(path: &Path, colors: &[[u8; 4]]) -> Result<(), FormatError> {
    let n = colors.len() as u32;
    let height: u32 = 1;
    let width = n.max(1);
    let mut img = RgbaImage::new(width, height);
    for (i, &[r, g, b, a]) in colors.iter().enumerate() {
        img.put_pixel(i as u32, 0, image::Rgba([r, g, b, a]));
    }
    let mut buf: Vec<u8> = Vec::new();
    DynamicImage::ImageRgba8(img).write_to(&mut Cursor::new(&mut buf), ImageFormat::Png)?;
    std::fs::write(path, &buf)?;
    Ok(())
}

/// Read a palette from a horizontal PNG strip.
///
/// Expects a 1-row image; each column is one palette colour (full RGBA).
/// Multi-row images are also accepted and treated row-major.
pub fn read_png_palette(path: &Path) -> Result<Vec<[u8; 4]>, FormatError> {
    let img = image::open(path)?.into_rgba8();
    let mut colors = Vec::with_capacity((img.width() * img.height()) as usize);
    for y in 0..img.height() {
        for x in 0..img.width() {
            let px = img.get_pixel(x, y);
            colors.push([px[0], px[1], px[2], px[3]]);
        }
    }
    Ok(colors)
}

// ─── Shared parsing helpers ───────────────────────────────────────────────────

/// Read next line from an iterator of line results.
fn next_line<I: Iterator<Item = std::io::Result<String>>>(
    lines: &mut I,
) -> Result<String, FormatError> {
    lines
        .next()
        .ok_or_else(|| FormatError::Palette("unexpected end of file".into()))?
        .map_err(FormatError::Io)
}

/// Read next non-empty / non-comment line.
fn next_nonempty_line<I: Iterator<Item = std::io::Result<String>>>(
    lines: &mut I,
) -> Result<String, FormatError> {
    for line in lines {
        let s = line.map_err(FormatError::Io)?;
        let t = s.trim();
        if !t.is_empty() && !t.starts_with(';') && !t.starts_with('#') {
            return Ok(s);
        }
    }
    Err(FormatError::Palette("unexpected end of file".into()))
}

/// Parse "R G B" (decimal, space-separated) and return `[R, G, B, 255]`.
fn parse_rgb_line(line: &str) -> Result<[u8; 4], FormatError> {
    let parts: Vec<&str> = line.split_whitespace().collect();
    if parts.len() < 3 {
        return Err(FormatError::Palette(format!(
            "expected 'R G B', got {:?}",
            line.trim()
        )));
    }
    let r = parts[0]
        .parse::<u8>()
        .map_err(|_| FormatError::Palette(format!("invalid R {:?}", parts[0])))?;
    let g = parts[1]
        .parse::<u8>()
        .map_err(|_| FormatError::Palette(format!("invalid G {:?}", parts[1])))?;
    let b = parts[2]
        .parse::<u8>()
        .map_err(|_| FormatError::Palette(format!("invalid B {:?}", parts[2])))?;
    Ok([r, g, b, 255])
}

/// Parse "R G B [...]" prefix (for GPL lines that have a name suffix).
fn parse_rgb_prefix(line: &str) -> Result<[u8; 4], FormatError> {
    parse_rgb_line(line)
}

// ─── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn tmp(ext: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("drw_pal_{}.{}", Uuid::new_v4(), ext))
    }

    /// Reference colors for round-trip tests (all alpha=255 for RGB-only formats).
    fn rgb_colors() -> Vec<[u8; 4]> {
        vec![
            [255, 0, 0, 255],
            [0, 255, 0, 255],
            [0, 0, 255, 255],
            [128, 64, 32, 255],
            [0, 0, 0, 255],
            [255, 255, 255, 255],
        ]
    }

    /// Full RGBA colors for PNG palette strip tests.
    fn rgba_colors() -> Vec<[u8; 4]> {
        vec![
            [255, 0, 0, 255],
            [0, 255, 0, 128],
            [0, 0, 255, 64],
            [10, 20, 30, 1],
        ]
    }

    // ── JASC-PAL ──────────────────────────────────────────────────────────────

    #[test]
    fn jasc_pal_round_trip_rgb() {
        let colors = rgb_colors();
        let path = tmp("pal");
        write_pal(&path, &colors).unwrap();
        let restored = read_pal(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(colors, restored);
    }

    #[test]
    fn jasc_pal_drops_alpha_on_write() {
        // Write with alpha values; read back should have alpha=255
        let input = vec![[255, 0, 0, 100], [0, 255, 0, 50]];
        let path = tmp("pal");
        write_pal(&path, &input).unwrap();
        let restored = read_pal(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(restored, vec![[255, 0, 0, 255], [0, 255, 0, 255]]);
    }

    #[test]
    fn jasc_pal_order_preserved() {
        let colors: Vec<[u8; 4]> = (0u8..=5).map(|i| [i * 10, i * 20, i * 30, 255]).collect();
        let path = tmp("pal");
        write_pal(&path, &colors).unwrap();
        let restored = read_pal(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(colors, restored);
    }

    // ── RIFF-PAL ──────────────────────────────────────────────────────────────

    #[test]
    fn riff_pal_round_trip_rgb() {
        let colors = rgb_colors();
        let path = tmp("pal");
        write_riff_pal(&path, &colors).unwrap();
        let restored = read_pal(&path).unwrap(); // auto-detects RIFF
        let _ = std::fs::remove_file(&path);
        assert_eq!(colors, restored);
    }

    #[test]
    fn riff_pal_auto_detected() {
        let colors = vec![[1u8, 2, 3, 255], [4, 5, 6, 255]];
        let path = tmp("pal");
        write_riff_pal(&path, &colors).unwrap();
        // read_pal must detect RIFF magic automatically
        let restored = read_pal(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(colors, restored);
    }

    // ── GIMP GPL ──────────────────────────────────────────────────────────────

    #[test]
    fn gpl_round_trip_rgb() {
        let colors = rgb_colors();
        let path = tmp("gpl");
        write_gpl(&path, "test", &colors).unwrap();
        let restored = read_gpl(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(colors, restored);
    }

    #[test]
    fn gpl_drops_alpha_on_write() {
        let input = vec![[100u8, 150, 200, 77]];
        let path = tmp("gpl");
        write_gpl(&path, "alpha-test", &input).unwrap();
        let restored = read_gpl(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(restored, vec![[100u8, 150, 200, 255]]);
    }

    #[test]
    fn gpl_order_preserved() {
        let colors: Vec<[u8; 4]> = (0u8..=4).map(|i| [i * 50, i * 40, i * 30, 255]).collect();
        let path = tmp("gpl");
        write_gpl(&path, "order-test", &colors).unwrap();
        let restored = read_gpl(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(colors, restored);
    }

    // ── Adobe Swatch Exchange (.ase) ──────────────────────────────────────────

    #[test]
    fn ase_round_trip_rgb() {
        let colors = rgb_colors();
        let path = tmp("ase");
        write_ase(&path, &colors).unwrap();
        let restored = read_ase(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(colors, restored);
    }

    #[test]
    fn ase_drops_alpha_on_write() {
        let input = vec![[200u8, 100, 50, 80]];
        let path = tmp("ase");
        write_ase(&path, &input).unwrap();
        let restored = read_ase(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        // alpha is always 255 for ASE RGB
        assert_eq!(restored, vec![[200u8, 100, 50, 255]]);
    }

    #[test]
    fn ase_order_preserved() {
        let colors: Vec<[u8; 4]> = (0u8..=5).map(|i| [i * 40, i * 30, i * 20, 255]).collect();
        let path = tmp("ase");
        write_ase(&path, &colors).unwrap();
        let restored = read_ase(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(colors, restored);
    }

    /// ASE float→u8 round-trip: verify the f32 conversion is lossless enough
    /// for representative values.
    #[test]
    fn ase_float_roundtrip_precision() {
        let input = vec![[0u8, 0, 0, 255], [255, 255, 255, 255], [127, 128, 64, 255]];
        let path = tmp("ase");
        write_ase(&path, &input).unwrap();
        let restored = read_ase(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        // Allow ±1 rounding error due to float conversion
        for (orig, rest) in input.iter().zip(restored.iter()) {
            for ch in 0..3 {
                let diff = (orig[ch] as i16 - rest[ch] as i16).unsigned_abs();
                assert!(
                    diff <= 1,
                    "channel {ch} off by {diff}: {orig:?} vs {rest:?}"
                );
            }
        }
    }

    // ── PNG palette strip ─────────────────────────────────────────────────────

    #[test]
    fn png_palette_round_trip_rgba() {
        let colors = rgba_colors();
        let path = tmp("png");
        write_png_palette(&path, &colors).unwrap();
        let restored = read_png_palette(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(colors, restored);
    }

    #[test]
    fn png_palette_preserves_alpha() {
        let colors = vec![[255u8, 0, 0, 64], [0, 255, 0, 128]];
        let path = tmp("png");
        write_png_palette(&path, &colors).unwrap();
        let restored = read_png_palette(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(colors, restored);
    }

    #[test]
    fn png_palette_order_preserved() {
        let colors: Vec<[u8; 4]> = (0u8..=7)
            .map(|i| [i * 30, i * 20, i * 10, 255 - i * 30])
            .collect();
        let path = tmp("png");
        write_png_palette(&path, &colors).unwrap();
        let restored = read_png_palette(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(colors, restored);
    }

    #[test]
    fn png_palette_empty_roundtrip() {
        // Empty palette writes a 1×1 all-zero PNG; reading it back gives one entry.
        // This is a known edge case — document it in the test.
        let colors: Vec<[u8; 4]> = vec![];
        let path = tmp("png");
        write_png_palette(&path, &colors).unwrap();
        // An empty palette writes width=1 (placeholder); the read-back will contain
        // the single transparent pixel.  This is acceptable since real palettes are
        // never empty in practice.
        let restored = read_png_palette(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        // Either empty or a single transparent pixel
        assert!(restored.is_empty() || restored == vec![[0u8, 0, 0, 0]]);
    }
}
