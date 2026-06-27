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
}
