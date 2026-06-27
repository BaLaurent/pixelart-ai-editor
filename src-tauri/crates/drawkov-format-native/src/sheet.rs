//! Spritesheet export — horizontal strip PNG + JSON sidecar.
//!
//! Delegates compositing and layout to [`drawkov_render::spritesheet_image`],
//! then writes:
//!
//! - `<path>.png` — the spritesheet image (RGBA8, all frames as a horizontal strip).
//! - `<path>.json` — layout sidecar (frame positions, durations, tag ranges).
//!
//! # Sidecar JSON schema
//!
//! ```json
//! {
//!   "canvas_width": <u32>,
//!   "canvas_height": <u32>,
//!   "frame_width": <u32>,
//!   "frame_height": <u32>,
//!   "frames_per_row": <u32>,
//!   "frames": [
//!     { "index": <usize>, "x": <u32>, "y": <u32>, "duration_ms": <u32> }
//!   ],
//!   "tags": [
//!     { "name": "<string>", "from_frame": <usize>, "to_frame": <usize>,
//!       "direction": "forward" | "reverse" | "ping_pong" }
//!   ]
//! }
//! ```

use std::io::Cursor;
use std::path::Path;

use image::{DynamicImage, ImageFormat};
use serde::Serialize;

use drawkov_model::{DocRead, TagDirection};
use drawkov_render::spritesheet_image;

use crate::FormatError;

// ─── Sidecar types ───────────────────────────────────────────────────────────

#[derive(Serialize)]
struct SheetJson {
    canvas_width: u32,
    canvas_height: u32,
    frame_width: u32,
    frame_height: u32,
    frames_per_row: u32,
    frames: Vec<FrameJson>,
    tags: Vec<TagJson>,
}

#[derive(Serialize)]
struct FrameJson {
    index: usize,
    x: u32,
    y: u32,
    duration_ms: u32,
}

#[derive(Serialize)]
struct TagJson {
    name: String,
    from_frame: usize,
    to_frame: usize,
    direction: TagDirection,
}

// ─── Public API ──────────────────────────────────────────────────────────────

/// Export a spritesheet PNG and accompanying JSON sidecar.
///
/// - PNG is written to `path` (should have a `.png` extension).
/// - JSON is written to `path` with its extension replaced by `.json`.
///   If `path` has no extension the sidecar is `<path>.json`.
///
/// Returns `(png_path, json_path)` for convenience.
pub fn export_spritesheet(
    path: &Path,
    doc: &dyn DocRead,
) -> Result<(std::path::PathBuf, std::path::PathBuf), FormatError> {
    let doc_owned = doc.document_owned();
    let (img, meta) = spritesheet_image(&doc_owned);

    // PNG path = path as given; JSON sidecar = same stem + .json
    let png_path = path.to_path_buf();
    let json_path = path.with_extension("json");

    // Write PNG
    let mut png_bytes: Vec<u8> = Vec::new();
    DynamicImage::ImageRgba8(img).write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)?;
    std::fs::write(&png_path, &png_bytes)?;

    // Build and write sidecar JSON
    let sheet_json = SheetJson {
        canvas_width: meta.canvas_width,
        canvas_height: meta.canvas_height,
        frame_width: meta.frame_width,
        frame_height: meta.frame_height,
        frames_per_row: meta.frames_per_row,
        frames: meta
            .frames
            .iter()
            .map(|f| FrameJson {
                index: f.index,
                x: f.x,
                y: f.y,
                duration_ms: f.duration_ms,
            })
            .collect(),
        tags: meta
            .tags
            .iter()
            .map(|t| TagJson {
                name: t.name.clone(),
                from_frame: t.from_frame,
                to_frame: t.to_frame,
                direction: t.direction,
            })
            .collect(),
    };
    let json_bytes = serde_json::to_vec_pretty(&sheet_json)?;
    std::fs::write(&json_path, &json_bytes)?;

    Ok((png_path, json_path))
}

// ─── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use drawkov_model::{
        BlendMode, Cel, Color, ColorMode, CoreError, DocInfo, Document, Frame, FrameInfo, FrameTag,
        Layer, LayerInfo, Palette, PaletteInfo, PixelBuffer, Revision, TagDirection,
    };
    use serde::Deserialize;
    use uuid::Uuid;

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

    fn make_doc(frame_durations: &[u32], tags: Vec<FrameTag>) -> Document {
        let layer_id = Uuid::new_v4();
        let frames: Vec<Frame> = frame_durations
            .iter()
            .enumerate()
            .map(|(i, &ms)| Frame {
                id: Uuid::new_v4(),
                index: i,
                duration_ms: ms,
            })
            .collect();
        let cels: Vec<Cel> = frames
            .iter()
            .map(|f| {
                let mut buf = PixelBuffer::new(8, 8);
                buf.set(0, 0, [255, 0, 0, 255]);
                Cel {
                    id: Uuid::new_v4(),
                    frame_id: f.id,
                    layer_id,
                    linked_cel_id: None,
                    buffer: buf,
                }
            })
            .collect();

        Document {
            id: Uuid::new_v4(),
            name: "sheet-test".to_owned(),
            width: 8,
            height: 8,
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
            frames,
            tags,
            cels,
            palette: Palette {
                id: Uuid::new_v4(),
                name: "Default".to_owned(),
                indexed: false,
                colors: vec![],
            },
        }
    }

    // JSON schema mirror for assertions
    #[derive(Deserialize)]
    struct SheetJsonCheck {
        canvas_width: u32,
        canvas_height: u32,
        frame_width: u32,
        frame_height: u32,
        frames_per_row: u32,
        frames: Vec<FrameJsonCheck>,
        tags: Vec<TagJsonCheck>,
    }
    #[derive(Deserialize)]
    struct FrameJsonCheck {
        index: usize,
        x: u32,
        y: u32,
        duration_ms: u32,
    }
    #[derive(Deserialize, PartialEq, Debug)]
    #[serde(rename_all = "snake_case")]
    enum DirCheck {
        Forward,
        Reverse,
        PingPong,
    }
    #[derive(Deserialize)]
    struct TagJsonCheck {
        name: String,
        from_frame: usize,
        to_frame: usize,
        direction: DirCheck,
    }

    fn tmp_path(suffix: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("drw_sheet_{}.{}", Uuid::new_v4(), suffix))
    }

    /// Spritesheet JSON describes every frame with correct positions and durations.
    #[test]
    fn sheet_json_describes_all_frames() {
        let durations = vec![100u32, 200, 50];
        let doc = make_doc(&durations, vec![]);
        let png_path = tmp_path("png");

        let (_, json_path) = export_spritesheet(&png_path, &TestDoc(doc)).unwrap();

        let raw = std::fs::read_to_string(&json_path).unwrap();
        let _ = std::fs::remove_file(&png_path);
        let _ = std::fs::remove_file(&json_path);

        let j: SheetJsonCheck = serde_json::from_str(&raw).unwrap();

        assert_eq!(j.frames.len(), 3, "three frames");
        // Horizontal strip: frame_width = 8, frame_height = 8
        assert_eq!(j.frame_width, 8);
        assert_eq!(j.frame_height, 8);
        assert_eq!(j.canvas_height, 8);
        assert_eq!(j.canvas_width, 24); // 3 × 8
        assert_eq!(j.frames_per_row, 3);

        // Frames sorted by index; each at y=0 and x = index * frame_width
        let mut sorted = j.frames;
        sorted.sort_by_key(|f| f.index);
        for (i, f) in sorted.iter().enumerate() {
            assert_eq!(f.index, i, "frame index");
            assert_eq!(f.x, (i as u32) * 8, "frame x");
            assert_eq!(f.y, 0, "frame y");
            assert_eq!(f.duration_ms, durations[i], "frame duration_ms");
        }
    }

    /// Spritesheet JSON describes every tag correctly.
    #[test]
    fn sheet_json_describes_all_tags() {
        let tags = vec![
            FrameTag {
                id: Uuid::new_v4(),
                name: "idle".to_owned(),
                from_frame: 0,
                to_frame: 1,
                direction: TagDirection::Forward,
            },
            FrameTag {
                id: Uuid::new_v4(),
                name: "run".to_owned(),
                from_frame: 2,
                to_frame: 3,
                direction: TagDirection::PingPong,
            },
        ];
        let doc = make_doc(&[100, 100, 100, 100], tags);
        let png_path = tmp_path("png");

        let (_, json_path) = export_spritesheet(&png_path, &TestDoc(doc)).unwrap();

        let raw = std::fs::read_to_string(&json_path).unwrap();
        let _ = std::fs::remove_file(&png_path);
        let _ = std::fs::remove_file(&json_path);

        let j: SheetJsonCheck = serde_json::from_str(&raw).unwrap();
        assert_eq!(j.tags.len(), 2);

        let idle = j.tags.iter().find(|t| t.name == "idle").unwrap();
        assert_eq!(idle.from_frame, 0);
        assert_eq!(idle.to_frame, 1);
        assert_eq!(idle.direction, DirCheck::Forward);

        let run = j.tags.iter().find(|t| t.name == "run").unwrap();
        assert_eq!(run.from_frame, 2);
        assert_eq!(run.to_frame, 3);
        assert_eq!(run.direction, DirCheck::PingPong);
    }

    /// PNG dimensions match the layout metadata.
    #[test]
    fn sheet_png_dimensions_match_json() {
        let doc = make_doc(&[100, 200], vec![]);
        let png_path = tmp_path("png");

        let (png_out, json_path) = export_spritesheet(&png_path, &TestDoc(doc)).unwrap();

        let raw = std::fs::read_to_string(&json_path).unwrap();
        let img = image::open(&png_out).unwrap();
        let _ = std::fs::remove_file(&png_out);
        let _ = std::fs::remove_file(&json_path);

        let j: SheetJsonCheck = serde_json::from_str(&raw).unwrap();
        assert_eq!(img.width(), j.canvas_width);
        assert_eq!(img.height(), j.canvas_height);
    }
}
