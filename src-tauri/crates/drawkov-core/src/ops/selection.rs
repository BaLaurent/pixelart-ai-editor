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
//!
//! ## Paste — compound patch
//!
//! `Paste` changes both pixels and `editor.selection` (the pasted region becomes
//! the new active selection), so it likewise uses `Patch::Compound`. Undo of a
//! paste atomically restores both the drawn pixels and the prior selection state.

use crate::history::{MetaPatch, Patch, PixelPatch};
use crate::ops::pixels::{get_cel_buffer_linked, read_pixel_at_linked};
use crate::state::{ClipboardBuffer, EditorState, SelectionRegion};
use crate::validate;
use drawkov_model::{Coord, CoreError, Document, PixelBuffer, TransformOp};
use std::collections::BTreeSet;

// ─── SelectRegion ──────────────────────────────────────────────────────────

/// Set (or replace) the active selection from a rectangular region.
pub fn apply_select_region(
    doc: &Document,
    editor: &mut EditorState,
    layer: Option<usize>,
    layer_id: Option<&str>,
    layer_name: Option<&str>,
    from: drawkov_model::Coord,
    to: drawkov_model::Coord,
) -> Result<(Patch, Patch, u64), CoreError> {
    let layer_idx = validate::resolve_layer_ref(layer, layer_id, layer_name, true, doc)?;

    let new_sel = SelectionRegion::from_rect(
        layer_idx,
        (from.x, from.y),
        (to.x, to.y),
        doc.width,
        doc.height,
    );
    Ok(set_selection(editor, new_sel))
}

// ─── SelectMask ──────────────────────────────────────────────────────────────

/// Set (or replace) the active selection from an explicit pixel mask (lasso / wand).
pub fn apply_select_mask(
    doc: &Document,
    editor: &mut EditorState,
    layer: Option<usize>,
    layer_id: Option<&str>,
    layer_name: Option<&str>,
    pixels: Vec<drawkov_model::Coord>,
) -> Result<(Patch, Patch, u64), CoreError> {
    let layer_idx = validate::resolve_layer_ref(layer, layer_id, layer_name, true, doc)?;

    let new_sel = SelectionRegion::from_pixels(
        layer_idx,
        pixels.into_iter().map(|c| (c.x, c.y)),
        doc.width,
        doc.height,
    );
    Ok(set_selection(editor, new_sel))
}

/// Replace the active selection, returning `(inv, dir, n)` where `n` is the new pixel count.
fn set_selection(editor: &mut EditorState, new_sel: SelectionRegion) -> (Patch, Patch, u64) {
    let n = new_sel.pixels.len() as u64;
    let inv = Patch::meta(MetaPatch::selection(editor.selection.clone()));
    editor.selection = Some(new_sel.clone());
    let dir = Patch::meta(MetaPatch::selection(Some(new_sel)));
    (inv, dir, n)
}

// ─── ClearSelection ──────────────────────────────────────────────────────────

/// Clear the active selection (deselect). Pixels are untouched.
pub fn apply_clear_selection(
    _doc: &Document,
    editor: &mut EditorState,
) -> Result<(Patch, Patch, u64), CoreError> {
    let n = editor.selection.as_ref().map_or(0, |s| s.pixels.len()) as u64;
    let inv = Patch::meta(MetaPatch::selection(editor.selection.clone()));
    editor.selection = None;
    let dir = Patch::meta(MetaPatch::selection(None));
    Ok((inv, dir, n))
}

// ─── MoveSelection ─────────────────────────────────────────────────────────

/// Translate the current selection by `(dx, dy)` pixels.
///
/// Pixels at source positions are erased; they are written at destination
/// positions (clipped to canvas bounds). The moved selection hugs the
/// translated content — transparent cells of a rectangular selection are
/// dropped — so a selection dragged over another element is not re-absorbed
/// into the mask on the next move.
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

    // Lift (src, color) for every selected pixel (all already in bounds).
    let lifted: Vec<(u32, u32, [u8; 4])> = sel
        .pixels
        .iter()
        .map(|&(x, y)| (x, y, read_pixel_at_linked(doc, layer_idx, frame_idx, x, y)))
        .collect();

    // Destination writes + translated mask (clipped to canvas).
    let mut dest_writes: Vec<(u32, u32, [u8; 4])> = Vec::new();
    let mut new_pixels: BTreeSet<(u32, u32)> = BTreeSet::new();
    for &(sx, sy, raw) in &lifted {
        // Only the lifted CONTENT (non-transparent cells) translates into the
        // moved selection. Transparent cells of a rectangular selection are
        // dropped so the mask hugs its content instead of re-absorbing whatever
        // pixels the rectangle later sweeps over on a subsequent move.
        if raw == [0u8; 4] {
            continue;
        }
        let dx2 = sx as i64 + dx as i64;
        let dy2 = sy as i64 + dy as i64;
        if dx2 >= 0 && dy2 >= 0 && (dx2 as u32) < w && (dy2 as u32) < h {
            dest_writes.push((dx2 as u32, dy2 as u32, raw));
            new_pixels.insert((dx2 as u32, dy2 as u32));
        }
    }

    // Old values at destination positions (for the inverse patch).
    let old_dest_values: Vec<(u32, u32, [u8; 4])> = dest_writes
        .iter()
        .map(|&(x, y, _)| (x, y, read_pixel_at_linked(doc, layer_idx, frame_idx, x, y)))
        .collect();

    // Apply: erase sources, then write destinations.
    {
        let buf = get_cel_buffer_linked(doc, frame_idx, layer_idx)?;
        for &(x, y, _) in &lifted {
            buf.set(x, y, [0u8; 4]);
        }
        for &(x, y, raw) in &dest_writes {
            buf.set(x, y, raw);
        }
    }

    // Pixel patches: direct erases sources & writes dests; inverse restores both.
    let mut dir_pixels: Vec<(u32, u32, [u8; 4])> = Vec::new();
    let mut inv_pixels: Vec<(u32, u32, [u8; 4])> = Vec::new();
    for &(sx, sy, old_src) in &lifted {
        dir_pixels.push((sx, sy, [0u8; 4]));
        inv_pixels.push((sx, sy, old_src));
    }
    for (&(dx2, dy2, new_color), &(_, _, old_dst)) in dest_writes.iter().zip(old_dest_values.iter())
    {
        dir_pixels.push((dx2, dy2, new_color));
        inv_pixels.push((dx2, dy2, old_dst));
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

    let old_sel = editor.selection.clone();
    let new_sel = SelectionRegion {
        layer_idx,
        pixels: new_pixels,
    };
    editor.selection = Some(new_sel.clone());

    let affected = (lifted.len() + dest_writes.len()) as u64;
    Ok((
        Patch::compound(inv_pp, MetaPatch::selection(old_sel)),
        Patch::compound(dir_pp, MetaPatch::selection(Some(new_sel))),
        affected,
    ))
}

// ─── TransformSelection ────────────────────────────────────────────────────

/// Flip or rotate the active selection in place (anchored at bbox top-left, clipped to canvas).
pub fn apply_transform_selection(
    doc: &mut Document,
    editor: &mut EditorState,
    op: TransformOp,
) -> Result<(Patch, Patch, u64), CoreError> {
    let sel = editor
        .selection
        .as_ref()
        .ok_or_else(|| CoreError::InvalidParams("no active selection to transform".into()))?
        .clone();

    validate::validate_layer_unlocked(sel.layer_idx, doc)?;

    let layer_idx = sel.layer_idx;
    let frame_idx = doc.active_frame;
    let (w, h) = (doc.width, doc.height);

    let (x_min, y_min, x_max, y_max) = sel
        .bounds()
        .ok_or_else(|| CoreError::InvalidParams("selection is empty".into()))?;
    let bbox_w = (x_max - x_min + 1) as i64;
    let bbox_h = (y_max - y_min + 1) as i64;

    // Lift (src, color) for every selected pixel (all already in bounds).
    let lifted: Vec<(u32, u32, [u8; 4])> = sel
        .pixels
        .iter()
        .map(|&(x, y)| (x, y, read_pixel_at_linked(doc, layer_idx, frame_idx, x, y)))
        .collect();

    // Forward-map each pixel through the transform op; clip to canvas.
    let mut dest_writes: Vec<(u32, u32, [u8; 4])> = Vec::new();
    let mut new_pixels: BTreeSet<(u32, u32)> = BTreeSet::new();
    for &(sx, sy, raw) in &lifted {
        let rx = sx as i64 - x_min as i64;
        let ry = sy as i64 - y_min as i64;
        let (dx2, dy2) = match op {
            TransformOp::FlipH => (x_min as i64 + (bbox_w - 1 - rx), sy as i64),
            TransformOp::FlipV => (sx as i64, y_min as i64 + (bbox_h - 1 - ry)),
            TransformOp::Rotate180 => (
                x_min as i64 + (bbox_w - 1 - rx),
                y_min as i64 + (bbox_h - 1 - ry),
            ),
            TransformOp::RotateCw => (x_min as i64 + (bbox_h - 1 - ry), y_min as i64 + rx),
            TransformOp::RotateCcw => (x_min as i64 + ry, y_min as i64 + (bbox_w - 1 - rx)),
        };
        if dx2 >= 0 && dy2 >= 0 && (dx2 as u32) < w && (dy2 as u32) < h {
            if raw != [0u8; 4] {
                dest_writes.push((dx2 as u32, dy2 as u32, raw));
            }
            new_pixels.insert((dx2 as u32, dy2 as u32));
        }
    }

    // Old values at destination positions (for the inverse patch).
    let old_dest_values: Vec<(u32, u32, [u8; 4])> = dest_writes
        .iter()
        .map(|&(x, y, _)| (x, y, read_pixel_at_linked(doc, layer_idx, frame_idx, x, y)))
        .collect();

    // Apply: erase sources, then write destinations.
    {
        let buf = get_cel_buffer_linked(doc, frame_idx, layer_idx)?;
        for &(x, y, _) in &lifted {
            buf.set(x, y, [0u8; 4]);
        }
        for &(x, y, raw) in &dest_writes {
            buf.set(x, y, raw);
        }
    }

    // Pixel patches: direct erases sources & writes dests; inverse restores both.
    let mut dir_pixels: Vec<(u32, u32, [u8; 4])> = Vec::new();
    let mut inv_pixels: Vec<(u32, u32, [u8; 4])> = Vec::new();
    for &(sx, sy, old_src) in &lifted {
        dir_pixels.push((sx, sy, [0u8; 4]));
        inv_pixels.push((sx, sy, old_src));
    }
    for (&(dx2, dy2, new_color), &(_, _, old_dst)) in dest_writes.iter().zip(old_dest_values.iter())
    {
        dir_pixels.push((dx2, dy2, new_color));
        inv_pixels.push((dx2, dy2, old_dst));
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

    let old_sel = editor.selection.clone();
    let new_sel = SelectionRegion {
        layer_idx,
        pixels: new_pixels,
    };
    editor.selection = Some(new_sel.clone());

    let affected = (lifted.len() + dest_writes.len()) as u64;
    Ok((
        Patch::compound(inv_pp, MetaPatch::selection(old_sel)),
        Patch::compound(dir_pp, MetaPatch::selection(Some(new_sel))),
        affected,
    ))
}

// ─── ScaleSelection ────────────────────────────────────────────────────────

/// Nearest-neighbour resample the active selection's bbox content into a `width`×`height` rect at `origin`.
pub fn apply_scale_selection(
    doc: &mut Document,
    editor: &mut EditorState,
    origin: Coord,
    width: u32,
    height: u32,
) -> Result<(Patch, Patch, u64), CoreError> {
    if width == 0 || height == 0 {
        return Err(CoreError::InvalidParams(
            "scale_selection: width and height must be non-zero".into(),
        ));
    }

    let sel = editor
        .selection
        .as_ref()
        .ok_or_else(|| CoreError::InvalidParams("no active selection to transform".into()))?
        .clone();

    validate::validate_layer_unlocked(sel.layer_idx, doc)?;

    let layer_idx = sel.layer_idx;
    let frame_idx = doc.active_frame;
    let (w, h) = (doc.width, doc.height);

    let (x_min, y_min, x_max, y_max) = sel
        .bounds()
        .ok_or_else(|| CoreError::InvalidParams("selection is empty".into()))?;
    let bbox_w = (x_max - x_min + 1) as u64;
    let bbox_h = (y_max - y_min + 1) as u64;

    // Lift (src, color) for every selected pixel (all already in bounds).
    let lifted: Vec<(u32, u32, [u8; 4])> = sel
        .pixels
        .iter()
        .map(|&(x, y)| (x, y, read_pixel_at_linked(doc, layer_idx, frame_idx, x, y)))
        .collect();

    // Build a color lookup map for O(1) source-color access.
    let mut color_map: std::collections::HashMap<(u32, u32), [u8; 4]> =
        std::collections::HashMap::new();
    for &(x, y, raw) in &lifted {
        color_map.insert((x, y), raw);
    }

    // Backward-map nearest-neighbour: for each dest pixel find its source.
    let mut dest_writes: Vec<(u32, u32, [u8; 4])> = Vec::new();
    let mut new_pixels: BTreeSet<(u32, u32)> = BTreeSet::new();
    for dy in 0..height {
        for dx in 0..width {
            let src_rx = (dx as u64 * bbox_w / width as u64) as u32;
            let src_ry = (dy as u64 * bbox_h / height as u64) as u32;
            let sx = x_min + src_rx;
            let sy = y_min + src_ry;
            if sel.pixels.contains(&(sx, sy)) {
                let dest_x64 = origin.x as u64 + dx as u64;
                let dest_y64 = origin.y as u64 + dy as u64;
                if dest_x64 < w as u64 && dest_y64 < h as u64 {
                    let raw = color_map[&(sx, sy)];
                    let dest_x = dest_x64 as u32;
                    let dest_y = dest_y64 as u32;
                    if raw != [0u8; 4] {
                        dest_writes.push((dest_x, dest_y, raw));
                    }
                    new_pixels.insert((dest_x, dest_y));
                }
            }
        }
    }

    // Old values at destination positions (for the inverse patch).
    let old_dest_values: Vec<(u32, u32, [u8; 4])> = dest_writes
        .iter()
        .map(|&(x, y, _)| (x, y, read_pixel_at_linked(doc, layer_idx, frame_idx, x, y)))
        .collect();

    // Apply: erase sources, then write destinations.
    {
        let buf = get_cel_buffer_linked(doc, frame_idx, layer_idx)?;
        for &(x, y, _) in &lifted {
            buf.set(x, y, [0u8; 4]);
        }
        for &(x, y, raw) in &dest_writes {
            buf.set(x, y, raw);
        }
    }

    // Pixel patches: direct erases sources & writes dests; inverse restores both.
    let mut dir_pixels: Vec<(u32, u32, [u8; 4])> = Vec::new();
    let mut inv_pixels: Vec<(u32, u32, [u8; 4])> = Vec::new();
    for &(sx, sy, old_src) in &lifted {
        dir_pixels.push((sx, sy, [0u8; 4]));
        inv_pixels.push((sx, sy, old_src));
    }
    for (&(dx2, dy2, new_color), &(_, _, old_dst)) in dest_writes.iter().zip(old_dest_values.iter())
    {
        dir_pixels.push((dx2, dy2, new_color));
        inv_pixels.push((dx2, dy2, old_dst));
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

    let old_sel = editor.selection.clone();
    let new_sel = SelectionRegion {
        layer_idx,
        pixels: new_pixels,
    };
    editor.selection = Some(new_sel.clone());

    let affected = (lifted.len() + dest_writes.len()) as u64;
    Ok((
        Patch::compound(inv_pp, MetaPatch::selection(old_sel)),
        Patch::compound(dir_pp, MetaPatch::selection(Some(new_sel))),
        affected,
    ))
}

// ─── Copy ──────────────────────────────────────────────────────────────────

/// Copy selected pixels to the internal clipboard. Requires an active selection.
pub fn apply_copy(
    doc: &Document,
    editor: &mut EditorState,
) -> Result<(Patch, Patch, u64), CoreError> {
    let sel = editor
        .selection
        .as_ref()
        .ok_or_else(|| CoreError::InvalidParams("no active selection to copy".into()))?
        .clone();

    let (x_min, y_min, x_max, y_max) = sel
        .bounds()
        .ok_or_else(|| CoreError::InvalidParams("selection is empty".into()))?;
    let layer_idx = sel.layer_idx;
    let frame_idx = doc.active_frame;
    let sel_w = x_max - x_min + 1;
    let sel_h = y_max - y_min + 1;

    let mut buf = PixelBuffer::new(sel_w, sel_h);
    for &(x, y) in &sel.pixels {
        let raw = read_pixel_at_linked(doc, layer_idx, frame_idx, x, y);
        if raw != [0u8; 4] {
            buf.set(x - x_min, y - y_min, raw);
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

    Ok((
        Patch::meta(MetaPatch::clipboard(old_clip)),
        Patch::meta(MetaPatch::clipboard(new_clip)),
        0,
    ))
}

// ─── Paste ─────────────────────────────────────────────────────────────────

/// Paste clipboard at `at` (or centre of canvas if `None`).
pub fn apply_paste(
    doc: &mut Document,
    editor: &mut EditorState,
    at: Option<drawkov_model::Coord>,
    layer: Option<usize>,
    layer_id: Option<&str>,
    layer_name: Option<&str>,
) -> Result<(Patch, Patch, u64), CoreError> {
    let old_sel = editor.selection.clone();

    let clip = editor
        .clipboard
        .as_ref()
        .ok_or_else(|| CoreError::InvalidParams("clipboard is empty".into()))?;

    if clip.color_mode != doc.color_mode {
        return Err(CoreError::InvalidParams(
            "clipboard color mode does not match document".into(),
        ));
    }

    let layer_idx = validate::resolve_layer_ref(layer, layer_id, layer_name, true, doc)?;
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
    // NLL: `clip` borrow of `editor.clipboard` ends here; `editor.selection` is mutable below.

    let old_pixels: Vec<(u32, u32, [u8; 4])> = writes
        .iter()
        .map(|&(x, y, _)| (x, y, read_pixel_at_linked(doc, layer_idx, frame_idx, x, y)))
        .collect();

    if !writes.is_empty() {
        let buf = get_cel_buffer_linked(doc, frame_idx, layer_idx)?;
        for &(x, y, raw) in &writes {
            buf.set(x, y, raw);
        }
    }

    // The pasted region becomes the new active selection.
    let pasted: BTreeSet<(u32, u32)> = writes.iter().map(|&(x, y, _)| (x, y)).collect();
    let new_sel = SelectionRegion {
        layer_idx,
        pixels: pasted,
    };
    editor.selection = Some(new_sel.clone());

    let affected = writes.len() as u64;
    let inv_pp = PixelPatch {
        layer_idx,
        frame_idx,
        pixels: old_pixels,
    };
    let dir_pp = PixelPatch {
        layer_idx,
        frame_idx,
        pixels: writes,
    };
    Ok((
        Patch::compound(inv_pp, MetaPatch::selection(old_sel)),
        Patch::compound(dir_pp, MetaPatch::selection(Some(new_sel))),
        affected,
    ))
}

// ─── DeleteSelection ───────────────────────────────────────────────────────

/// Erase all pixels within the current selection. The selection stays active.
pub fn apply_delete_selection(
    doc: &mut Document,
    editor: &EditorState,
) -> Result<(Patch, Patch, u64), CoreError> {
    let sel = editor
        .selection
        .as_ref()
        .ok_or_else(|| CoreError::InvalidParams("no active selection to delete".into()))?;

    validate::validate_layer_unlocked(sel.layer_idx, doc)?;
    let layer_idx = sel.layer_idx;
    let frame_idx = doc.active_frame;

    let mut writes: Vec<(u32, u32, [u8; 4])> = Vec::new();
    let mut old_pixels: Vec<(u32, u32, [u8; 4])> = Vec::new();
    for &(x, y) in &sel.pixels {
        let old = read_pixel_at_linked(doc, layer_idx, frame_idx, x, y);
        if old != [0u8; 4] {
            old_pixels.push((x, y, old));
            writes.push((x, y, [0u8; 4]));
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
    use drawkov_model::{
        BlendMode, Cel, ColorMode, Coord, Document, Frame, Layer, Palette, PixelBuffer,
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
            None,
            None,
            Coord { x: 1, y: 1 },
            Coord { x: 3, y: 3 },
        )
        .unwrap();
        let sel = editor.selection.as_ref().unwrap();
        assert_eq!(sel.bounds(), Some((1, 1, 3, 3)));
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
            None,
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
            None,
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
        assert_eq!(sel.bounds(), Some((4, 3, 4, 3)));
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
            None,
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
        assert_eq!(
            editor.selection.as_ref().unwrap().bounds(),
            Some((3, 3, 3, 3))
        );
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

    // TC-SEL-13: SelectMask sets a freeform selection clipped to canvas.
    #[test]
    fn select_mask_sets_freeform_selection() {
        let doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        apply_select_mask(
            &doc,
            &mut editor,
            None,
            None,
            None,
            vec![
                Coord { x: 1, y: 1 },
                Coord { x: 2, y: 1 },
                Coord { x: 1, y: 2 },
                Coord { x: 99, y: 99 }, // out of bounds → clipped away
            ],
        )
        .unwrap();
        let sel = editor.selection.as_ref().unwrap();
        assert!(sel.contains(1, 1) && sel.contains(2, 1) && sel.contains(1, 2));
        assert!(!sel.contains(99, 99), "out-of-bounds clipped");
        assert_eq!(sel.pixels.len(), 3);
    }

    // TC-SEL-14: ClearSelection deselects.
    #[test]
    fn clear_selection_deselects() {
        let doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        apply_select_region(
            &doc,
            &mut editor,
            None,
            None,
            None,
            Coord { x: 0, y: 0 },
            Coord { x: 2, y: 2 },
        )
        .unwrap();
        assert!(editor.selection.is_some());
        apply_clear_selection(&doc, &mut editor).unwrap();
        assert!(editor.selection.is_none());
    }

    // TC-SEL-15: Copy over a freeform mask captures only masked pixels.
    #[test]
    fn copy_freeform_mask_only_masked() {
        let mut doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        paint(&mut doc, 1, 1, 10, 20, 30);
        paint(&mut doc, 2, 2, 40, 50, 60); // inside bbox but NOT in the mask
        apply_select_mask(
            &doc,
            &mut editor,
            None,
            None,
            None,
            vec![Coord { x: 1, y: 1 }],
        )
        .unwrap();
        apply_copy(&doc, &mut editor).unwrap();
        let clip = editor.clipboard.as_ref().unwrap();
        assert_eq!((clip.width, clip.height), (1, 1));
        assert_eq!(clip.buffer.get(0, 0), Some([10, 20, 30, 255]));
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
            None,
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
            None,
            None,
            Coord { x: 0, y: 0 },
            Coord { x: 0, y: 0 },
        )
        .unwrap();
        apply_copy(&doc, &mut editor).unwrap();
        // Paste at (5,5).
        apply_paste(
            &mut doc,
            &mut editor,
            Some(Coord { x: 5, y: 5 }),
            None,
            None,
            None,
        )
        .unwrap();
        assert_eq!(doc.cels[0].buffer.get(5, 5), Some([5, 6, 7, 255]));
    }

    // TC-SEL-09: Paste without clipboard → error.
    #[test]
    fn paste_empty_clipboard_error() {
        let mut doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        assert!(matches!(
            apply_paste(&mut doc, &mut editor, None, None, None, None),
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
            None,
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
            None,
            None,
            Coord { x: 2, y: 2 },
            Coord { x: 2, y: 2 },
        )
        .unwrap();
        let (inv, _, _) = apply_delete_selection(&mut doc, &editor).unwrap();
        apply_history_patch(&mut doc, &mut editor, &inv).unwrap();
        assert_eq!(doc.cels[0].buffer.get(2, 2), Some([1, 2, 3, 255]));
    }
    // TC-SEL-16: TransformSelection flip_h moves pixel correctly.
    #[test]
    fn transform_selection_flip_h_moves_pixel() {
        let mut doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        // Paint pixel at (1,1).
        paint(&mut doc, 1, 1, 255, 0, 0);
        // Select region (1,1)-(3,1): W=3, H=1.
        apply_select_region(
            &doc,
            &mut editor,
            None,
            None,
            None,
            Coord { x: 1, y: 1 },
            Coord { x: 3, y: 1 },
        )
        .unwrap();
        // FlipH: (1,1)→(3,1), (2,1)→(2,1), (3,1)→(1,1).
        apply_transform_selection(&mut doc, &mut editor, TransformOp::FlipH).unwrap();
        // Source pixel moved from (1,1) to (3,1).
        assert_eq!(
            doc.cels[0].buffer.get(3, 1),
            Some([255, 0, 0, 255]),
            "dest written"
        );
        // (1,1) cleared (held transparent from original (3,1)).
        assert_eq!(doc.cels[0].buffer.get(1, 1), None, "source cleared");
        // Selection bounds unchanged (symmetric flip).
        let sel = editor.selection.as_ref().unwrap();
        assert_eq!(sel.bounds(), Some((1, 1, 3, 1)));
    }

    // TC-SEL-17: TransformSelection rotate_cw gives correct footprint.
    #[test]
    fn transform_selection_rotate_cw_swaps_footprint() {
        let mut doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        // Paint a 2×1 horizontal pair at (1,1) and (2,1).
        paint(&mut doc, 1, 1, 10, 20, 30);
        paint(&mut doc, 2, 1, 40, 50, 60);
        // Select region (1,1)-(2,1): W=2, H=1.
        apply_select_region(
            &doc,
            &mut editor,
            None,
            None,
            None,
            Coord { x: 1, y: 1 },
            Coord { x: 2, y: 1 },
        )
        .unwrap();
        // RotateCw: (1,1)→(1,1), (2,1)→(1,2); new bbox is 1×2.
        apply_transform_selection(&mut doc, &mut editor, TransformOp::RotateCw).unwrap();
        // (2,1) erased.
        assert_eq!(doc.cels[0].buffer.get(2, 1), None, "source erased");
        // (1,2) written with color from (2,1).
        assert_eq!(
            doc.cels[0].buffer.get(1, 2),
            Some([40, 50, 60, 255]),
            "rotated dest"
        );
        // New selection bbox is 1 wide, 2 tall.
        let sel = editor.selection.as_ref().unwrap();
        assert_eq!(sel.bounds(), Some((1, 1, 1, 2)));
    }

    // TC-SEL-18: TransformSelection undo restores pixels and selection.
    #[test]
    fn transform_selection_invertible() {
        let mut doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        paint(&mut doc, 1, 1, 255, 0, 0);
        apply_select_region(
            &doc,
            &mut editor,
            None,
            None,
            None,
            Coord { x: 1, y: 1 },
            Coord { x: 3, y: 1 },
        )
        .unwrap();
        let (inv, _, _) =
            apply_transform_selection(&mut doc, &mut editor, TransformOp::FlipH).unwrap();
        apply_history_patch(&mut doc, &mut editor, &inv).unwrap();
        // Original pixel restored at (1,1).
        assert_eq!(doc.cels[0].buffer.get(1, 1), Some([255, 0, 0, 255]));
        // Destination cleared.
        assert_eq!(doc.cels[0].buffer.get(3, 1), None);
        // Selection restored to original.
        assert_eq!(
            editor.selection.as_ref().unwrap().bounds(),
            Some((1, 1, 3, 1))
        );
    }

    // TC-SEL-19: TransformSelection without selection → error.
    #[test]
    fn transform_selection_no_selection_errors() {
        let mut doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        assert!(matches!(
            apply_transform_selection(&mut doc, &mut editor, TransformOp::FlipH),
            Err(CoreError::InvalidParams(_))
        ));
    }

    // TC-SEL-20: ScaleSelection doubles a 1×1 region to 2×2.
    #[test]
    fn scale_selection_doubles_region() {
        let mut doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        paint(&mut doc, 2, 2, 7, 8, 9);
        // Select 1×1 at (2,2).
        apply_select_region(
            &doc,
            &mut editor,
            None,
            None,
            None,
            Coord { x: 2, y: 2 },
            Coord { x: 2, y: 2 },
        )
        .unwrap();
        // Scale to origin (2,2) width 2 height 2 → 4 pixels.
        apply_scale_selection(&mut doc, &mut editor, Coord { x: 2, y: 2 }, 2, 2).unwrap();
        let color = Some([7, 8, 9, 255]);
        assert_eq!(doc.cels[0].buffer.get(2, 2), color, "(2,2)");
        assert_eq!(doc.cels[0].buffer.get(3, 2), color, "(3,2)");
        assert_eq!(doc.cels[0].buffer.get(2, 3), color, "(2,3)");
        assert_eq!(doc.cels[0].buffer.get(3, 3), color, "(3,3)");
        // New selection has 4 pixels.
        let sel = editor.selection.as_ref().unwrap();
        assert_eq!(sel.pixels.len(), 4);
    }

    // TC-SEL-21: ScaleSelection undo restores original.
    #[test]
    fn scale_selection_invertible() {
        let mut doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        paint(&mut doc, 2, 2, 11, 22, 33);
        apply_select_region(
            &doc,
            &mut editor,
            None,
            None,
            None,
            Coord { x: 2, y: 2 },
            Coord { x: 2, y: 2 },
        )
        .unwrap();
        let (inv, _, _) =
            apply_scale_selection(&mut doc, &mut editor, Coord { x: 2, y: 2 }, 2, 2).unwrap();
        apply_history_patch(&mut doc, &mut editor, &inv).unwrap();
        // Original pixel restored at (2,2).
        assert_eq!(doc.cels[0].buffer.get(2, 2), Some([11, 22, 33, 255]));
        // Scaled destinations cleared.
        assert_eq!(doc.cels[0].buffer.get(3, 2), None);
        assert_eq!(doc.cels[0].buffer.get(2, 3), None);
        assert_eq!(doc.cels[0].buffer.get(3, 3), None);
        // Selection restored to 1 pixel at (2,2).
        assert_eq!(
            editor.selection.as_ref().unwrap().bounds(),
            Some((2, 2, 2, 2))
        );
    }

    // TC-SEL-22: ScaleSelection with zero dimension → error.
    #[test]
    fn scale_selection_zero_dim_errors() {
        let mut doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        paint(&mut doc, 0, 0, 1, 2, 3);
        apply_select_region(
            &doc,
            &mut editor,
            None,
            None,
            None,
            Coord { x: 0, y: 0 },
            Coord { x: 0, y: 0 },
        )
        .unwrap();
        assert!(matches!(
            apply_scale_selection(&mut doc, &mut editor, Coord { x: 0, y: 0 }, 0, 1),
            Err(CoreError::InvalidParams(_))
        ));
    }

    // TC-SEL-P4a: SelectRegion reports real affected count (P4 fix).
    #[test]
    fn select_region_reports_affected_count() {
        let doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        // 3×3 = 9 pixels.
        let (_, _, n) = apply_select_region(
            &doc,
            &mut editor,
            None,
            None,
            None,
            Coord { x: 1, y: 1 },
            Coord { x: 3, y: 3 },
        )
        .unwrap();
        assert_eq!(n, 9, "3×3 selection should report 9 affected pixels");
    }

    // TC-SEL-P4b: SelectMask reports real affected count (P4 fix).
    #[test]
    fn select_mask_reports_affected_count() {
        let doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        let (_, _, n) = apply_select_mask(
            &doc,
            &mut editor,
            None,
            None,
            None,
            vec![
                Coord { x: 0, y: 0 },
                Coord { x: 1, y: 1 },
                Coord { x: 2, y: 2 },
            ],
        )
        .unwrap();
        assert_eq!(n, 3, "3-pixel mask should report 3 affected");
    }

    // TC-SEL-P4c: ClearSelection reports prior pixel count; 0 when nothing selected (P4 fix).
    #[test]
    fn clear_selection_reports_prior_count() {
        let doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        // Select a 2×2 region (4 pixels), then clear.
        apply_select_region(
            &doc,
            &mut editor,
            None,
            None,
            None,
            Coord { x: 0, y: 0 },
            Coord { x: 1, y: 1 },
        )
        .unwrap();
        let (_, _, n) = apply_clear_selection(&doc, &mut editor).unwrap();
        assert_eq!(n, 4, "clearing a 2×2 selection should report 4 affected");
        // Clearing an already-empty selection reports 0.
        let (_, _, n2) = apply_clear_selection(&doc, &mut editor).unwrap();
        assert_eq!(n2, 0, "clearing no selection should report 0 affected");
    }

    // TC-SEL-P5a: Paste sets the active selection to the pasted region (P5 fix).
    #[test]
    fn paste_sets_active_selection() {
        let mut doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        // Paint a 2×1 region, copy it.
        paint(&mut doc, 1, 1, 11, 22, 33);
        paint(&mut doc, 2, 1, 44, 55, 66);
        apply_select_region(
            &doc,
            &mut editor,
            None,
            None,
            None,
            Coord { x: 1, y: 1 },
            Coord { x: 2, y: 1 },
        )
        .unwrap();
        apply_copy(&doc, &mut editor).unwrap();
        // Clear selection so paste has to set it from scratch.
        apply_clear_selection(&doc, &mut editor).unwrap();
        assert!(editor.selection.is_none());
        // Paste at (4, 4).
        apply_paste(
            &mut doc,
            &mut editor,
            Some(Coord { x: 4, y: 4 }),
            None,
            None,
            None,
        )
        .unwrap();
        // Selection must contain exactly the two pasted pixels.
        let sel = editor.selection.as_ref().expect("paste must set selection");
        assert!(sel.contains(4, 4), "pasted pixel (4,4) must be selected");
        assert!(sel.contains(5, 4), "pasted pixel (5,4) must be selected");
        assert_eq!(sel.pixels.len(), 2, "exactly 2 pixels selected after paste");
    }

    // TC-SEL-P5b: Paste undo atomically restores pixels and prior selection (P5 fix).
    #[test]
    fn paste_invertible_restores_pixels_and_selection() {
        let mut doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        // Paint a 1×1 pixel, copy it.
        paint(&mut doc, 0, 0, 77, 88, 99);
        apply_select_region(
            &doc,
            &mut editor,
            None,
            None,
            None,
            Coord { x: 0, y: 0 },
            Coord { x: 0, y: 0 },
        )
        .unwrap();
        apply_copy(&doc, &mut editor).unwrap();
        // Establish a specific prior selection.
        apply_select_region(
            &doc,
            &mut editor,
            None,
            None,
            None,
            Coord { x: 3, y: 3 },
            Coord { x: 3, y: 3 },
        )
        .unwrap();
        let prior_sel_bounds = editor.selection.as_ref().unwrap().bounds();
        // Paste at (6, 6).
        let (inv, _, _) = apply_paste(
            &mut doc,
            &mut editor,
            Some(Coord { x: 6, y: 6 }),
            None,
            None,
            None,
        )
        .unwrap();
        assert_eq!(doc.cels[0].buffer.get(6, 6), Some([77, 88, 99, 255]));
        assert!(editor.selection.as_ref().unwrap().contains(6, 6));
        // Undo: pixels and selection both restored.
        apply_history_patch(&mut doc, &mut editor, &inv).unwrap();
        assert_eq!(
            doc.cels[0].buffer.get(6, 6),
            None,
            "pasted pixel should be cleared after undo"
        );
        assert_eq!(
            editor.selection.as_ref().map(|s| s.bounds()),
            Some(prior_sel_bounds),
            "prior selection restored after undo"
        );
    }

    // TC-SEL-P6: ScaleSelection undo restores canvas byte-for-byte including neighbour pixels (P6).
    //
    // Verifies that when a rectangular selection contains multiple distinct pixels
    // (the "source" and a "neighbour" inside the same rect), scale_selection's
    // inverse patch fully restores the original state.
    #[test]
    fn scale_selection_undo_restores_neighbour_pixels() {
        let mut doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        // Two distinct pixels inside the selection rect (source + neighbour).
        paint(&mut doc, 1, 1, 200, 50, 10);
        paint(&mut doc, 2, 2, 30, 40, 50);
        // A pixel outside the selection rect — must be untouched.
        paint(&mut doc, 5, 5, 99, 11, 22);
        // Select the 2×2 rect encompassing both inner pixels.
        apply_select_region(
            &doc,
            &mut editor,
            None,
            None,
            None,
            Coord { x: 1, y: 1 },
            Coord { x: 2, y: 2 },
        )
        .unwrap();
        // Capture pixel values before scale.
        let pre_1_1 = doc.cels[0].buffer.get(1, 1);
        let pre_2_2 = doc.cels[0].buffer.get(2, 2);
        let pre_5_5 = doc.cels[0].buffer.get(5, 5);
        // Scale selection to 3×3 at origin (1,1) — erases both inner pixels, stamps resampled result.
        let (inv, _, _) =
            apply_scale_selection(&mut doc, &mut editor, Coord { x: 1, y: 1 }, 3, 3).unwrap();
        // After scale the region has changed.
        assert_ne!(
            doc.cels[0].buffer.get(2, 2),
            pre_2_2,
            "neighbour pixel should be overwritten by scale"
        );
        // Apply inverse patch (undo).
        apply_history_patch(&mut doc, &mut editor, &inv).unwrap();
        // Byte-for-byte restoration.
        assert_eq!(
            doc.cels[0].buffer.get(1, 1),
            pre_1_1,
            "source pixel (1,1) restored"
        );
        assert_eq!(
            doc.cels[0].buffer.get(2, 2),
            pre_2_2,
            "neighbour pixel (2,2) restored"
        );
        assert_eq!(
            doc.cels[0].buffer.get(5, 5),
            pre_5_5,
            "untouched pixel (5,5) unchanged"
        );
        // Selection restored to the original 2×2 region.
        assert_eq!(
            editor.selection.as_ref().unwrap().bounds(),
            Some((1, 1, 2, 2)),
            "selection bounds restored after undo"
        );
    }

    // TC-SEL-23: MoveSelection — transparent selected cell must NOT erase an existing pixel at the destination.
    //
    // Root-cause regression: before the fix, every selected pixel (including transparent ones) was
    // unconditionally pushed into dest_writes and stamped via buf.set, overwriting pre-existing
    // non-selected pixels with [0,0,0,0].
    #[test]
    fn move_selection_transparent_cell_preserves_dest_pixel() {
        let mut doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        // A: opaque red pixel at (1,1), part of the selection.
        paint(&mut doc, 1, 1, 255, 0, 0);
        // B: existing green pixel at (3,3), NOT in the selection.
        paint(&mut doc, 3, 3, 0, 200, 50);
        // Select two pixels: (1,1) is opaque; (2,2) is transparent.
        apply_select_mask(
            &doc,
            &mut editor,
            None,
            None,
            None,
            vec![Coord { x: 1, y: 1 }, Coord { x: 2, y: 2 }],
        )
        .unwrap();
        // Move by (1,1): (1,1)→(2,2), (2,2)→(3,3).
        // The transparent cell at (2,2) translates to (3,3) where B lives.
        apply_move_selection(&mut doc, &mut editor, 1, 1).unwrap();
        // A erased at source.
        assert_eq!(doc.cels[0].buffer.get(1, 1), None, "source A erased");
        // A written at its destination.
        assert_eq!(
            doc.cels[0].buffer.get(2, 2),
            Some([255, 0, 0, 255]),
            "A written at dest (2,2)"
        );
        // B must be preserved — the transparent blit must not erase it.
        assert_eq!(
            doc.cels[0].buffer.get(3, 3),
            Some([0, 200, 50, 255]),
            "B preserved: transparent selected cell must not overwrite existing dest pixel"
        );
    }

    // TC-SEL-24: TransformSelection (RotateCw) — transparent selected cell must NOT erase
    // an existing pixel that lies at the rotation destination.
    //
    // Setup: select region (1,1)-(2,1); only (1,1) is painted opaque red; (2,1) is transparent.
    // RotateCw maps (1,1)→(1,1) and (2,1)→(1,2).
    // B is painted at (1,2) BEFORE the rotate; it is not in the selection.
    // After the fix the transparent (2,1) is filtered and B at (1,2) survives.
    #[test]
    fn transform_selection_transparent_cell_preserves_dest_pixel() {
        let mut doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        // A: opaque red at (1,1) — selected.
        paint(&mut doc, 1, 1, 255, 0, 0);
        // B: existing blue at (1,2) — NOT selected.
        paint(&mut doc, 1, 2, 0, 0, 255);
        // Select region (1,1)-(2,1): includes (1,1) [opaque] and (2,1) [transparent].
        apply_select_region(
            &doc,
            &mut editor,
            None,
            None,
            None,
            Coord { x: 1, y: 1 },
            Coord { x: 2, y: 1 },
        )
        .unwrap();
        // RotateCw with bbox_w=2, bbox_h=1:
        //   (1,1): rx=0, ry=0 → (1+0, 1+0) = (1,1)  [opaque, stays]
        //   (2,1): rx=1, ry=0 → (1+0, 1+1) = (1,2)  [transparent, must NOT erase B]
        apply_transform_selection(&mut doc, &mut editor, TransformOp::RotateCw).unwrap();
        // (2,1) erased as source (was transparent, no visual change).
        assert_eq!(
            doc.cels[0].buffer.get(2, 1),
            None,
            "transparent source cleared"
        );
        // A re-written at (1,1) (maps to itself).
        assert_eq!(
            doc.cels[0].buffer.get(1, 1),
            Some([255, 0, 0, 255]),
            "A preserved at (1,1)"
        );
        // B must survive — the transparent blit of (2,1)→(1,2) must not erase it.
        assert_eq!(
            doc.cels[0].buffer.get(1, 2),
            Some([0, 0, 255, 255]),
            "B preserved: transparent selected cell must not overwrite existing dest pixel"
        );
    }

    // TC-SEL-25: A rectangular selection moved over a neighbour must NOT re-absorb it.
    //
    // Root-cause regression: the moved mask used to keep every translated cell
    // (including the rectangle's transparent ones), so after dragging the selection
    // onto another element the next move lifted that element too ("picked up on the
    // fly"). The moved mask must hug only the translated content.
    #[test]
    fn move_selection_does_not_reabsorb_neighbour() {
        let mut doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        // RED content at (1,1); BLUE neighbour at (4,1), outside the selection.
        paint(&mut doc, 1, 1, 255, 0, 0);
        paint(&mut doc, 4, 1, 0, 0, 255);
        // Rectangular selection (1,1)-(3,1): one opaque cell + two transparent ones.
        apply_select_region(
            &doc,
            &mut editor,
            None,
            None,
            None,
            Coord { x: 1, y: 1 },
            Coord { x: 3, y: 1 },
        )
        .unwrap();
        // First move (+2,0): RED (1,1)→(3,1); the transparent (2,1) lands on BLUE at
        // (4,1) but must not erase it, and must not stay in the mask.
        apply_move_selection(&mut doc, &mut editor, 2, 0).unwrap();
        assert_eq!(
            doc.cels[0].buffer.get(3, 1),
            Some([255, 0, 0, 255]),
            "RED moved to (3,1)"
        );
        assert_eq!(
            doc.cels[0].buffer.get(4, 1),
            Some([0, 0, 255, 255]),
            "BLUE preserved after first move"
        );
        // The moved mask hugs the content (RED only), not the old rectangle.
        let sel = editor.selection.as_ref().unwrap();
        assert_eq!(
            sel.pixels.iter().copied().collect::<Vec<_>>(),
            vec![(3, 1)],
            "moved selection contains only the translated content, not the transparent cells over BLUE"
        );
        // Second move (+2,0): only RED (3,1)→(5,1) travels. BLUE at (4,1) must stay
        // put — it was never part of the selection and is not absorbed on the fly.
        apply_move_selection(&mut doc, &mut editor, 2, 0).unwrap();
        assert_eq!(
            doc.cels[0].buffer.get(5, 1),
            Some([255, 0, 0, 255]),
            "RED moved to (5,1)"
        );
        assert_eq!(
            doc.cels[0].buffer.get(4, 1),
            Some([0, 0, 255, 255]),
            "BLUE still at (4,1): not carried by the second move"
        );
        assert_eq!(
            doc.cels[0].buffer.get(6, 1),
            None,
            "BLUE was not dragged to (6,1)"
        );
    }

    // An all-transparent selection has no content to carry, so the moved mask is
    // empty (the selection stays Some, but with zero pixels). The FE nudge and
    // move-gesture paths mirror this — empty content → empty mask — so the two
    // sides agree instead of the FE keeping the full rectangle and re-absorbing a
    // neighbour on the optimistic layer.
    #[test]
    fn move_selection_all_transparent_yields_empty_selection() {
        let mut doc = make_rgba_doc(8, 8);
        let mut editor = EditorState::default();
        // Select a rectangle over empty canvas — no painted pixels inside it.
        apply_select_region(
            &doc,
            &mut editor,
            None,
            None,
            None,
            Coord { x: 1, y: 1 },
            Coord { x: 3, y: 1 },
        )
        .unwrap();
        apply_move_selection(&mut doc, &mut editor, 2, 0).unwrap();
        let sel = editor
            .selection
            .as_ref()
            .expect("selection remains present after the move");
        assert!(
            sel.pixels.is_empty(),
            "all-transparent move hugs (empty) content: no cells in the moved mask"
        );
    }
}
