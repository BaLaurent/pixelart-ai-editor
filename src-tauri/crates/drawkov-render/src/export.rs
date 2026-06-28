//! In-memory byte exporters: PNG frames, spritesheet PNG, and animated GIF.
//!
//! All functions return owned `Vec<u8>` and never touch the filesystem.
//! The filesystem write lives in `drawkov-mcp/src/tools/export.rs`.

use image::{imageops::FilterType, RgbaImage};

use drawkov_model::Document;

use crate::composite::composite_frame_raw;
use crate::preview::encode_png;
use crate::sheet::spritesheet_image;

// ─── Helpers ───────────────────────────────────────────────────────────────

/// Scale `img` by integer `scale` using nearest-neighbour resampling.
///
/// `scale` is clamped to ≥ 1.  When `scale == 1` the image is returned
/// without copying.
fn scale_image(img: RgbaImage, scale: u32) -> RgbaImage {
    let scale = scale.max(1);
    if scale == 1 {
        return img;
    }
    let (w, h) = (img.width() * scale, img.height() * scale);
    image::imageops::resize(&img, w, h, FilterType::Nearest)
}

// ─── Public API ────────────────────────────────────────────────────────────

/// Composite `frame` (by doc-Vec index) and PNG-encode at integer `scale`.
///
/// `scale` is clamped to ≥ 1.  Returns an all-transparent PNG for an
/// out-of-bounds `frame` index.
pub fn png_bytes(doc: &Document, frame: usize, scale: u32) -> Vec<u8> {
    let img = composite_frame_raw(doc, frame);
    let img = scale_image(img, scale);
    encode_png(img)
}

/// Composite all frames into a horizontal-strip spritesheet and PNG-encode
/// at integer `scale`.
///
/// Returns a zero-dimension PNG if the document has no frames.
pub fn spritesheet_png_bytes(doc: &Document, scale: u32) -> Vec<u8> {
    let (img, _meta) = spritesheet_image(doc);
    let img = scale_image(img, scale);
    encode_png(img)
}

/// Encode all document frames as an in-memory animated GIF.
///
/// Frames are sorted by `frame.index` before encoding.  Per-frame
/// `duration_ms` is used as the delay when non-zero; otherwise `fps` (frames
/// per second, clamped to ≥ 1) is used to derive a uniform centisecond delay.
/// GIF delay units are centiseconds (1/100 s).
///
/// Colour reduction uses NeuQuant via `gif::Frame::from_rgba_speed` (speed=10).
///
/// Returns valid GIF bytes even for a zero-frame document (1-frame transparent
/// placeholder) to keep output parseable.
pub fn gif_bytes(doc: &Document, scale: u32, fps: u16) -> Vec<u8> {
    let scale = scale.max(1);
    let fps = fps.max(1);
    let uniform_delay_cs: u16 = (100 / fps).max(1); // centiseconds

    let scaled_w = (doc.width * scale).min(u16::MAX as u32) as u16;
    let scaled_h = (doc.height * scale).min(u16::MAX as u32) as u16;

    let mut buf: Vec<u8> = Vec::new();

    let mut enc = gif::Encoder::new(&mut buf, scaled_w, scaled_h, &[])
        .expect("GIF encoder init is infallible for a Vec<u8> writer");
    enc.set_repeat(gif::Repeat::Infinite)
        .expect("set_repeat is infallible");

    // Sort frames by frame.index to guarantee canonical ordering.
    let mut sorted_frames = doc.frames.clone();
    sorted_frames.sort_by_key(|f| f.index);

    if sorted_frames.is_empty() {
        // Emit one transparent placeholder frame so the GIF header is valid.
        let mut pixels = vec![0u8; scaled_w as usize * scaled_h as usize * 4];
        let mut frame = gif::Frame::from_rgba_speed(scaled_w, scaled_h, &mut pixels, 10);
        frame.delay = uniform_delay_cs;
        enc.write_frame(&frame)
            .expect("GIF write_frame is infallible for a Vec<u8> writer");
        drop(enc);
        return buf;
    }

    for (sort_idx, frame_meta) in sorted_frames.iter().enumerate() {
        // Look up the doc-Vec index by frame id so composite_frame_raw
        // receives the correct index into doc.frames.  Fallback to sort_idx
        // is defensive-only; frame ids always match.
        let doc_vec_idx = doc
            .frames
            .iter()
            .position(|f| f.id == frame_meta.id)
            .unwrap_or(sort_idx);

        let img = composite_frame_raw(doc, doc_vec_idx);
        let img = scale_image(img, scale);

        let mut pixels = img.into_raw();
        let mut gif_frame = gif::Frame::from_rgba_speed(scaled_w, scaled_h, &mut pixels, 10);

        // Prefer per-frame duration; fall back to fps-derived uniform delay.
        gif_frame.delay = if frame_meta.duration_ms > 0 {
            (frame_meta.duration_ms / 10) as u16
        } else {
            uniform_delay_cs
        };

        enc.write_frame(&gif_frame)
            .expect("GIF write_frame is infallible for a Vec<u8> writer");
    }

    drop(enc);
    buf
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use drawkov_model::{BlendMode, Cel, ColorMode, Document, Frame, Layer, Palette, PixelBuffer};
    use uuid::Uuid;

    /// Build a minimal multi-frame document with `n` frames, each 4×4 px.
    fn multi_frame_doc(n: usize) -> Document {
        let lid = Uuid::new_v4();
        let layer = Layer {
            id: lid,
            z_order: 0,
            name: "L".into(),
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            visible: true,
            locked: false,
            group_id: None,
        };

        let mut frames = Vec::with_capacity(n);
        let mut cels = Vec::with_capacity(n);

        for i in 0..n {
            let fid = Uuid::new_v4();
            frames.push(Frame {
                id: fid,
                index: i,
                duration_ms: 100 + i as u32 * 50, // varied durations
            });
            let mut buf = PixelBuffer::new(4, 4);
            // Paint one pixel per frame so frames differ visually.
            buf.set(i as u32 % 4, 0, [200, 100, 50, 255]);
            cels.push(Cel {
                id: Uuid::new_v4(),
                frame_id: fid,
                layer_id: lid,
                linked_cel_id: None,
                buffer: buf,
            });
        }

        Document {
            id: Uuid::new_v4(),
            name: "test".into(),
            width: 4,
            height: 4,
            color_mode: ColorMode::Rgba,
            active_frame: 0,
            active_layer: 0,
            layers: vec![layer],
            frames,
            tags: vec![],
            cels,
            palette: Palette {
                id: Uuid::new_v4(),
                name: "p".into(),
                indexed: false,
                colors: vec![],
            },
        }
    }

    #[test]
    fn png_bytes_has_png_magic() {
        let doc = multi_frame_doc(3);
        let bytes = png_bytes(&doc, 0, 1);
        assert!(!bytes.is_empty(), "png_bytes must return non-empty bytes");
        assert_eq!(
            &bytes[..8],
            b"\x89PNG\r\n\x1a\n",
            "must start with PNG magic"
        );
    }

    #[test]
    fn png_bytes_scaled() {
        let doc = multi_frame_doc(2);
        // scale=2 → 8×8, scale=1 → 4×4; both must be valid PNGs
        let b1 = png_bytes(&doc, 0, 1);
        let b2 = png_bytes(&doc, 0, 2);
        assert_eq!(&b1[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&b2[..8], b"\x89PNG\r\n\x1a\n");
        // Scaled PNG must be larger (more pixel data).
        assert!(
            b2.len() >= b1.len(),
            "scaled PNG should be at least as large"
        );
    }

    #[test]
    fn spritesheet_png_bytes_has_png_magic() {
        let doc = multi_frame_doc(3);
        let bytes = spritesheet_png_bytes(&doc, 1);
        assert!(
            !bytes.is_empty(),
            "spritesheet_png_bytes must return non-empty bytes"
        );
        assert_eq!(
            &bytes[..8],
            b"\x89PNG\r\n\x1a\n",
            "must start with PNG magic"
        );
    }

    #[test]
    fn gif_bytes_has_gif_header() {
        let doc = multi_frame_doc(3);
        let bytes = gif_bytes(&doc, 1, 10);
        assert!(!bytes.is_empty(), "gif_bytes must return non-empty bytes");
        // GIF89a or GIF87a header
        assert!(
            bytes.starts_with(b"GIF89a") || bytes.starts_with(b"GIF87a"),
            "must start with GIF header, got {:?}",
            &bytes[..6.min(bytes.len())]
        );
    }

    #[test]
    fn gif_bytes_empty_doc_still_valid() {
        let doc = multi_frame_doc(0);
        let bytes = gif_bytes(&doc, 1, 10);
        assert!(!bytes.is_empty());
        assert!(bytes.starts_with(b"GIF89a") || bytes.starts_with(b"GIF87a"));
    }

    #[test]
    fn png_bytes_roundtrips_dimensions_and_pixel() {
        use image::GenericImageView;
        let doc = multi_frame_doc(3);

        // Frame 0 paints pixel (0,0) = [200,100,50,255].
        let img = image::load_from_memory(&png_bytes(&doc, 0, 1)).expect("decode png");
        assert_eq!(img.dimensions(), (4, 4), "1x scale -> native 4x4");
        assert_eq!(
            img.get_pixel(0, 0).0,
            [200, 100, 50, 255],
            "painted pixel survives the PNG round-trip"
        );

        // scale=2 -> 8x8, the painted pixel becomes a 2x2 nearest-neighbour block.
        let img2 = image::load_from_memory(&png_bytes(&doc, 0, 2)).expect("decode scaled png");
        assert_eq!(img2.dimensions(), (8, 8), "2x scale -> 8x8");
        assert_eq!(img2.get_pixel(0, 0).0, [200, 100, 50, 255]);
        assert_eq!(
            img2.get_pixel(1, 1).0,
            [200, 100, 50, 255],
            "nearest-neighbour upscales the painted pixel"
        );
    }

    #[test]
    fn spritesheet_png_roundtrips_to_horizontal_strip() {
        use image::GenericImageView;
        let doc = multi_frame_doc(3);
        let img = image::load_from_memory(&spritesheet_png_bytes(&doc, 1)).expect("decode sheet");
        // 3 frames of 4px wide laid out left-to-right.
        assert_eq!(img.dimensions(), (12, 4), "3 frames x 4px wide strip");
        // Frame i paints pixel (i, 0); in the strip frame i begins at x = i*4.
        assert_eq!(img.get_pixel(0, 0).0, [200, 100, 50, 255], "frame 0 pixel");
        assert_eq!(
            img.get_pixel(5, 0).0,
            [200, 100, 50, 255],
            "frame 1 pixel at strip x=5"
        );
        assert_eq!(
            img.get_pixel(10, 0).0,
            [200, 100, 50, 255],
            "frame 2 pixel at strip x=10"
        );
    }

    #[test]
    fn gif_bytes_decodes_to_all_frames() {
        let doc = multi_frame_doc(3);
        let bytes = gif_bytes(&doc, 1, 10);
        let mut decoder = gif::DecodeOptions::new()
            .read_info(std::io::Cursor::new(bytes))
            .expect("read gif info");
        let mut count = 0;
        while decoder.read_next_frame().expect("decode frame").is_some() {
            count += 1;
        }
        assert_eq!(count, 3, "GIF must contain all 3 frames");
    }
}
