//! PNG import / export.
//!
//! - [`import_png`] — load a PNG as a single-layer, single-frame `Document`.
//! - [`export_png`] — composite a document frame (all visible layers) and write
//!   as a PNG at an integer pixel scale (nearest-neighbour for pixel art).

use std::io::Cursor;
use std::path::Path;

use image::{DynamicImage, ImageFormat, RgbaImage};
use uuid::Uuid;

use drawkov_model::{
    BlendMode, Cel, ColorMode, DocRead, Document, Frame, Layer, Palette, PixelBuffer,
};
use drawkov_render::composite_frame;

use crate::FormatError;

// ─── Public API ──────────────────────────────────────────────────────────────

/// Import a PNG file as a single-layer, single-frame `Document`.
///
/// - Document dimensions match the PNG dimensions exactly.
/// - Colour mode is always `Rgba`.
/// - Document `name` is the file stem; falls back to `"imported"`.
/// - Transparent pixels (`[0,0,0,0]`) are not stored in the sparse buffer.
pub fn import_png(path: &Path) -> Result<Document, FormatError> {
    let img = image::open(path)?.into_rgba8();
    let (width, height) = (img.width(), img.height());

    let layer_id = Uuid::new_v4();
    let frame_id = Uuid::new_v4();

    // Build a sparse PixelBuffer from the decoded RGBA image.
    let mut buf = PixelBuffer::new(width, height);
    for y in 0..height {
        for x in 0..width {
            let px = img.get_pixel(x, y);
            let rgba = [px[0], px[1], px[2], px[3]];
            if rgba != [0u8, 0, 0, 0] {
                buf.set(x, y, rgba);
            }
        }
    }

    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("imported")
        .to_owned();

    Ok(Document {
        id: Uuid::new_v4(),
        name,
        width,
        height,
        color_mode: ColorMode::Rgba,
        active_frame: 0,
        active_layer: 0,
        layers: vec![Layer {
            id: layer_id,
            z_order: 0,
            name: "Layer 1".to_owned(),
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            visible: true,
            locked: false,
            group_id: None,
        }],
        frames: vec![Frame {
            id: frame_id,
            index: 0,
            duration_ms: 100,
        }],
        tags: vec![],
        cels: vec![Cel {
            id: Uuid::new_v4(),
            frame_id,
            layer_id,
            linked_cel_id: None,
            buffer: buf,
        }],
        palette: Palette {
            id: Uuid::new_v4(),
            name: "Default".to_owned(),
            indexed: false,
            colors: vec![],
        },
    })
}

/// Decode an image file and fit it into a `width × height` [`PixelBuffer`] for
/// importing as a new layer in an existing document.
///
/// - The source is downscaled (nearest-neighbour, preserving aspect ratio) only
///   when it is larger than the canvas; it is never upscaled.
/// - The (possibly scaled) image is centred within the canvas; any overflow is
///   clipped.
/// - Fully-transparent source pixels (`alpha == 0`) are skipped.
/// - In RGBA mode pixels are stored verbatim. In indexed mode each opaque pixel
///   is mapped to the nearest palette entry by squared RGB distance and stored as
///   an encoded index; an empty palette is rejected.
pub fn import_image_layer_buffer(
    path: &Path,
    width: u32,
    height: u32,
    color_mode: ColorMode,
    palette: &[[u8; 4]],
) -> Result<PixelBuffer, FormatError> {
    if width == 0 || height == 0 {
        return Err(FormatError::Corrupt("document has zero dimensions".into()));
    }
    if color_mode == ColorMode::Indexed && palette.is_empty() {
        return Err(FormatError::Corrupt(
            "cannot import into an indexed document with an empty palette".into(),
        ));
    }

    let img = image::open(path)?.into_rgba8();
    let (iw, ih) = (img.width(), img.height());

    // Downscale-only fit, preserving aspect ratio.
    let fitted = if iw > width || ih > height {
        let scale = (width as f64 / iw as f64).min(height as f64 / ih as f64);
        let nw = ((iw as f64 * scale).floor() as u32).max(1);
        let nh = ((ih as f64 * scale).floor() as u32).max(1);
        image::imageops::resize(&img, nw, nh, image::imageops::FilterType::Nearest)
    } else {
        img
    };
    let (pw, ph) = (fitted.width(), fitted.height());

    // Centre the (possibly scaled) image within the canvas.
    let ox = width.saturating_sub(pw) / 2;
    let oy = height.saturating_sub(ph) / 2;

    let mut buf = PixelBuffer::new(width, height);
    for y in 0..ph {
        let cy = oy + y;
        if cy >= height {
            break;
        }
        for x in 0..pw {
            let cx = ox + x;
            if cx >= width {
                continue;
            }
            let px = fitted.get_pixel(x, y).0;
            if px[3] == 0 {
                continue;
            }
            let raw = match color_mode {
                ColorMode::Rgba => px,
                ColorMode::Indexed => {
                    drawkov_model::encode_index(nearest_palette_index(px, palette))
                }
            };
            buf.set(cx, cy, raw);
        }
    }
    Ok(buf)
}

/// Index of the palette entry closest to `px` by squared RGB distance.
/// Assumes a non-empty palette.
fn nearest_palette_index(px: [u8; 4], palette: &[[u8; 4]]) -> u16 {
    let mut best = 0u16;
    let mut best_dist = u32::MAX;
    for (i, c) in palette.iter().enumerate() {
        let dr = px[0] as i32 - c[0] as i32;
        let dg = px[1] as i32 - c[1] as i32;
        let db = px[2] as i32 - c[2] as i32;
        let dist = (dr * dr + dg * dg + db * db) as u32;
        if dist < best_dist {
            best_dist = dist;
            best = i as u16;
        }
    }
    best
}

/// Composite `frame_idx` and write as a PNG at `scale`× pixel size.
///
/// Uses nearest-neighbour scaling (correct for pixel art).
/// `scale` must be ≥ 1.
pub fn export_png(
    path: &Path,
    doc: &dyn DocRead,
    frame_idx: usize,
    scale: u32,
) -> Result<(), FormatError> {
    assert!(scale >= 1, "export_png: scale must be ≥ 1");

    let document = doc.document_owned();
    let composited = composite_frame(&document, frame_idx, None);
    let output: RgbaImage = if scale == 1 {
        composited
    } else {
        let (nw, nh) = (composited.width() * scale, composited.height() * scale);
        image::imageops::resize(&composited, nw, nh, image::imageops::FilterType::Nearest)
    };

    let mut buf: Vec<u8> = Vec::new();
    DynamicImage::ImageRgba8(output).write_to(&mut Cursor::new(&mut buf), ImageFormat::Png)?;
    std::fs::write(path, &buf)?;
    Ok(())
}

// ─── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use drawkov_model::{
        BlendMode, Cel, Color, ColorMode, CoreError, DocInfo, Document, Frame, FrameInfo, Layer,
        LayerInfo, Palette, PaletteInfo, PixelBuffer, Revision,
    };
    use uuid::Uuid;

    // Minimal DocRead wrapper
    struct TestDoc(Document);

    impl DocRead for TestDoc {
        fn info(&self) -> DocInfo {
            DocInfo::from_document(&self.0, 0)
        }
        fn revision(&self) -> Revision {
            0
        }
        fn layers(&self) -> Vec<LayerInfo> {
            self.0.layers.iter().map(LayerInfo::from_layer).collect()
        }
        fn frames(&self) -> Vec<FrameInfo> {
            self.0.frames.iter().map(FrameInfo::from_frame).collect()
        }
        fn palette(&self) -> PaletteInfo {
            PaletteInfo::from_palette(&self.0.palette)
        }
        fn get_pixels(&self, _x: u32, _y: u32, _w: u32, _h: u32) -> Result<Vec<Color>, CoreError> {
            Ok(vec![])
        }
        fn document_owned(&self) -> Document {
            self.0.clone()
        }
    }

    fn make_single_layer_doc(width: u32, height: u32) -> Document {
        let layer_id = Uuid::new_v4();
        let frame_id = Uuid::new_v4();
        Document {
            id: Uuid::new_v4(),
            name: "test".to_owned(),
            width,
            height,
            color_mode: ColorMode::Rgba,
            active_frame: 0,
            active_layer: 0,
            layers: vec![Layer {
                id: layer_id,
                z_order: 0,
                name: "L".to_owned(),
                opacity: 1.0,
                blend_mode: BlendMode::Normal,
                visible: true,
                locked: false,
                group_id: None,
            }],
            frames: vec![Frame {
                id: frame_id,
                index: 0,
                duration_ms: 100,
            }],
            tags: vec![],
            cels: vec![Cel {
                id: Uuid::new_v4(),
                frame_id,
                layer_id,
                linked_cel_id: None,
                buffer: PixelBuffer::new(width, height),
            }],
            palette: Palette {
                id: Uuid::new_v4(),
                name: "Default".to_owned(),
                indexed: false,
                colors: vec![],
            },
        }
    }

    fn write_test_png(img: &RgbaImage) -> Vec<u8> {
        let mut buf = Vec::new();
        DynamicImage::ImageRgba8(img.clone())
            .write_to(&mut Cursor::new(&mut buf), ImageFormat::Png)
            .unwrap();
        buf
    }

    #[test]
    fn import_is_pixel_exact() {
        let mut src = RgbaImage::new(2, 2);
        src.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
        src.put_pixel(1, 0, image::Rgba([0, 255, 0, 128]));
        src.put_pixel(0, 1, image::Rgba([0, 0, 255, 64]));
        src.put_pixel(1, 1, image::Rgba([10, 20, 30, 1]));

        let tmp_path = std::env::temp_dir().join(format!("drw_import_{}.png", Uuid::new_v4()));
        std::fs::write(&tmp_path, write_test_png(&src)).unwrap();

        let doc = import_png(&tmp_path).unwrap();
        let _ = std::fs::remove_file(&tmp_path);

        assert_eq!(doc.width, 2);
        assert_eq!(doc.height, 2);
        assert_eq!(doc.cels.len(), 1);

        let cel = &doc.cels[0];
        assert_eq!(cel.buffer.get(0, 0), Some([255, 0, 0, 255]));
        assert_eq!(cel.buffer.get(1, 0), Some([0, 255, 0, 128]));
        assert_eq!(cel.buffer.get(0, 1), Some([0, 0, 255, 64]));
        assert_eq!(cel.buffer.get(1, 1), Some([10, 20, 30, 1]));
    }

    #[test]
    fn import_transparent_pixel_not_stored() {
        let mut src = RgbaImage::new(2, 2);
        src.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
        // (1,0), (0,1), (1,1) remain [0,0,0,0]

        let tmp_path =
            std::env::temp_dir().join(format!("drw_import_transp_{}.png", Uuid::new_v4()));
        std::fs::write(&tmp_path, write_test_png(&src)).unwrap();

        let doc = import_png(&tmp_path).unwrap();
        let _ = std::fs::remove_file(&tmp_path);

        let cel = &doc.cels[0];
        assert_eq!(cel.buffer.get(0, 0), Some([255, 0, 0, 255]));
        assert_eq!(cel.buffer.get(1, 0), None); // transparent not stored
    }

    #[test]
    fn export_scale_1_pixel_exact() {
        // Single opaque red pixel at (0,0) in a 2×2 canvas
        let mut doc = make_single_layer_doc(2, 2);
        doc.cels[0].buffer.set(0, 0, [255, 0, 0, 255]);

        let path = std::env::temp_dir().join(format!("drw_export1_{}.png", Uuid::new_v4()));
        export_png(&path, &TestDoc(doc), 0, 1).unwrap();

        let img = image::open(&path).unwrap().into_rgba8();
        let _ = std::fs::remove_file(&path);

        assert_eq!(img.width(), 2);
        assert_eq!(img.height(), 2);
        let p = img.get_pixel(0, 0);
        assert_eq!([p[0], p[1], p[2], p[3]], [255, 0, 0, 255]);
        // Rest should be transparent
        let q = img.get_pixel(1, 1);
        assert_eq!(q[3], 0);
    }

    #[test]
    fn export_scale_n_multiplies_dimensions() {
        let doc = make_single_layer_doc(4, 3);
        let path = std::env::temp_dir().join(format!("drw_exportN_{}.png", Uuid::new_v4()));
        export_png(&path, &TestDoc(doc), 0, 3).unwrap();

        let img = image::open(&path).unwrap();
        let _ = std::fs::remove_file(&path);

        assert_eq!(img.width(), 12); // 4 × 3
        assert_eq!(img.height(), 9); // 3 × 3
    }

    #[test]
    fn export_scale_2_nearest_neighbour_solid() {
        // Fill an entire 2×2 canvas red, scale ×2, verify all 4×4 pixels are red.
        let mut doc = make_single_layer_doc(2, 2);
        for y in 0..2u32 {
            for x in 0..2u32 {
                doc.cels[0].buffer.set(x, y, [200, 50, 10, 255]);
            }
        }

        let path = std::env::temp_dir().join(format!("drw_export2nn_{}.png", Uuid::new_v4()));
        export_png(&path, &TestDoc(doc), 0, 2).unwrap();

        let img = image::open(&path).unwrap().into_rgba8();
        let _ = std::fs::remove_file(&path);

        assert_eq!(img.width(), 4);
        assert_eq!(img.height(), 4);
        for y in 0..4u32 {
            for x in 0..4u32 {
                let p = img.get_pixel(x, y);
                assert_eq!(
                    [p[0], p[1], p[2], p[3]],
                    [200, 50, 10, 255],
                    "pixel ({x},{y})"
                );
            }
        }
    }

    #[test]
    fn import_image_layer_centres_smaller_image() {
        // 2×2 image, single red pixel at (0,0), into a 4×4 RGBA canvas.
        let mut src = RgbaImage::new(2, 2);
        src.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));

        let tmp = std::env::temp_dir().join(format!("drw_iml_centre_{}.png", Uuid::new_v4()));
        std::fs::write(&tmp, write_test_png(&src)).unwrap();

        let buf = import_image_layer_buffer(&tmp, 4, 4, ColorMode::Rgba, &[]).unwrap();
        let _ = std::fs::remove_file(&tmp);

        // ox = oy = (4 - 2) / 2 = 1 → source (0,0) lands at (1,1).
        assert_eq!(buf.dims(), (4, 4));
        assert_eq!(buf.get(1, 1), Some([255, 0, 0, 255]));
        assert_eq!(buf.get(0, 0), None);
        assert_eq!(buf.get(3, 3), None);
    }

    #[test]
    fn import_image_layer_downscales_larger_image() {
        // 4×4 solid image into a 2×2 canvas → downscaled (nearest) to fill it.
        let mut src = RgbaImage::new(4, 4);
        for y in 0..4u32 {
            for x in 0..4u32 {
                src.put_pixel(x, y, image::Rgba([10, 200, 30, 255]));
            }
        }

        let tmp = std::env::temp_dir().join(format!("drw_iml_down_{}.png", Uuid::new_v4()));
        std::fs::write(&tmp, write_test_png(&src)).unwrap();

        let buf = import_image_layer_buffer(&tmp, 2, 2, ColorMode::Rgba, &[]).unwrap();
        let _ = std::fs::remove_file(&tmp);

        assert_eq!(buf.dims(), (2, 2));
        for y in 0..2u32 {
            for x in 0..2u32 {
                assert_eq!(buf.get(x, y), Some([10, 200, 30, 255]), "pixel ({x},{y})");
            }
        }
    }

    #[test]
    fn import_image_layer_maps_to_nearest_palette_index() {
        // Source is bright red; palette = [black, red] → expect index 1.
        let mut src = RgbaImage::new(1, 1);
        src.put_pixel(0, 0, image::Rgba([250, 5, 5, 255]));

        let tmp = std::env::temp_dir().join(format!("drw_iml_idx_{}.png", Uuid::new_v4()));
        std::fs::write(&tmp, write_test_png(&src)).unwrap();

        let palette = [[0u8, 0, 0, 255], [255, 0, 0, 255]];
        let buf = import_image_layer_buffer(&tmp, 1, 1, ColorMode::Indexed, &palette).unwrap();
        let _ = std::fs::remove_file(&tmp);

        let raw = buf.get(0, 0).expect("opaque pixel stored");
        assert_eq!(drawkov_model::decode_index(raw), 1);
    }

    #[test]
    fn import_image_layer_rejects_empty_indexed_palette() {
        let tmp = std::env::temp_dir().join(format!("drw_iml_empty_{}.png", Uuid::new_v4()));
        std::fs::write(&tmp, write_test_png(&RgbaImage::new(1, 1))).unwrap();

        let res = import_image_layer_buffer(&tmp, 1, 1, ColorMode::Indexed, &[]);
        let _ = std::fs::remove_file(&tmp);
        assert!(res.is_err());
    }
}
