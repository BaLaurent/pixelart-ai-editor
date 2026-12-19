//! Palette commands: SetPalette, SetColorIndex, RemapPalette.
//!
//! `RemapPalette` rewrites ALL indexed pixels across ALL cels so that a pixel
//! with old index `i` now stores index `mapping[i]`.  The full `doc.cels`
//! snapshot is stored in the history entry for correct undo.
//! Out-of-range mapping entries → `InvalidParams`.

use drawkov_model::{Color, ColorMode, CoreError, Document, Palette};

use crate::history::{MetaPatch, Patch};

// ─── SetPalette ────────────────────────────────────────────────────────────

pub fn apply_set_palette(
    doc: &mut Document,
    palette: Palette,
) -> Result<(Patch, Patch, u64), CoreError> {
    let inv = Patch::meta(MetaPatch::palette(doc.palette.clone()));
    doc.palette = palette;
    let dir = Patch::meta(MetaPatch::palette(doc.palette.clone()));
    Ok((inv, dir, 1))
}

// ─── SetColorIndex ─────────────────────────────────────────────────────────

/// Set the RGBA value of palette slot `index`.
pub fn apply_set_color_index(
    doc: &mut Document,
    index: u16,
    color: Color,
) -> Result<(Patch, Patch, u64), CoreError> {
    let idx = index as usize;
    if idx >= doc.palette.colors.len() {
        return Err(CoreError::InvalidParams(format!(
            "palette index {index} out of range (palette has {} entries)",
            doc.palette.colors.len()
        )));
    }

    let rgba = match color {
        Color::Rgba(r, g, b, a) => [r, g, b, a],
        Color::Index(i) => {
            // In a color-index context allow setting a slot to another slot's RGBA.
            let src = doc.palette.colors.get(i as usize).copied().ok_or_else(|| {
                CoreError::InvalidParams(format!("source palette index {i} out of range"))
            })?;
            src
        }
    };

    let inv = Patch::meta(MetaPatch::palette(doc.palette.clone()));
    doc.palette.colors[idx] = rgba;
    let dir = Patch::meta(MetaPatch::palette(doc.palette.clone()));
    Ok((inv, dir, 1))
}

// ─── RemapPalette ──────────────────────────────────────────────────────────

/// Remap all indexed pixels: a pixel with old index `i` is rewritten to
/// `mapping[i]`.
///
/// Only valid in `ColorMode::Indexed`.
/// All values in `mapping` must be valid palette indices.
pub fn apply_remap_palette(
    doc: &mut Document,
    mapping: Vec<u16>,
) -> Result<(Patch, Patch, u64), CoreError> {
    if doc.color_mode != ColorMode::Indexed {
        return Err(CoreError::InvalidParams(
            "RemapPalette is only valid in Indexed color mode".into(),
        ));
    }
    let n = doc.palette.colors.len();
    if mapping.len() != n {
        return Err(CoreError::InvalidParams(format!(
            "mapping length {} must equal palette size {n}",
            mapping.len()
        )));
    }
    for (i, &new_idx) in mapping.iter().enumerate() {
        if new_idx as usize >= n {
            return Err(CoreError::InvalidParams(format!(
                "mapping[{i}]={new_idx} is out of range (palette size {n})"
            )));
        }
    }

    // Snapshot before.
    let inv = Patch::meta(MetaPatch {
        doc: crate::history::DocSnap {
            cels: Some(doc.cels.clone()),
            palette: Some(doc.palette.clone()),
            ..Default::default()
        },
        ..Default::default()
    });

    // Rewrite all indexed pixels.
    let mut total_written = 0u64;
    for cel in &mut doc.cels {
        for (x, y, raw) in cel.buffer.iter_nonempty().collect::<Vec<_>>() {
            // In indexed mode the pixel is stored as [idx_lo, idx_hi, 0, 255].
            // A transparent pixel is [0,0,0,0] and means "empty", skip.
            let old_idx = drawkov_model::decode_index(raw);
            if old_idx as usize >= n {
                // Pixel index out of current palette range — leave unchanged.
                continue;
            }
            let new_idx = mapping[old_idx as usize];
            if new_idx != old_idx {
                let new_raw = drawkov_model::encode_index(new_idx);
                cel.buffer.set(x, y, new_raw);
                total_written += 1;
            }
        }
    }

    let dir = Patch::meta(MetaPatch {
        doc: crate::history::DocSnap {
            cels: Some(doc.cels.clone()),
            palette: Some(doc.palette.clone()),
            ..Default::default()
        },
        ..Default::default()
    });

    Ok((inv, dir, total_written))
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::apply_history_patch;
    use crate::state::EditorState;
    use drawkov_model::{BlendMode, Cel, Color, ColorMode, Frame, Layer, Palette, PixelBuffer};
    use uuid::Uuid;

    fn make_indexed_doc() -> Document {
        let layer = Layer {
            id: Uuid::new_v4(),
            z_order: 0,
            name: "L0".into(),
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            visible: true,
            locked: false,
            group_id: None,
        };
        let frame = Frame {
            id: Uuid::new_v4(),
            index: 0,
            duration_ms: 100,
        };
        let cel = Cel {
            id: Uuid::new_v4(),
            frame_id: frame.id,
            layer_id: layer.id,
            linked_cel_id: None,
            buffer: PixelBuffer::new(4, 4),
        };
        let palette = Palette {
            id: Uuid::new_v4(),
            name: "p".into(),
            indexed: true,
            // 4 entries
            colors: vec![
                [0, 0, 0, 0],     // 0 transparent
                [255, 0, 0, 255], // 1 red
                [0, 255, 0, 255], // 2 green
                [0, 0, 255, 255], // 3 blue
            ],
        };
        Document {
            id: Uuid::new_v4(),
            name: "t".into(),
            width: 4,
            height: 4,
            color_mode: ColorMode::Indexed,
            active_frame: 0,
            active_layer: 0,
            layers: vec![layer],
            frames: vec![frame],
            tags: vec![],
            cels: vec![cel],
            palette,
        }
    }

    fn make_rgba_doc() -> Document {
        let layer = Layer {
            id: Uuid::new_v4(),
            z_order: 0,
            name: "L0".into(),
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            visible: true,
            locked: false,
            group_id: None,
        };
        let frame = Frame {
            id: Uuid::new_v4(),
            index: 0,
            duration_ms: 100,
        };
        let cel = Cel {
            id: Uuid::new_v4(),
            frame_id: frame.id,
            layer_id: layer.id,
            linked_cel_id: None,
            buffer: PixelBuffer::new(4, 4),
        };
        Document {
            id: Uuid::new_v4(),
            name: "t".into(),
            width: 4,
            height: 4,
            color_mode: ColorMode::Rgba,
            active_frame: 0,
            active_layer: 0,
            layers: vec![layer],
            frames: vec![frame],
            tags: vec![],
            cels: vec![cel],
            palette: Palette {
                id: Uuid::new_v4(),
                name: "p".into(),
                indexed: false,
                colors: vec![[255, 0, 0, 255], [0, 255, 0, 255]],
            },
        }
    }

    // TC-PAL-01: SetPalette replaces.
    #[test]
    fn set_palette() {
        let mut doc = make_rgba_doc();
        let new_pal = Palette {
            id: Uuid::new_v4(),
            name: "new".into(),
            indexed: false,
            colors: vec![],
        };
        let (inv, _, _) = apply_set_palette(&mut doc, new_pal.clone()).unwrap();
        assert_eq!(doc.palette.name, "new");
        // Undo restores.
        let mut editor = EditorState::default();
        apply_history_patch(&mut doc, &mut editor, &inv).unwrap();
        assert_ne!(doc.palette.name, "new");
    }

    // TC-PAL-02: SetColorIndex updates slot.
    #[test]
    fn set_color_index() {
        let mut doc = make_rgba_doc();
        apply_set_color_index(&mut doc, 0, Color::Rgba(10, 20, 30, 255)).unwrap();
        assert_eq!(doc.palette.colors[0], [10, 20, 30, 255]);
    }

    // TC-PAL-03: SetColorIndex out of range rejected.
    #[test]
    fn set_color_index_oob() {
        let mut doc = make_rgba_doc();
        assert!(matches!(
            apply_set_color_index(&mut doc, 99, Color::Rgba(0, 0, 0, 255)),
            Err(CoreError::InvalidParams(_))
        ));
    }

    // TC-PAL-04: RemapPalette rewrites indexed pixels.
    #[test]
    fn remap_palette_rewrites_pixels() {
        let mut doc = make_indexed_doc();
        // Set pixels at (0,0) = index 1 (red), (1,0) = index 2 (green).
        doc.cels[0].buffer.set(0, 0, [1, 0, 0, 255]); // index 1
        doc.cels[0].buffer.set(1, 0, [2, 0, 0, 255]); // index 2

        // mapping: swap 1↔2, keep 0,3.
        let mapping = vec![0u16, 2, 1, 3];
        let (inv, _, _) = apply_remap_palette(&mut doc, mapping).unwrap();

        // Pixel at (0,0) was index 1 → now index 2.
        assert_eq!(doc.cels[0].buffer.get(0, 0), Some([2, 0, 0, 255]));
        // Pixel at (1,0) was index 2 → now index 1.
        assert_eq!(doc.cels[0].buffer.get(1, 0), Some([1, 0, 0, 255]));

        // Undo restores.
        let mut editor = EditorState::default();
        apply_history_patch(&mut doc, &mut editor, &inv).unwrap();
        assert_eq!(doc.cels[0].buffer.get(0, 0), Some([1, 0, 0, 255]));
        assert_eq!(doc.cels[0].buffer.get(1, 0), Some([2, 0, 0, 255]));
    }

    // TC-PAL-05: RemapPalette invalid index rejected.
    #[test]
    fn remap_palette_invalid_index() {
        let mut doc = make_indexed_doc();
        // mapping[0] = 99 is out of range.
        let mapping = vec![99u16, 1, 2, 3];
        assert!(matches!(
            apply_remap_palette(&mut doc, mapping),
            Err(CoreError::InvalidParams(_))
        ));
    }

    // TC-PAL-06: RemapPalette in RGBA mode rejected.
    #[test]
    fn remap_palette_rgba_rejected() {
        let mut doc = make_rgba_doc();
        assert!(matches!(
            apply_remap_palette(&mut doc, vec![0, 1]),
            Err(CoreError::InvalidParams(_))
        ));
    }

    // TC-PAL-07: RemapPalette wrong mapping length rejected.
    #[test]
    fn remap_palette_wrong_length() {
        let mut doc = make_indexed_doc();
        assert!(matches!(
            apply_remap_palette(&mut doc, vec![0u16, 1]),
            Err(CoreError::InvalidParams(_))
        ));
    }
    // TC-PAL-08: apply_set_palette returns affected == 1.
    #[test]
    fn set_palette_affected_count() {
        let mut doc = make_rgba_doc();
        let new_pal = Palette {
            id: Uuid::new_v4(),
            name: "cnt".into(),
            indexed: false,
            colors: vec![],
        };
        let (_, _, n) = apply_set_palette(&mut doc, new_pal).unwrap();
        assert_eq!(
            n, 1,
            "apply_set_palette must report 1 structural unit affected"
        );
    }

    // TC-PAL-09: apply_set_color_index returns affected == 1.
    #[test]
    fn set_color_index_affected_count() {
        let mut doc = make_rgba_doc();
        let (_, _, n) = apply_set_color_index(&mut doc, 0, Color::Rgba(10, 20, 30, 255)).unwrap();
        assert_eq!(
            n, 1,
            "apply_set_color_index must report 1 structural unit affected"
        );
    }
}
