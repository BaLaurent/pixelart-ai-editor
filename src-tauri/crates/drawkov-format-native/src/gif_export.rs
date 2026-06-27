//! Animated GIF export.
//!
//! Composites every frame (all visible layers, no onion skin) and encodes
//! them as a looping animated GIF, honouring each frame's `duration_ms`.
//!
//! GIF delay is stored in centiseconds (1/100 s); the conversion is:
//! `delay = duration_ms / 10`.  A `duration_ms` of 0 yields delay 0, which
//! most renderers treat as "display immediately".
//!
//! Colour reduction uses NeuQuant via `gif::Frame::from_rgba_speed` (speed=10).
//! Each animation frame carries its own local palette (256-colour maximum per
//! frame) because sequential frames may differ significantly in palette.

use std::path::Path;

use drawkov_model::DocRead;
use drawkov_render::composite_frame;

use crate::FormatError;

// ─── Public API ──────────────────────────────────────────────────────────────

/// Export all document frames as an infinitely looping animated GIF.
///
/// Frames are composited in `frame.index` order.  Per-frame `duration_ms` is
/// converted to GIF centisecond delay units (÷ 10).
pub fn export_gif(path: &Path, doc: &dyn DocRead) -> Result<(), FormatError> {
    let document = doc.document_owned();
    let w = u16::try_from(document.width)
        .map_err(|_| FormatError::Gif(format!("canvas width {} exceeds u16", document.width)))?;
    let h = u16::try_from(document.height)
        .map_err(|_| FormatError::Gif(format!("canvas height {} exceeds u16", document.height)))?;

    // Sort frames by index — insertion order in the document may differ.
    let mut frames = document.frames.clone();
    frames.sort_by_key(|f| f.index);

    if frames.is_empty() {
        // Write a 1-frame zero-delay GIF to avoid an empty (invalid) file.
        let file = std::fs::File::create(path)?;
        let mut enc =
            gif::Encoder::new(file, w, h, &[]).map_err(|e| FormatError::Gif(e.to_string()))?;
        enc.set_repeat(gif::Repeat::Infinite)
            .map_err(|e| FormatError::Gif(e.to_string()))?;
        let mut pixels = vec![0u8; document.width as usize * document.height as usize * 4];
        let frame = gif::Frame::from_rgba_speed(w, h, &mut pixels, 10);
        enc.write_frame(&frame)
            .map_err(|e| FormatError::Gif(e.to_string()))?;
        return Ok(());
    }

    let file = std::fs::File::create(path)?;
    let mut enc =
        gif::Encoder::new(file, w, h, &[]).map_err(|e| FormatError::Gif(e.to_string()))?;
    enc.set_repeat(gif::Repeat::Infinite)
        .map_err(|e| FormatError::Gif(e.to_string()))?;

    for frame_meta in &frames {
        let composited = composite_frame(&document, frame_meta.index, None);
        // from_rgba_speed needs a &mut [u8] of RGBA pixels; obtain via into_raw().
        let mut pixels = composited.into_raw();
        let mut gif_frame = gif::Frame::from_rgba_speed(w, h, &mut pixels, 10);
        // GIF delay is in 1/100 s units (centiseconds).
        gif_frame.delay = (frame_meta.duration_ms / 10) as u16;
        enc.write_frame(&gif_frame)
            .map_err(|e| FormatError::Gif(e.to_string()))?;
    }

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

    fn make_doc_with_frames(durations: &[u32]) -> Document {
        let layer_id = Uuid::new_v4();
        let frames: Vec<Frame> = durations
            .iter()
            .enumerate()
            .map(|(i, &ms)| Frame {
                id: Uuid::new_v4(),
                index: i,
                duration_ms: ms,
            })
            .collect();
        let frame_ids: Vec<Uuid> = frames.iter().map(|f| f.id).collect();

        let cels: Vec<Cel> = frame_ids
            .iter()
            .map(|&fid| {
                let mut buf = PixelBuffer::new(4, 4);
                // Put a visible pixel so the quantizer has something to work with.
                buf.set(0, 0, [100, 150, 200, 255]);
                Cel {
                    id: Uuid::new_v4(),
                    frame_id: fid,
                    layer_id,
                    linked_cel_id: None,
                    buffer: buf,
                }
            })
            .collect();

        Document {
            id: Uuid::new_v4(),
            name: "gif-test".to_owned(),
            width: 4,
            height: 4,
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
            tags: vec![],
            cels,
            palette: Palette {
                id: Uuid::new_v4(),
                name: "Default".to_owned(),
                indexed: false,
                colors: vec![],
            },
        }
    }

    /// Decode a raw GIF byte slice and return (frame_count, delays_in_centiseconds).
    fn decode_gif_delays(data: &[u8]) -> (usize, Vec<u16>) {
        let mut decoder = gif::DecodeOptions::new();
        decoder.set_color_output(gif::ColorOutput::RGBA);
        let mut reader = decoder.read_info(std::io::Cursor::new(data)).unwrap();
        let mut delays = Vec::new();
        while let Some(frame) = reader.read_next_frame().unwrap() {
            delays.push(frame.delay);
        }
        let count = delays.len();
        (count, delays)
    }

    #[test]
    fn gif_frame_count_matches_document() {
        let doc = make_doc_with_frames(&[100, 200, 50]);
        let path = std::env::temp_dir().join(format!("drw_gif_count_{}.gif", Uuid::new_v4()));
        export_gif(&path, &TestDoc(doc)).unwrap();

        let data = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);

        let (count, _) = decode_gif_delays(&data);
        assert_eq!(count, 3, "GIF must contain exactly 3 frames");
    }

    /// GIF delays must match each frame's `duration_ms / 10` (centiseconds).
    #[test]
    fn gif_delays_match_durations() {
        let durations = vec![100u32, 200, 50, 1000];
        let doc = make_doc_with_frames(&durations);
        let path = std::env::temp_dir().join(format!("drw_gif_delay_{}.gif", Uuid::new_v4()));
        export_gif(&path, &TestDoc(doc)).unwrap();

        let data = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);

        let (_, delays) = decode_gif_delays(&data);
        let expected: Vec<u16> = durations.iter().map(|&ms| (ms / 10) as u16).collect();
        assert_eq!(
            delays, expected,
            "centisecond delays must match duration_ms/10"
        );
    }

    #[test]
    fn gif_empty_document_produces_valid_file() {
        let layer_id = Uuid::new_v4();
        let doc = Document {
            id: Uuid::new_v4(),
            name: "empty".to_owned(),
            width: 2,
            height: 2,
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
            frames: vec![],
            tags: vec![],
            cels: vec![],
            palette: Palette {
                id: Uuid::new_v4(),
                name: "Default".to_owned(),
                indexed: false,
                colors: vec![],
            },
        };

        let path = std::env::temp_dir().join(format!("drw_gif_empty_{}.gif", Uuid::new_v4()));
        export_gif(&path, &TestDoc(doc)).unwrap();
        assert!(std::fs::metadata(&path).unwrap().len() > 0);
        let _ = std::fs::remove_file(&path);
    }
}
