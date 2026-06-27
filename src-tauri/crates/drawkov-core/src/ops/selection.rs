//! Selection commands: SelectRegion, MoveSelection, Copy, Paste, DeleteSelection.
//!
//! ## Error on empty selection
//!
//! `MoveSelection`, `Copy`, `Paste`, and `DeleteSelection` all return
//! `CoreError::InvalidParams` if there is no active selection (where applicable)
//! or no clipboard content.
//!
//! ## MoveSelection — compound patch
//!
//! `MoveSelection` changes both pixels and `editor.selection`, so it uses
//! `Patch::Compound` to atomically capture both sides.

use drawkov_model::{CoreError, Document, PixelBuffer};

use crate::history::{MetaPatch, Patch, PixelPatch};
use crate::ops::pixels::{get_cel_buffer_linked, read_pixel_at_linked};
use crate::state::{ClipboardBuffer, EditorState, SelectionRegion};
use crate::validate;

// ─── SelectRegion ──────────────────────────────────────────────────────────

/// Set (or replace) the active selection region.
pub fn apply_select_region(
    doc: &Document,
    editor: &mut EditorState,
    layer: Option<usize>,
    from: drawkov_model::Coord,
    to: drawkov_model::Coord,
) -> Result<(Patch, Patch, u64), CoreError> {
    let layer_idx = validate::resolve_layer(layer, doc);
    validate::validate_layer_exists(layer_idx, doc)?;

    let inv = Patch::meta(MetaPatch::selection(editor.selection.clone()));

    let new_sel = SelectionRegion {
        layer_idx,
        x1: from.x,
        y1: from.y,
        x2: to.x,
        y2: to.y,
    };
    editor.selection = Some(new_sel.clone());

    let dir = Patch::meta(MetaPatch::selection(Some(new_sel)));
    Ok((inv, dir, 0))
}

// ─── MoveSelection ─────────────────────────────────────────────────────────

/// Translate the current selection by `(dx, dy)` pixels.
///
/// Pixels at source positions are erased; they are written at destination
/// positions (clipped to canvas bounds).  The selection region moves too.
pub fn apply_move_selection(
    doc: &mut Document,
    editor: &mut EditorState,
    dx: i32,
    dy: i32,
) -> Result<(Patch, Patch, u64), CoreError> {
    let sel = editor
        .selection
        .as_ref()
        .ok_or_else(|| CoreError::InvalidParams("no active selection to move".into()))?
        .clone();

    validate::validate_layer_unlocked(sel.layer_idx, doc)?;

    let layer_idx = sel.layer_idx;
    let frame_idx = doc.active_frame;
    let (w, h) = (doc.width, doc.height);

    let x_min = sel.x_min();
    let y_min = sel.y_min();
    let x_max = sel.x_max();
    let y_max = sel.y_max();

    // Collect all (src_pos, old_color) for pixels in the selection.
    let mut lifted: Vec<(u32, u32, [u8; 4])> = Vec::new();
    for y in y_min..=y_max {
        for x in x_min..=x_max {
            if x < w && y < h {
                let raw = read_pixel_at_linked(doc, layer_idx, frame_idx, x, y);
                lifted.push((x, y, raw));
            }
        }
    }

    // For each lifted pixel, compute destination.
    let mut dest_writes: Vec<(u32, u32, [u8; 4])> = Vec::new();
    for &(sx, sy, raw) in &lifted {
        let dx2 = sx as i64 + dx as i64;
        let dy2 = sy as i64 + dy as i64;
        if dx2 >= 0 && dy2 >= 0 && (dx2 as u32) < w && (dy2 as u32) < h {
            dest_writes.push((dx2 as u32, dy2 as u32, raw));
        }
    }

    // Capture the OLD values at DESTINATION positions (for inverse).
    let old_dest_values: Vec<(u32, u32, [u8; 4])> = dest_writes
        .iter()
        .map(|&(x, y, _)| (x, y, read_pixel_at_linked(doc, layer_idx, frame_idx, x, y)))
        .collect();

    // ── Apply: erase source pixels, write to destination ──────────────────
    {
        let buf = get_cel_buffer_linked(doc, frame_idx, layer_idx)?;
        // Erase sources.
        for &(x, y, _) in &lifted {
            buf.set(x, y, [0u8; 4]);
        }
        // Write destinations.
        for &(x, y, raw) in &dest_writes {
            buf.set(x, y, raw);
        }
    }

    // Build pixel patches:
    // direct: src→transparent, dest→lifted_color
    // inverse: dest→old_dest_value, src→lifted_color (restore)
    let mut dir_pixels: Vec<(u32, u32, [u8; 4])> = Vec::new();
    let mut inv_pixels: Vec<(u32, u32, [u8; 4])> = Vec::new();

    for &(sx, sy, old_src) in &lifted {
        dir_pixels.push((sx, sy, [0u8; 4])); // erase src
        inv_pixels.push((sx, sy, old_src)); // restore src
    }
    for (&(dx2, dy2, new_color), &(_, _, old_dst)) in dest_writes.iter().zip(old_dest_values.iter())
    {
        dir_pixels.push((dx2, dy2, new_color)); // write dest
        inv_pixels.push((dx2, dy2, old_dst)); // restore dest
    }

    let dir_pp = PixelPatch {
        layer_idx,
        frame_idx,
        pixels: dir_pixels,
    };
    let inv_pp = PixelPatch {
        layer_idx,
        frame_idx,
        pixels: inv_pixels,
    };

    // Build meta patches for selection update.
    let old_sel = editor.selection.clone();
    let new_sel = SelectionRegion {
        layer_idx,
        x1: (x_min as i64 + dx as i64).max(0) as u32,
        y1: (y_min as i64 + dy as i64).max(0) as u32,
        x2: (x_max as i64 + dx as i64).max(0) as u32,
        y2: (y_max as i64 + dy as i64).max(0) as u32,
    };
    editor.selection = Some(new_sel.clone());

    let inv_mp = MetaPatch::selection(old_sel);
    let dir_mp = MetaPatch::selection(Some(new_sel));

    let affected = dest_writes.len() as u64 + lifted.len() as u64;
    Ok((
        Patch::compound(inv_pp, inv_mp),
        Patch::compound(dir_pp, dir_mp),
        affected,
    ))
}

// ─── Copy ──────────────────────────────────────────────────────────────────

/// Copy selected pixels to the internal clipboard.
///
/// Requires an active selection.
pub fn apply_copy(
    doc: &Document,
    editor: &mut EditorState,
) -> Result<(Patch, Patch, u64), CoreError> {
    let sel = editor
        .selection
        .as_ref()
        .ok_or_else(|| CoreError::InvalidParams("no active selection to copy".into()))?
        .clone();

    let layer_idx = sel.layer_idx;
    let frame_idx = doc.active_frame;
    let (w, h) = (doc.width, doc.height);

    let sel_w = sel.width();
    let sel_h = sel.height();
    let x_min = sel.x_min();
    let y_min = sel.y_min();

    let mut buf = PixelBuffer::new(sel_w, sel_h);
    for dy in 0..sel_h {
        for dx in 0..sel_w {
            let sx = x_min + dx;
            let sy = y_min + dy;
            if sx < w && sy < h {
                let raw = read_pixel_at_linked(doc, layer_idx, frame_idx, sx, sy);
                if raw != [0u8; 4] {
                    buf.set(dx, dy, raw);
                }
            }
        }
    }

    let old_clip = editor.clipboard.clone();
    let new_clip = Some(ClipboardBuffer {
        width: sel_w,
        height: sel_h,
        buffer: buf,
        color_mode: doc.color_mode,
    });
    editor.clipboard = new_clip.clone();

    let inv = Patch::meta(MetaPatch::clipboard(old_clip));
    let dir = Patch::meta(MetaPatch::clipboard(new_clip));
    Ok((inv, dir, 0))
}

// ─── Paste ─────────────────────────────────────────────────────────────────

/// Paste clipboard at `at` (or centre of canvas if `None`).
pub fn apply_paste(
    doc: &mut Document,
    editor: &EditorState,
    at: Option<drawkov_model::Coord>,
    layer: Option<usize>,
) -> Result<(Patch, Patch, u64), CoreError> {
    let clip = editor
        .clipboard
        .as_ref()
        .ok_or_else(|| CoreError::InvalidParams("clipboard is empty".into()))?;

    if clip.color_mode != doc.color_mode {
        return Err(CoreError::InvalidParams(
            "clipboard color mode does not match document".into(),
        ));
    }

    let layer_idx = validate::resolve_layer(layer, doc);
    validate::validate_layer_unlocked(layer_idx, doc)?;
    let frame_idx = doc.active_frame;
    let (w, h) = (doc.width, doc.height);

    let (paste_x, paste_y) = match at {
        Some(coord) => (coord.x, coord.y),
        None => (
            w.saturating_sub(clip.width) / 2,
            h.saturating_sub(clip.height) / 2,
        ),
    };

    // Build writes (clipped to canvas).
    let mut writes: Vec<(u32, u32, [u8; 4])> = Vec::new();
    for cy in 0..clip.height {
        for cx in 0..clip.width {
            let dx = paste_x + cx;
            let dy = paste_y + cy;
            if dx < w && dy < h {
                if let Some(raw) = clip.buffer.get(cx, cy) {
                    writes.push((dx, dy, raw));
                }
            }
        }
    }

    // Capture old values.
    let old_pixels: Vec<(u32, u32, [u8; 4])> = writes
        .iter()
        .map(|&(x, y, _)| (x, y, read_pixel_at_linked(doc, layer_idx, frame_idx, x, y)))
        .collect();

    // Write new pixels.
    if !writes.is_empty() {
        let buf = get_cel_buffer_linked(doc, frame_idx, layer_idx)?;
        for &(x, y, raw) in &writes {
            buf.set(x, y, raw);
        }
    }

    let affected = writes.len() as u64;
    let inv = Patch::Pixel(PixelPatch {
        layer_idx,
        frame_idx,
        pixels: old_pixels,
    });
    let dir = Patch::Pixel(PixelPatch {
        layer_idx,
        frame_idx,
        pixels: writes,
    });
    Ok((inv, dir, affected))
}

// ─── DeleteSelection ───────────────────────────────────────────────────────

/// Erase all pixels within the current selection region.
///
/// The selection remains active after this operation.
pub fn apply_delete_selection(
    doc: &mut Document,
    editor: &EditorState,
) -> Result<(Patch, Patch, u64), CoreError> {
    let sel = editor
        .selection
        .as_ref()
        .ok_or_else(|| CoreError::InvalidParams("no active selection to delete".into()))?
        .clone();

    let layer_idx = sel.layer_idx;
    validate::validate_layer_unlocked(layer_idx, doc)?;

    let frame_idx = doc.active_frame;
    let (w, h) = (doc.width, doc.height);

    let x_min = sel.x_min();
    let y_min = sel.y_min();
    let x_max = sel.x_max();
    let y_max = sel.y_max();

    let mut writes: Vec<(u32, u32, [u8; 4])> = Vec::new();
    let mut old_pixels: Vec<(u32, u32, [u8; 4])> = Vec::new();

    for y in y_min..=y_max {
        for x in x_min..=x_max {
            if x < w && y < h {
                let old = read_pixel_at_linked(doc, layer_idx, frame_idx, x, y);
                if old != [0u8; 4] {
                    old_pixels.push((x, y, old));
                    writes.push((x, y, [0u8; 4]));
                }
            }
        }
    }

    if !writes.is_empty() {
        let buf = get_cel_buffer_linked(doc, frame_idx, layer_idx)?;
        for &(x, y, raw) in &writes {
            buf.set(x, y, raw);
        }
    }

    let affected = writes.len() as u64;
    let inv = Patch::Pixel(PixelPatch {
        layer_idx,
        frame_idx,
        pixels: old_pixels,
    });
    let dir = Patch::Pixel(PixelPatch {
        layer_idx,
        frame_idx,
        pixels: writes,
    });
    Ok((inv, dir, affected))
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::apply_history_patch;
    use crate::ops::pixels::color_to_raw;
    use drawkov_model::{
        BlendMode, Cel, Color, ColorMode, Coord, Document, Frame, Layer, Palette, PixelBuffer,
    };
    use uuid::Uuid;

    fn make_rgba_doc(w: u32, h: u32) -> Document {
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
            buffer: PixelBuffer::new(w, h),
        };
        Document {
            id: Uuid::new_v4(),
            name: "t".into(),
            width: w,
            height: h,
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
                colors: vec![],
            },
        }
    }

    fn paint(doc: &mut Document, x: u32, y: u32, r: u8, g: u8, b: u8) {
        doc.cels[0].buffer.set(x, y, [r, g, b, 255]);
    }

    // TC-SEL-01: SelectRegion sets selection.
    #[test]
    fn select_region_sets_selection() {
        let doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        apply_select_region(
            &doc,
            &mut editor,
            None,
            Coord { x: 1, y: 1 },
            Coord { x: 3, y: 3 },
        )
        .unwrap();
        let sel = editor.selection.as_ref().unwrap();
        assert_eq!(sel.x_min(), 1);
        assert_eq!(sel.y_min(), 1);
        assert_eq!(sel.x_max(), 3);
        assert_eq!(sel.y_max(), 3);
    }

    // TC-SEL-02: SelectRegion undo restores old selection.
    #[test]
    fn select_region_invertible() {
        let doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        let (inv, _, _) = apply_select_region(
            &doc,
            &mut editor,
            None,
            Coord { x: 0, y: 0 },
            Coord { x: 2, y: 2 },
        )
        .unwrap();
        let mut doc2 = make_rgba_doc(8, 8);
        apply_history_patch(&mut doc2, &mut editor, &inv).unwrap();
        assert!(editor.selection.is_none());
    }

    // TC-SEL-03: MoveSelection moves pixels.
    #[test]
    fn move_selection_moves_pixels() {
        let mut doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        // Paint pixel at (2,2).
        paint(&mut doc, 2, 2, 255, 0, 0);
        // Select 1×1 region around (2,2).
        apply_select_region(
            &doc,
            &mut editor,
            None,
            Coord { x: 2, y: 2 },
            Coord { x: 2, y: 2 },
        )
        .unwrap();
        // Move selection by (2, 1).
        apply_move_selection(&mut doc, &mut editor, 2, 1).unwrap();
        // Source erased.
        assert_eq!(doc.cels[0].buffer.get(2, 2), None, "source erased");
        // Destination written.
        assert_eq!(
            doc.cels[0].buffer.get(4, 3),
            Some([255, 0, 0, 255]),
            "dest written"
        );
        // Selection moved.
        let sel = editor.selection.as_ref().unwrap();
        assert_eq!(sel.x_min(), 4);
        assert_eq!(sel.y_min(), 3);
    }

    // TC-SEL-04: MoveSelection undo restores pixels and selection.
    #[test]
    fn move_selection_invertible() {
        let mut doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        paint(&mut doc, 3, 3, 0, 255, 0);
        apply_select_region(
            &doc,
            &mut editor,
            None,
            Coord { x: 3, y: 3 },
            Coord { x: 3, y: 3 },
        )
        .unwrap();
        let (inv, _, _) = apply_move_selection(&mut doc, &mut editor, 1, 0).unwrap();
        // After move: pixel at (4,3), selection at (4,3).
        apply_history_patch(&mut doc, &mut editor, &inv).unwrap();
        // After undo: pixel restored at (3,3), dest cleared.
        assert_eq!(doc.cels[0].buffer.get(3, 3), Some([0, 255, 0, 255]));
        assert_eq!(doc.cels[0].buffer.get(4, 3), None);
        // Selection restored to old position.
        assert_eq!(editor.selection.as_ref().unwrap().x_min(), 3);
    }

    // TC-SEL-05: MoveSelection without selection → error.
    #[test]
    fn move_selection_no_selection() {
        let mut doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        assert!(matches!(
            apply_move_selection(&mut doc, &mut editor, 1, 0),
            Err(CoreError::InvalidParams(_))
        ));
    }

    // TC-SEL-06: Copy captures selected pixels.
    #[test]
    fn copy_captures_pixels() {
        let mut doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        paint(&mut doc, 1, 1, 0, 0, 255);
        apply_select_region(
            &doc,
            &mut editor,
            None,
            Coord { x: 0, y: 0 },
            Coord { x: 2, y: 2 },
        )
        .unwrap();
        apply_copy(&doc, &mut editor).unwrap();
        let clip = editor.clipboard.as_ref().unwrap();
        assert_eq!(clip.width, 3);
        assert_eq!(clip.height, 3);
        // Pixel (1,1) in source → (1,1) in clipboard.
        assert_eq!(clip.buffer.get(1, 1), Some([0, 0, 255, 255]));
    }

    // TC-SEL-07: Copy without selection → error.
    #[test]
    fn copy_no_selection_error() {
        let doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        assert!(matches!(
            apply_copy(&doc, &mut editor),
            Err(CoreError::InvalidParams(_))
        ));
    }

    // TC-SEL-08: Paste writes clipboard.
    #[test]
    fn paste_writes_clipboard() {
        let mut doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        // Copy a 1×1 pixel.
        paint(&mut doc, 0, 0, 5, 6, 7);
        apply_select_region(
            &doc,
            &mut editor,
            None,
            Coord { x: 0, y: 0 },
            Coord { x: 0, y: 0 },
        )
        .unwrap();
        apply_copy(&doc, &mut editor).unwrap();
        // Paste at (5,5).
        apply_paste(&mut doc, &editor, Some(Coord { x: 5, y: 5 }), None).unwrap();
        assert_eq!(doc.cels[0].buffer.get(5, 5), Some([5, 6, 7, 255]));
    }

    // TC-SEL-09: Paste without clipboard → error.
    #[test]
    fn paste_empty_clipboard_error() {
        let mut doc = make_rgba_doc(8, 8);
        let editor = EditorState::default();
        assert!(matches!(
            apply_paste(&mut doc, &editor, None, None),
            Err(CoreError::InvalidParams(_))
        ));
    }

    // TC-SEL-10: DeleteSelection erases pixels.
    #[test]
    fn delete_selection_erases() {
        let mut doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        paint(&mut doc, 2, 2, 100, 100, 100);
        apply_select_region(
            &doc,
            &mut editor,
            None,
            Coord { x: 1, y: 1 },
            Coord { x: 3, y: 3 },
        )
        .unwrap();
        apply_delete_selection(&mut doc, &editor).unwrap();
        assert_eq!(doc.cels[0].buffer.get(2, 2), None);
        // Selection still active.
        assert!(editor.selection.is_some());
    }

    // TC-SEL-11: DeleteSelection without selection → error.
    #[test]
    fn delete_selection_no_selection() {
        let mut doc = make_rgba_doc(8, 8);
        let editor = EditorState::default();
        assert!(matches!(
            apply_delete_selection(&mut doc, &editor),
            Err(CoreError::InvalidParams(_))
        ));
    }

    // TC-SEL-12: DeleteSelection undo restores pixels.
    #[test]
    fn delete_selection_invertible() {
        let mut doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        paint(&mut doc, 2, 2, 1, 2, 3);
        apply_select_region(
            &doc,
            &mut editor,
            None,
            Coord { x: 2, y: 2 },
            Coord { x: 2, y: 2 },
        )
        .unwrap();
        let (inv, _, _) = apply_delete_selection(&mut doc, &editor).unwrap();
        apply_history_patch(&mut doc, &mut editor, &inv).unwrap();
        assert_eq!(doc.cels[0].buffer.get(2, 2), Some([1, 2, 3, 255]));
    }
}
