//! Spritesheet compositor — lays all animation frames into a horizontal strip.
//!
//! The resulting [`SheetMeta`] describes the layout fully so the `drawkov-format-native`
//! exporter can write headers, frame durations, and tag ranges without
//! re-compositing.
//!
//! # Layout
//!
//! Frames are arranged in a single row (horizontal strip) sorted by `frame.index`.
//! This is the conventional format for pixel-art export targets (Aseprite `.png`
//! sheets, Unity sprite atlases, Godot `SpriteFrames`).  The metadata includes
//! `frames_per_row` so consumers can reflow into a different grid if needed.

use image::RgbaImage;

use drawkov_model::{Document, TagDirection};

use crate::composite::composite_frame_raw;

// ─── SheetMeta ─────────────────────────────────────────────────────────────

/// Per-frame position in the spritesheet.
#[derive(Debug, Clone)]
pub struct SheetFrameMeta {
    /// Zero-based animation frame index (matches `Frame.index`).
    pub index: usize,
    /// Top-left x coordinate in the sheet image.
    pub x: u32,
    /// Top-left y coordinate in the sheet image (always 0 for a single-row strip).
    pub y: u32,
    /// Frame display duration in milliseconds.
    pub duration_ms: u32,
}

/// Per-tag animation range in the spritesheet.
#[derive(Debug, Clone)]
pub struct SheetTagMeta {
    /// Tag name.
    pub name: String,
    /// Inclusive start frame index.
    pub from_frame: usize,
    /// Inclusive end frame index.
    pub to_frame: usize,
    /// Playback direction.
    pub direction: TagDirection,
}

/// Spritesheet layout metadata, consumed by exporters and the MCP image layer.
#[derive(Debug, Clone)]
pub struct SheetMeta {
    /// Total width of the sheet image in pixels.
    pub canvas_width: u32,
    /// Total height of the sheet image in pixels.
    pub canvas_height: u32,
    /// Width of each frame cell.
    pub frame_width: u32,
    /// Height of each frame cell.
    pub frame_height: u32,
    /// Number of frame cells per row (= total frames for a single-row strip).
    pub frames_per_row: u32,
    /// Per-frame position and duration, sorted by frame index.
    pub frames: Vec<SheetFrameMeta>,
    /// Animation tag ranges.
    pub tags: Vec<SheetTagMeta>,
}

// ─── Public API ────────────────────────────────────────────────────────────

/// Composite all frames into a horizontal-strip spritesheet.
///
/// Frames are sorted by `frame.index` before layout so insertion order in the
/// document does not affect the sheet.  Returns a zero-sized image and empty
/// `SheetMeta` if the document has no frames.
pub fn spritesheet_image(document: &Document) -> (RgbaImage, SheetMeta) {
    if document.frames.is_empty() {
        let meta = SheetMeta {
            canvas_width: 0,
            canvas_height: 0,
            frame_width: document.width,
            frame_height: document.height,
            frames_per_row: 0,
            frames: vec![],
            tags: vec![],
        };
        return (RgbaImage::new(0, 0), meta);
    }

    // Sort frames by index to guarantee canonical left-to-right order.
    let mut sorted_frames: Vec<(usize, &drawkov_model::Frame)> =
        document.frames.iter().enumerate().collect();
    sorted_frames.sort_by_key(|(_, f)| f.index);

    let n = sorted_frames.len() as u32;
    let fw = document.width;
    let fh = document.height;
    let canvas_w = fw * n;
    let canvas_h = fh;

    let mut sheet = RgbaImage::new(canvas_w, canvas_h);
    let mut frame_metas = Vec::with_capacity(sorted_frames.len());

    for (sheet_col, (doc_idx, frame)) in sorted_frames.iter().enumerate() {
        let x_off = sheet_col as u32 * fw;
        // `composite_frame_raw` takes the document-Vec index, not frame.index.
        let img = composite_frame_raw(document, *doc_idx);

        for (px, py, p) in img.enumerate_pixels() {
            sheet.put_pixel(x_off + px, py, *p);
        }

        frame_metas.push(SheetFrameMeta {
            index: frame.index,
            x: x_off,
            y: 0,
            duration_ms: frame.duration_ms,
        });
    }

    let tags = document
        .tags
        .iter()
        .map(|t| SheetTagMeta {
            name: t.name.clone(),
            from_frame: t.from_frame,
            to_frame: t.to_frame,
            direction: t.direction,
        })
        .collect();

    let meta = SheetMeta {
        canvas_width: canvas_w,
        canvas_height: canvas_h,
        frame_width: fw,
        frame_height: fh,
        frames_per_row: n,
        frames: frame_metas,
        tags,
    };

    (sheet, meta)
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use drawkov_model::{
        Cel, ColorMode, Document, Frame, FrameTag, Layer, Palette, PixelBuffer, TagDirection,
    };
    use uuid::Uuid;

    fn two_frame_doc() -> Document {
        let fid0 = Uuid::new_v4();
        let fid1 = Uuid::new_v4();
        let lid = Uuid::new_v4();
        let mut buf0 = PixelBuffer::new(4, 4);
        let mut buf1 = PixelBuffer::new(4, 4);
        buf0.set(0, 0, [255, 0, 0, 255]); // frame 0: red at (0,0)
        buf1.set(0, 0, [0, 0, 255, 255]); // frame 1: blue at (0,0)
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
            frames: vec![
                Frame {
                    id: fid0,
                    index: 0,
                    duration_ms: 100,
                },
                Frame {
                    id: fid1,
                    index: 1,
                    duration_ms: 200,
                },
            ],
            tags: vec![FrameTag {
                id: Uuid::new_v4(),
                name: "run".into(),
                from_frame: 0,
                to_frame: 1,
                direction: TagDirection::Forward,
            }],
            cels: vec![
                Cel {
                    id: Uuid::new_v4(),
                    frame_id: fid0,
                    layer_id: lid,
                    linked_cel_id: None,
                    buffer: buf0,
                },
                Cel {
                    id: Uuid::new_v4(),
                    frame_id: fid1,
                    layer_id: lid,
                    linked_cel_id: None,
                    buffer: buf1,
                },
            ],
            palette: Palette {
                id: Uuid::new_v4(),
                name: "p".into(),
                indexed: false,
                colors: vec![],
            },
        }
    }

    #[test]
    fn sheet_dimensions() {
        let doc = two_frame_doc();
        let (img, meta) = spritesheet_image(&doc);
        assert_eq!(img.dimensions(), (8, 4), "2 frames × 4px wide = 8px total");
        assert_eq!(meta.canvas_width, 8);
        assert_eq!(meta.canvas_height, 4);
        assert_eq!(meta.frame_width, 4);
        assert_eq!(meta.frame_height, 4);
        assert_eq!(meta.frames_per_row, 2);
    }

    #[test]
    fn sheet_frame_pixels_in_correct_columns() {
        let doc = two_frame_doc();
        let (img, _) = spritesheet_image(&doc);
        // Frame 0 (red) occupies columns 0..3.
        assert_eq!(
            img.get_pixel(0, 0).0,
            [255, 0, 0, 255],
            "frame0 red at col 0"
        );
        // Frame 1 (blue) occupies columns 4..7.
        assert_eq!(
            img.get_pixel(4, 0).0,
            [0, 0, 255, 255],
            "frame1 blue at col 4"
        );
    }

    #[test]
    fn sheet_meta_frame_positions() {
        let doc = two_frame_doc();
        let (_, meta) = spritesheet_image(&doc);
        assert_eq!(meta.frames.len(), 2);
        assert_eq!(meta.frames[0].x, 0);
        assert_eq!(meta.frames[0].y, 0);
        assert_eq!(meta.frames[0].duration_ms, 100);
        assert_eq!(meta.frames[1].x, 4);
        assert_eq!(meta.frames[1].duration_ms, 200);
    }

    #[test]
    fn sheet_meta_tags() {
        let doc = two_frame_doc();
        let (_, meta) = spritesheet_image(&doc);
        assert_eq!(meta.tags.len(), 1);
        assert_eq!(meta.tags[0].name, "run");
        assert_eq!(meta.tags[0].from_frame, 0);
        assert_eq!(meta.tags[0].to_frame, 1);
        assert!(matches!(meta.tags[0].direction, TagDirection::Forward));
    }

    #[test]
    fn empty_doc_returns_zero_sheet() {
        let doc = Document {
            id: Uuid::new_v4(),
            name: "e".into(),
            width: 4,
            height: 4,
            color_mode: ColorMode::Rgba,
            active_frame: 0,
            active_layer: 0,
            layers: vec![],
            frames: vec![],
            tags: vec![],
            cels: vec![],
            palette: Palette {
                id: Uuid::new_v4(),
                name: "p".into(),
                indexed: false,
                colors: vec![],
            },
        };
        let (img, meta) = spritesheet_image(&doc);
        assert_eq!(img.dimensions(), (0, 0));
        assert!(meta.frames.is_empty());
    }
}
