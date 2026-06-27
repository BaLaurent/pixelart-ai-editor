//! Preview PNG generation for `canvas://preview.png` MCP resource.
//!
//! # Revision metadata
//!
//! The PNG byte stream itself does not embed the revision because the `image`
//! crate's `PngEncoder` does not expose a tEXt-chunk API in the public
//! interface.  Callers that need the current revision (e.g. the MCP resource
//! handler) should call [`drawkov_model::DocRead::revision`] separately and
//! include it in the resource response metadata.

use std::io::Cursor;

use image::{DynamicImage, ImageFormat};

use drawkov_model::Document;

use crate::composite::composite_frame_raw;

// ─── Public API ────────────────────────────────────────────────────────────

/// Composite `frame_idx` and encode the result as a PNG byte vector.
///
/// Returns an all-transparent PNG for out-of-bounds `frame_idx`.  PNG encoding
/// is infallible for valid `RgbaImage` dimensions.
///
/// **Revision**: callers should pair this with `doc.revision()` when
/// constructing the `canvas://preview.png` resource response.
pub fn preview_png(document: &Document, frame_idx: usize) -> Vec<u8> {
    let img = composite_frame_raw(document, frame_idx);
    encode_png(img)
}

/// Encode an `RgbaImage` to PNG bytes.
pub(crate) fn encode_png(img: image::RgbaImage) -> Vec<u8> {
    let mut buf = Vec::new();
    DynamicImage::ImageRgba8(img)
        .write_to(&mut Cursor::new(&mut buf), ImageFormat::Png)
        .expect("PNG encoding is infallible for a valid RgbaImage");
    buf
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use drawkov_model::{Cel, ColorMode, Document, Frame, Layer, Palette, PixelBuffer};
    use uuid::Uuid;

    fn simple_doc(pixel: [u8; 4]) -> Document {
        let fid = Uuid::new_v4();
        let lid = Uuid::new_v4();
        let mut buf = PixelBuffer::new(4, 4);
        buf.set(0, 0, pixel);
        Document {
            id: Uuid::new_v4(),
            name: "t".into(),
            width: 4,
            height: 4,
            color_mode: ColorMode::Rgba,
            active_frame: 0,
            active_layer: 0,
            layers: vec![Layer {
                id: lid,
                z_order: 0,
                name: "L".into(),
                opacity: 1.0,
                blend_mode: drawkov_model::BlendMode::Normal,
                visible: true,
                locked: false,
                group_id: None,
            }],
            frames: vec![Frame {
                id: fid,
                index: 0,
                duration_ms: 100,
            }],
            tags: vec![],
            cels: vec![Cel {
                id: Uuid::new_v4(),
                frame_id: fid,
                layer_id: lid,
                linked_cel_id: None,
                buffer: buf,
            }],
            palette: Palette {
                id: Uuid::new_v4(),
                name: "p".into(),
                indexed: false,
                colors: vec![],
            },
        }
    }

    #[test]
    fn preview_decodes_to_composite() {
        let doc = simple_doc([200, 100, 50, 255]);
        let bytes = preview_png(&doc, 0);

        // PNG magic bytes.
        assert_eq!(&bytes[..4], b"\x89PNG", "should start with PNG signature");

        // Decode back and verify the pixel.
        let decoded = image::load_from_memory(&bytes)
            .expect("must decode back")
            .into_rgba8();
        assert_eq!(decoded.dimensions(), (4, 4));
        assert_eq!(decoded.get_pixel(0, 0).0, [200, 100, 50, 255]);
        assert_eq!(decoded.get_pixel(1, 0).0, [0, 0, 0, 0]);
    }

    #[test]
    fn preview_out_of_bounds_frame_is_transparent_png() {
        let doc = simple_doc([255, 0, 0, 255]);
        let bytes = preview_png(&doc, 999);
        assert_eq!(&bytes[..4], b"\x89PNG");
        let decoded = image::load_from_memory(&bytes).unwrap().into_rgba8();
        for px in decoded.pixels() {
            assert_eq!(px.0, [0, 0, 0, 0]);
        }
    }

    #[test]
    fn preview_is_valid_png_roundtrip() {
        // Encode then decode — dimensions must be preserved.
        let doc = simple_doc([128, 64, 32, 200]);
        let bytes = preview_png(&doc, 0);
        let decoded = image::load_from_memory(&bytes).unwrap().into_rgba8();
        assert_eq!(decoded.dimensions(), (4, 4));
    }
}
