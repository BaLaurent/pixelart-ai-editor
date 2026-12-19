//! Pixel-level command application and composited read.
//!
//! ## Clipping (SetPixels)
//!
//! `apply_set_pixels_raw` **clips** out-of-bounds entries instead of rejecting
//! the whole batch.  In-bounds entries are written; entries where
//! `x >= doc.width || y >= doc.height` are silently dropped.  The returned
//! `affected` count reflects only the written entries so the caller can compute
//! `clipped = requested - affected`.  A bad color for the kept entries is still
//! a hard error.
//!
//! ## Indexed-mode pixel encoding in `PixelBuffer`
//!
//! `PixelBuffer` stores raw `[u8; 4]` bytes per pixel.  In RGBA mode the bytes
//! are `[r, g, b, a]` as usual.  In **indexed** mode the palette index is stored
//! as little-endian `u16` in the first two bytes with `alpha = 255`:
//! ```text
//! [index_lo, index_hi, 0, 255]   →  index = index_lo | (index_hi << 8)
//! [0, 0, 0, 0]                   →  transparent (no pixel)
//! ```
//! `PixelBuffer::get` already treats `[0,0,0,0]` as transparent / None.

use drawkov_model::{Cel, Color, ColorMode, Coord, CoreError, Document, PixelBuffer, PixelEntry};
use uuid::Uuid;

use crate::history::PixelPatch;
use crate::validate;

// ─── Batch limit ──────────────────────────────────────────────────────────

/// Maximum entries per `SetPixels` batch (§ spec cap).
pub const MAX_BATCH: usize = 100_000;

// ─── Color ↔ bytes helpers ────────────────────────────────────────────────

/// Convert a `Color` to the raw RGBA bytes stored in `PixelBuffer`.
///
/// In indexed mode the index is encoded as little-endian `u16` in bytes 0-1
/// with `alpha = 255`.  The palette is NOT looked up here; that is the
/// render compositor's job.
pub fn color_to_raw(color: Color, mode: ColorMode) -> Result<[u8; 4], CoreError> {
    match (color, mode) {
        (Color::Rgba(r, g, b, a), ColorMode::Rgba) => Ok([r, g, b, a]),
        (Color::Index(i), ColorMode::Indexed) => Ok(drawkov_model::encode_index(i)),
        (Color::Rgba(..), ColorMode::Indexed) => Err(CoreError::InvalidParams(
            "document is indexed mode but received RGBA color".into(),
        )),
        (Color::Index(_), ColorMode::Rgba) => Err(CoreError::InvalidParams(
            "document is RGBA mode but received palette index".into(),
        )),
    }
}

/// Convert raw `PixelBuffer` bytes back to a `Color` given the document mode.
pub fn raw_to_color(rgba: [u8; 4], mode: ColorMode) -> Color {
    match mode {
        ColorMode::Rgba => Color::Rgba(rgba[0], rgba[1], rgba[2], rgba[3]),
        ColorMode::Indexed => Color::Index(drawkov_model::decode_index(rgba)),
    }
}

/// Read the current raw bytes at `(x, y)` from the cel, or `[0,0,0,0]` if absent.
fn read_pixel_raw(doc: &Document, layer_idx: usize, frame_idx: usize, x: u32, y: u32) -> [u8; 4] {
    let frame_id = match doc.frames.get(frame_idx) {
        Some(f) => f.id,
        None => return [0u8; 4],
    };
    let layer_id = match doc.layers.get(layer_idx) {
        Some(l) => l.id,
        None => return [0u8; 4],
    };
    doc.cels
        .iter()
        .find(|c| c.frame_id == frame_id && c.layer_id == layer_id)
        .and_then(|c| c.buffer.get(x, y))
        .unwrap_or([0u8; 4])
}

/// Return a mutable reference to the `PixelBuffer` for `(frame_idx, layer_idx)`,
/// creating the cel if it does not yet exist.
fn get_or_create_buffer(
    doc: &mut Document,
    frame_idx: usize,
    layer_idx: usize,
) -> Result<&mut PixelBuffer, CoreError> {
    let frame_id = doc
        .frames
        .get(frame_idx)
        .ok_or_else(|| CoreError::NotFound(format!("frame {frame_idx}")))?
        .id;
    let layer_id = doc
        .layers
        .get(layer_idx)
        .ok_or_else(|| CoreError::NotFound(format!("layer {layer_idx}")))?
        .id;
    let (width, height) = (doc.width, doc.height);

    if !doc
        .cels
        .iter()
        .any(|c| c.frame_id == frame_id && c.layer_id == layer_id)
    {
        doc.cels.push(Cel {
            id: Uuid::new_v4(),
            frame_id,
            layer_id,
            linked_cel_id: None,
            buffer: PixelBuffer::new(width, height),
        });
    }

    doc.cels
        .iter_mut()
        .find(|c| c.frame_id == frame_id && c.layer_id == layer_id)
        .map(|c| &mut c.buffer)
        .ok_or_else(|| CoreError::NotFound("cel".into()))
}

// ─── Low-level helpers used by Phase-3 ops ──────────────────────────────────

/// Read raw pixel bytes at `(x, y)`, following one level of `linked_cel_id`.
pub(crate) fn read_pixel_at_linked(
    doc: &Document,
    layer_idx: usize,
    frame_idx: usize,
    x: u32,
    y: u32,
) -> [u8; 4] {
    let frame_id = match doc.frames.get(frame_idx) {
        Some(f) => f.id,
        None => return [0u8; 4],
    };
    let layer_id = match doc.layers.get(layer_idx) {
        Some(l) => l.id,
        None => return [0u8; 4],
    };
    let base_pos = doc
        .cels
        .iter()
        .position(|c| c.frame_id == frame_id && c.layer_id == layer_id);
    let cel_idx = if let Some(pos) = base_pos {
        if let Some(linked_id) = doc.cels[pos].linked_cel_id {
            doc.cels
                .iter()
                .position(|c| c.id == linked_id)
                .unwrap_or(pos)
        } else {
            pos
        }
    } else {
        return [0u8; 4];
    };
    doc.cels[cel_idx].buffer.get(x, y).unwrap_or([0u8; 4])
}

/// Read one layer×frame cel as a flat, row-major RGBA byte buffer
/// (`doc.height * doc.width * 4` bytes).  Missing cels and out-of-range indices
/// read as fully transparent.  Follows one level of `linked_cel_id`.
///
/// Per-cel counterpart to [`get_pixels_from_doc`] (which composites all visible
/// layers): the WebGL renderer composites layers itself and needs each cel's
/// raw pixels.
pub fn get_cel_pixels_from_doc(doc: &Document, layer_idx: usize, frame_idx: usize) -> Vec<u8> {
    let (w, h) = (doc.width, doc.height);
    let mut out = vec![0u8; (w as usize) * (h as usize) * 4];
    for y in 0..h {
        for x in 0..w {
            let [r, g, b, a] = read_pixel_at_linked(doc, layer_idx, frame_idx, x, y);
            let idx = ((y * w + x) * 4) as usize;
            out[idx] = r;
            out[idx + 1] = g;
            out[idx + 2] = b;
            out[idx + 3] = a;
        }
    }
    out
}

/// Read a rectangular window of one layer×frame cel as a flat, row-major RGBA
/// byte buffer (`w * h * 4` bytes).  Out-of-range coords read transparent — same
/// contract as [`get_cel_pixels_from_doc`]; the rect always comes from an
/// in-bounds bbox.  Used by the incremental dirty-rect commit path.
pub fn get_cel_pixels_rect_from_doc(
    doc: &Document,
    layer_idx: usize,
    frame_idx: usize,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
) -> Vec<u8> {
    let mut out = vec![0u8; (w as usize) * (h as usize) * 4];
    for row in 0..h {
        for col in 0..w {
            let [r, g, b, a] = read_pixel_at_linked(doc, layer_idx, frame_idx, x + col, y + row);
            let idx = ((row * w + col) * 4) as usize;
            out[idx] = r;
            out[idx + 1] = g;
            out[idx + 2] = b;
            out[idx + 3] = a;
        }
    }
    out
}

/// Get (or create) a mutable `PixelBuffer` for `(frame_idx, layer_idx)`,
/// following one level of `linked_cel_id` to the authoritative cel.
pub(crate) fn get_cel_buffer_linked(
    doc: &mut Document,
    frame_idx: usize,
    layer_idx: usize,
) -> Result<&mut PixelBuffer, CoreError> {
    let frame_id = doc
        .frames
        .get(frame_idx)
        .ok_or_else(|| CoreError::NotFound(format!("frame {frame_idx}")))?
        .id;
    let layer_id = doc
        .layers
        .get(layer_idx)
        .ok_or_else(|| CoreError::NotFound(format!("layer {layer_idx}")))?
        .id;
    let (width, height) = (doc.width, doc.height);

    let target_idx: usize = {
        let base_pos = doc
            .cels
            .iter()
            .position(|c| c.frame_id == frame_id && c.layer_id == layer_id);
        if let Some(pos) = base_pos {
            if let Some(linked_id) = doc.cels[pos].linked_cel_id {
                doc.cels
                    .iter()
                    .position(|c| c.id == linked_id)
                    .unwrap_or(pos)
            } else {
                pos
            }
        } else {
            doc.cels.push(Cel {
                id: Uuid::new_v4(),
                frame_id,
                layer_id,
                linked_cel_id: None,
                buffer: PixelBuffer::new(width, height),
            });
            doc.cels.len() - 1
        }
    };
    Ok(&mut doc.cels[target_idx].buffer)
}

/// Write a batch of pre-validated raw-byte pixels to `(frame_idx, layer_idx)`,
/// following `linked_cel_id`.  Returns `(inv, dir, affected)` patches.
///
/// Caller is responsible for bounds/lock validation.
pub(crate) fn write_raw_pixels_on_layer(
    doc: &mut Document,
    layer_idx: usize,
    frame_idx: usize,
    writes: &[(u32, u32, [u8; 4])],
) -> Result<(PixelPatch, PixelPatch, u64), CoreError> {
    if writes.is_empty() {
        return Ok((
            PixelPatch::empty(layer_idx, frame_idx),
            PixelPatch::empty(layer_idx, frame_idx),
            0,
        ));
    }
    // Capture old values before any write.
    let old_pixels: Vec<(u32, u32, [u8; 4])> = writes
        .iter()
        .map(|&(x, y, _)| (x, y, read_pixel_at_linked(doc, layer_idx, frame_idx, x, y)))
        .collect();

    let buf = get_cel_buffer_linked(doc, frame_idx, layer_idx)?;
    for &(x, y, rgba) in writes {
        buf.set(x, y, rgba);
    }

    let new_pixels: Vec<(u32, u32, [u8; 4])> = writes.to_vec();
    let affected = writes.len() as u64;
    Ok((
        PixelPatch {
            layer_idx,
            frame_idx,
            pixels: old_pixels,
        },
        PixelPatch {
            layer_idx,
            frame_idx,
            pixels: new_pixels,
        },
        affected,
    ))
}

// ─── DrawPixel ────────────────────────────────────────────────────────────

/// Apply `DrawPixel` and return `(patch_inverse, patch_direct, affected_count)`.
///
/// The caller (applier) increments the revision and pushes the history entry.
#[allow(clippy::too_many_arguments)]
pub fn apply_draw_pixel_raw(
    doc: &mut Document,
    layer: Option<usize>,
    layer_id: Option<&str>,
    layer_name: Option<&str>,
    frame: usize,
    at: Coord,
    color: Color,
) -> Result<(PixelPatch, PixelPatch, u64), CoreError> {
    let layer_idx = validate::resolve_layer_ref(layer, layer_id, layer_name, true, doc)?;
    validate::validate_coord(at.x, at.y, doc)?;
    validate::validate_color_for_mode(color, doc.color_mode)?;
    validate::validate_layer_unlocked(layer_idx, doc)?;

    let frame_idx = frame;
    let new_raw = color_to_raw(color, doc.color_mode)?;
    let old_raw = read_pixel_raw(doc, layer_idx, frame_idx, at.x, at.y);

    let buf = get_or_create_buffer(doc, frame_idx, layer_idx)?;
    buf.set(at.x, at.y, new_raw);

    let inv = PixelPatch {
        layer_idx,
        frame_idx,
        pixels: vec![(at.x, at.y, old_raw)],
    };
    let dir = PixelPatch {
        layer_idx,
        frame_idx,
        pixels: vec![(at.x, at.y, new_raw)],
    };
    Ok((inv, dir, 1))
}

// ─── SetPixels (clip-and-report) ─────────────────────────────────────────

/// Apply `SetPixels` and return `(patch_inverse, patch_direct, affected)`.
///
/// Out-of-bounds entries (`x >= doc.width || y >= doc.height`) are silently
/// clipped; the remaining in-bounds entries are written atomically.  A bad
/// color for any kept entry is a hard `InvalidParams` error.  `affected`
/// equals the number of in-bounds entries actually written.
#[allow(clippy::too_many_arguments)]
pub fn apply_set_pixels_raw(
    doc: &mut Document,
    layer: Option<usize>,
    layer_id: Option<&str>,
    layer_name: Option<&str>,
    frame: usize,
    pixels: Vec<PixelEntry>,
) -> Result<(PixelPatch, PixelPatch, u64), CoreError> {
    // ── 1. Batch size ────────────────────────────────────────────────────
    if pixels.len() > MAX_BATCH {
        return Err(CoreError::InvalidParams(format!(
            "batch size {} exceeds maximum {MAX_BATCH}",
            pixels.len()
        )));
    }

    let layer_idx = validate::resolve_layer_ref(layer, layer_id, layer_name, true, doc)?;
    let frame_idx = frame;
    let mode = doc.color_mode; // captured before the mutable borrow in step 5

    // ── 2. Layer check (once for the whole batch) ────────────────────────
    validate::validate_layer_unlocked(layer_idx, doc)?;

    // ── 3. Partition: keep in-bounds entries, silently drop the rest ──────
    let kept: Vec<&PixelEntry> = pixels
        .iter()
        .filter(|e| e.at.x < doc.width && e.at.y < doc.height)
        .collect();

    // ── 4. Color-mode validation for kept entries (hard error) ────────────
    for (i, entry) in kept.iter().enumerate() {
        validate::validate_color_for_mode(entry.color, doc.color_mode)
            .map_err(|e| CoreError::InvalidParams(format!("entry {i}: {e}")))?;
    }

    if kept.is_empty() {
        let empty = PixelPatch {
            layer_idx,
            frame_idx,
            pixels: vec![],
        };
        return Ok((
            empty.clone(),
            PixelPatch {
                layer_idx,
                frame_idx,
                pixels: vec![],
            },
            0,
        ));
    }

    // ── 5. Capture inverse patch (old values for kept entries) ────────────
    let old_pixels: Vec<(u32, u32, [u8; 4])> = kept
        .iter()
        .map(|e| {
            let old = read_pixel_raw(doc, layer_idx, frame_idx, e.at.x, e.at.y);
            (e.at.x, e.at.y, old)
        })
        .collect();

    // ── 6. Apply writes (kept entries only) ──────────────────────────────
    let buf = get_or_create_buffer(doc, frame_idx, layer_idx)?;
    let mut new_pixels: Vec<(u32, u32, [u8; 4])> = Vec::with_capacity(kept.len());
    for entry in &kept {
        // color_to_raw cannot fail here: already validated above.
        let raw = color_to_raw(entry.color, mode).unwrap();
        buf.set(entry.at.x, entry.at.y, raw);
        new_pixels.push((entry.at.x, entry.at.y, raw));
    }

    let affected = kept.len() as u64;
    let inv = PixelPatch {
        layer_idx,
        frame_idx,
        pixels: old_pixels,
    };
    let dir = PixelPatch {
        layer_idx,
        frame_idx,
        pixels: new_pixels,
    };
    Ok((inv, dir, affected))
}

// ─── Erase ────────────────────────────────────────────────────────────────

/// Apply `Erase` (set one pixel to transparent) and return patches.
#[allow(clippy::too_many_arguments)]
pub fn apply_erase_raw(
    doc: &mut Document,
    layer: Option<usize>,
    layer_id: Option<&str>,
    layer_name: Option<&str>,
    frame: usize,
    at: Coord,
) -> Result<(PixelPatch, PixelPatch, u64), CoreError> {
    let layer_idx = validate::resolve_layer_ref(layer, layer_id, layer_name, true, doc)?;
    validate::validate_coord(at.x, at.y, doc)?;
    validate::validate_layer_unlocked(layer_idx, doc)?;

    let frame_idx = frame;
    let old_raw = read_pixel_raw(doc, layer_idx, frame_idx, at.x, at.y);

    // Write transparent (erase) — create cel if needed.
    let buf = get_or_create_buffer(doc, frame_idx, layer_idx)?;
    buf.set(at.x, at.y, [0u8; 4]);

    let inv = PixelPatch {
        layer_idx,
        frame_idx,
        pixels: vec![(at.x, at.y, old_raw)],
    };
    let dir = PixelPatch {
        layer_idx,
        frame_idx,
        pixels: vec![(at.x, at.y, [0u8; 4])],
    };
    Ok((inv, dir, 1))
}

// ─── ClearLayer ───────────────────────────────────────────────────────────

/// Apply `ClearLayer` (erase all pixels on a layer) and return patches.
///
/// The inverse patch captures every non-transparent pixel so they can be
/// restored by undo.
pub fn apply_clear_layer_raw(
    doc: &mut Document,
    layer: Option<usize>,
    layer_id: Option<&str>,
    layer_name: Option<&str>,
    frame: usize,
) -> Result<(PixelPatch, PixelPatch, u64), CoreError> {
    let layer = validate::resolve_layer_ref(layer, layer_id, layer_name, false, doc)?;
    validate::validate_layer_unlocked(layer, doc)?;

    let frame_idx = frame;
    let frame_id = doc
        .frames
        .get(frame_idx)
        .ok_or_else(|| CoreError::NotFound(format!("frame {frame_idx}")))?
        .id;
    let layer_id = doc
        .layers
        .get(layer)
        .ok_or_else(|| CoreError::NotFound(format!("layer {layer}")))?
        .id;

    // Collect old pixels (if the cel exists).
    let old_pixels: Vec<(u32, u32, [u8; 4])> = doc
        .cels
        .iter()
        .find(|c| c.frame_id == frame_id && c.layer_id == layer_id)
        .map(|c| c.buffer.iter_nonempty().collect())
        .unwrap_or_default();

    let affected = old_pixels.len() as u64;

    if affected == 0 {
        // Nothing to clear — return empty patches (still a valid no-op command).
        return Ok((
            PixelPatch::empty(layer, frame_idx),
            PixelPatch::empty(layer, frame_idx),
            0,
        ));
    }

    // Clear: set every old pixel to transparent.
    let cel = doc
        .cels
        .iter_mut()
        .find(|c| c.frame_id == frame_id && c.layer_id == layer_id)
        .expect("cel was just found");

    for (x, y, _) in &old_pixels {
        cel.buffer.set(*x, *y, [0u8; 4]);
    }

    let new_pixels: Vec<(u32, u32, [u8; 4])> = old_pixels
        .iter()
        .map(|(x, y, _)| (*x, *y, [0u8; 4]))
        .collect();

    let inv = PixelPatch {
        layer_idx: layer,
        frame_idx,
        pixels: old_pixels,
    };
    let dir = PixelPatch {
        layer_idx: layer,
        frame_idx,
        pixels: new_pixels,
    };
    Ok((inv, dir, affected))
}

// ─── get_pixels (composited read) ────────────────────────────────────────

/// Follow `linked_cel_id` to the ultimate pixel buffer (cycle-safe, max 100
/// hops).  Returns the authoritative cel's `&PixelBuffer`.  Falls back to
/// `&cel.buffer` on a dangling link or a cycle that exceeds the hop limit.
fn resolve_cel_buffer<'a>(doc: &'a Document, cel: &'a Cel) -> &'a PixelBuffer {
    let mut current = cel;
    let mut steps = 0u32;
    while let Some(linked_id) = current.linked_cel_id {
        if steps > 100 {
            break;
        }
        steps += 1;
        match doc.cels.iter().find(|c| c.id == linked_id) {
            Some(linked) => current = linked,
            None => break,
        }
    }
    &current.buffer
}

/// Read a rectangular region of the composited canvas (all visible layers).
///
/// **RGBA mode:** alpha-over compositing from lowest to highest z_order.
/// **Indexed mode:** returns the topmost visible layer's palette index, or
/// `Color::Index(0)` (transparent) if no layer has a pixel at that position.
///
/// The region `(x, y, w, h)` must be fully within canvas bounds; partial
/// reads outside the canvas return `CoreError::InvalidParams`.
pub fn get_pixels_from_doc(
    doc: &Document,
    frame: Option<usize>,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
) -> Result<Vec<Color>, CoreError> {
    if w == 0 || h == 0 {
        return Ok(Vec::new());
    }
    if x.saturating_add(w) > doc.width || y.saturating_add(h) > doc.height {
        return Err(CoreError::InvalidParams(format!(
            "region ({x},{y},{w},{h}) exceeds canvas {}×{}",
            doc.width, doc.height
        )));
    }

    let n = (w * h) as usize;
    let frame_idx = frame.unwrap_or(doc.active_frame);
    let frame_id = doc
        .frames
        .get(frame_idx)
        .ok_or_else(|| CoreError::NotFound("active frame".into()))?
        .id;

    // Sort visible layers by z_order (ascending = bottom → top).
    let mut sorted_layers: Vec<(usize, i32)> = doc
        .layers
        .iter()
        .enumerate()
        .filter(|(_, l)| l.visible)
        .map(|(i, l)| (i, l.z_order))
        .collect();
    sorted_layers.sort_by_key(|(_, z)| *z);

    match doc.color_mode {
        ColorMode::Rgba => {
            let mut composite: Vec<[u8; 4]> = vec![[0u8; 4]; n];

            for (layer_idx, _) in &sorted_layers {
                let layer_id = doc.layers[*layer_idx].id;
                if let Some(cel) = doc
                    .cels
                    .iter()
                    .find(|c| c.frame_id == frame_id && c.layer_id == layer_id)
                {
                    for py in y..y + h {
                        for px in x..x + w {
                            if let Some(src) = resolve_cel_buffer(doc, cel).get(px, py) {
                                let idx = ((py - y) * w + (px - x)) as usize;
                                composite[idx] = alpha_over(composite[idx], src);
                            }
                        }
                    }
                }
            }

            Ok(composite
                .into_iter()
                .map(|[r, g, b, a]| Color::Rgba(r, g, b, a))
                .collect())
        }

        ColorMode::Indexed => {
            // For indexed mode: topmost visible layer wins per pixel.
            let mut result: Vec<Option<Color>> = vec![None; n];

            // Iterate top-to-bottom (reverse order) and fill only empty slots.
            for (layer_idx, _) in sorted_layers.iter().rev() {
                let layer_id = doc.layers[*layer_idx].id;
                if let Some(cel) = doc
                    .cels
                    .iter()
                    .find(|c| c.frame_id == frame_id && c.layer_id == layer_id)
                {
                    for py in y..y + h {
                        for px in x..x + w {
                            let idx = ((py - y) * w + (px - x)) as usize;
                            if result[idx].is_none() {
                                if let Some(raw) = resolve_cel_buffer(doc, cel).get(px, py) {
                                    result[idx] = Some(raw_to_color(raw, ColorMode::Indexed));
                                }
                            }
                        }
                    }
                }
            }

            Ok(result
                .into_iter()
                .map(|c| c.unwrap_or(Color::Index(0)))
                .collect())
        }
    }
}

// ─── Alpha-over compositing ────────────────────────────────────────────────

/// Porter-Duff alpha-over: composite `src` on top of `dst`.
fn alpha_over(dst: [u8; 4], src: [u8; 4]) -> [u8; 4] {
    let a_src = src[3] as f32 / 255.0;
    let a_dst = dst[3] as f32 / 255.0;
    let a_out = a_src + a_dst * (1.0 - a_src);
    if a_out < f32::EPSILON {
        return [0u8; 4];
    }
    let blend = |cs: u8, cd: u8| -> u8 {
        let cs = cs as f32;
        let cd = cd as f32;
        ((cs * a_src + cd * a_dst * (1.0 - a_src)) / a_out) as u8
    };
    [
        blend(src[0], dst[0]),
        blend(src[1], dst[1]),
        blend(src[2], dst[2]),
        (a_out * 255.0) as u8,
    ]
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use drawkov_model::{BlendMode, Document, Frame, Layer, Palette, PixelBuffer};
    use uuid::Uuid;

    fn make_rgba_doc(w: u32, h: u32) -> Document {
        let layer = Layer {
            id: Uuid::new_v4(),
            z_order: 0,
            name: "L1".into(),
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
            name: "test".into(),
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

    fn make_locked_doc() -> Document {
        let mut doc = make_rgba_doc(8, 8);
        doc.layers[0].locked = true;
        doc
    }

    // TC-PIX-01: Out-of-bounds coordinate rejected (no clamp).
    #[test]
    fn oob_draw_pixel_rejected() {
        let mut doc = make_rgba_doc(4, 4);
        let err = apply_draw_pixel_raw(
            &mut doc,
            None,
            None,
            None,
            0,
            Coord { x: 4, y: 0 },
            Color::Rgba(255, 0, 0, 255),
        );
        assert!(matches!(err, Err(CoreError::InvalidParams(_))));
    }

    // TC-PIX-02: Locked layer → LockedLayer error.
    #[test]
    fn locked_layer_draw_fails() {
        let mut doc = make_locked_doc();
        let err = apply_draw_pixel_raw(
            &mut doc,
            None,
            None,
            None,
            0,
            Coord { x: 0, y: 0 },
            Color::Rgba(255, 0, 0, 255),
        );
        assert!(matches!(err, Err(CoreError::LockedLayer)));
    }

    // TC-PIX-03: SetPixels clips OOB entries — in-bounds pixels ARE written.
    #[test]
    fn set_pixels_clips_oob_entry() {
        let mut doc = make_rgba_doc(4, 4);
        let entries = vec![
            PixelEntry {
                at: Coord { x: 0, y: 0 },
                color: Color::Rgba(255, 0, 0, 255),
            },
            PixelEntry {
                at: Coord { x: 99, y: 0 },
                color: Color::Rgba(0, 255, 0, 255),
            }, // OOB — silently clipped
        ];
        let (_, _, affected) =
            apply_set_pixels_raw(&mut doc, None, None, None, 0, entries).unwrap();
        // Only the in-bounds entry is written.
        assert_eq!(affected, 1, "affected must equal in-bounds count");
        assert!(
            doc.cels[0].buffer.get(0, 0).is_some(),
            "(0,0) must have been written"
        );
    }

    // TC-PIX-06: SetPixels clips entries past the canvas edge; in-bounds are written.
    #[test]
    fn set_pixels_clips_out_of_bounds() {
        let mut doc = make_rgba_doc(4, 4);
        let entries = vec![
            // in-bounds
            PixelEntry {
                at: Coord { x: 0, y: 0 },
                color: Color::Rgba(1, 2, 3, 255),
            },
            PixelEntry {
                at: Coord { x: 3, y: 3 },
                color: Color::Rgba(4, 5, 6, 255),
            },
            // OOB: x == width (edge, exclusive)
            PixelEntry {
                at: Coord { x: 4, y: 0 },
                color: Color::Rgba(7, 8, 9, 255),
            },
            // OOB: y == height (edge, exclusive)
            PixelEntry {
                at: Coord { x: 0, y: 4 },
                color: Color::Rgba(10, 11, 12, 255),
            },
            // OOB: far outside
            PixelEntry {
                at: Coord { x: 100, y: 100 },
                color: Color::Rgba(0, 0, 0, 255),
            },
        ];
        let (_, _, affected) =
            apply_set_pixels_raw(&mut doc, None, None, None, 0, entries).unwrap();
        // 2 in-bounds, 3 clipped.
        assert_eq!(affected, 2, "exactly 2 in-bounds entries should be written");
        // Verify pixels were actually written.
        assert!(
            doc.cels[0].buffer.get(0, 0).is_some(),
            "(0,0) must be written"
        );
        assert!(
            doc.cels[0].buffer.get(3, 3).is_some(),
            "(3,3) must be written"
        );
    }

    // TC-PIX-RECT: get_cel_pixels_rect_from_doc matches the window of the full cel.
    #[test]
    fn cel_pixels_rect_matches_full_window() {
        let mut doc = make_rgba_doc(8, 8);
        apply_set_pixels_raw(
            &mut doc,
            None,
            None,
            None,
            0,
            vec![
                PixelEntry {
                    at: Coord { x: 2, y: 3 },
                    color: Color::Rgba(10, 20, 30, 255),
                },
                PixelEntry {
                    at: Coord { x: 4, y: 5 },
                    color: Color::Rgba(40, 50, 60, 255),
                },
                PixelEntry {
                    at: Coord { x: 3, y: 4 },
                    color: Color::Rgba(70, 80, 90, 255),
                },
            ],
        )
        .unwrap();

        let full = get_cel_pixels_from_doc(&doc, 0, 0);
        let (rx, ry, rw, rh) = (2u32, 3u32, 3u32, 3u32);
        let rect = get_cel_pixels_rect_from_doc(&doc, 0, 0, rx, ry, rw, rh);

        assert_eq!(rect.len(), (rw * rh * 4) as usize);
        let w = doc.width;
        for row in 0..rh {
            for col in 0..rw {
                let full_idx = (((ry + row) * w + (rx + col)) * 4) as usize;
                let rect_idx = ((row * rw + col) * 4) as usize;
                assert_eq!(
                    rect[rect_idx..rect_idx + 4],
                    full[full_idx..full_idx + 4],
                    "mismatch at ({}, {})",
                    rx + col,
                    ry + row,
                );
            }
        }
    }

    // TC-PIX-04: SetPixels batch size cap.
    #[test]
    fn set_pixels_batch_cap() {
        let mut doc = make_rgba_doc(4, 4);
        let entries: Vec<PixelEntry> = (0..MAX_BATCH + 1)
            .map(|_| PixelEntry {
                at: Coord { x: 0, y: 0 },
                color: Color::Rgba(0, 0, 0, 255),
            })
            .collect();
        let err = apply_set_pixels_raw(&mut doc, None, None, None, 0, entries);
        assert!(matches!(err, Err(CoreError::InvalidParams(_))));
    }

    // TC-PIX-05: Erase sets pixel to transparent.
    #[test]
    fn erase_makes_transparent() {
        let mut doc = make_rgba_doc(4, 4);
        // First draw a pixel.
        apply_draw_pixel_raw(
            &mut doc,
            None,
            None,
            None,
            0,
            Coord { x: 2, y: 2 },
            Color::Rgba(100, 0, 0, 255),
        )
        .unwrap();
        assert_eq!(doc.cels[0].buffer.get(2, 2), Some([100, 0, 0, 255]));
        // Erase it.
        apply_erase_raw(&mut doc, None, None, None, 0, Coord { x: 2, y: 2 }).unwrap();
        assert_eq!(doc.cels[0].buffer.get(2, 2), None);
    }

    // TC-PIX-06: Erase locked layer → LockedLayer.
    #[test]
    fn erase_locked_layer() {
        let mut doc = make_locked_doc();
        let err = apply_erase_raw(&mut doc, None, None, None, 0, Coord { x: 0, y: 0 });
        assert!(matches!(err, Err(CoreError::LockedLayer)));
    }

    // TC-PIX-07: ClearLayer removes all pixels and inverse patch restores them.
    #[test]
    fn clear_layer_and_inverse() {
        let mut doc = make_rgba_doc(4, 4);
        // Draw two pixels.
        apply_draw_pixel_raw(
            &mut doc,
            None,
            None,
            None,
            0,
            Coord { x: 0, y: 0 },
            Color::Rgba(1, 2, 3, 255),
        )
        .unwrap();
        apply_draw_pixel_raw(
            &mut doc,
            None,
            None,
            None,
            0,
            Coord { x: 1, y: 1 },
            Color::Rgba(4, 5, 6, 255),
        )
        .unwrap();
        // Clear.
        let id = doc.layers[0].id.to_string();
        let (inv, _dir, affected) =
            apply_clear_layer_raw(&mut doc, None, Some(&id), None, 0).unwrap();
        assert_eq!(affected, 2);
        assert_eq!(doc.cels[0].buffer.get(0, 0), None);
        assert_eq!(doc.cels[0].buffer.get(1, 1), None);
        // Apply inverse → pixels restored.
        for (x, y, rgba) in &inv.pixels {
            doc.cels[0].buffer.set(*x, *y, *rgba);
        }
        assert_eq!(doc.cels[0].buffer.get(0, 0), Some([1, 2, 3, 255]));
        assert_eq!(doc.cels[0].buffer.get(1, 1), Some([4, 5, 6, 255]));
    }

    // TC-PIX-08: ClearLayer on locked layer → LockedLayer.
    #[test]
    fn clear_locked_layer() {
        let mut doc = make_locked_doc();
        let id = doc.layers[0].id.to_string();
        let err = apply_clear_layer_raw(&mut doc, None, Some(&id), None, 0);
        assert!(matches!(err, Err(CoreError::LockedLayer)));
    }

    // TC-PIX-09: get_pixels reads composited canvas.
    #[test]
    fn get_pixels_read() {
        let mut doc = make_rgba_doc(4, 4);
        apply_draw_pixel_raw(
            &mut doc,
            None,
            None,
            None,
            0,
            Coord { x: 1, y: 1 },
            Color::Rgba(10, 20, 30, 255),
        )
        .unwrap();
        let pixels = get_pixels_from_doc(&doc, None, 0, 0, 4, 4).unwrap();
        assert_eq!(pixels.len(), 16);
        // Pixel at (1,1) = index 1*4+1 = 5.
        assert!(matches!(pixels[5], Color::Rgba(10, 20, 30, 255)));
        // Transparent pixel.
        assert!(matches!(pixels[0], Color::Rgba(0, 0, 0, 0)));
    }

    // TC-PIX-10: get_pixels OOB region → error.
    #[test]
    fn get_pixels_oob() {
        let doc = make_rgba_doc(4, 4);
        let err = get_pixels_from_doc(&doc, None, 3, 3, 2, 2);
        assert!(matches!(err, Err(CoreError::InvalidParams(_))));
    }

    // TC-PIX-11: SetPixels locked layer error.
    #[test]
    fn set_pixels_locked() {
        let mut doc = make_locked_doc();
        let entries = vec![PixelEntry {
            at: Coord { x: 0, y: 0 },
            color: Color::Rgba(0, 0, 0, 255),
        }];
        assert!(matches!(
            apply_set_pixels_raw(&mut doc, None, None, None, 0, entries),
            Err(CoreError::LockedLayer)
        ));
    }

    // TC-PIX-12: DrawPixel returns correct inverse/direct patches.
    #[test]
    fn draw_pixel_patches() {
        let mut doc = make_rgba_doc(4, 4);
        let (inv, dir, affected) = apply_draw_pixel_raw(
            &mut doc,
            None,
            None,
            None,
            0,
            Coord { x: 2, y: 3 },
            Color::Rgba(7, 8, 9, 255),
        )
        .unwrap();
        assert_eq!(affected, 1);
        assert_eq!(inv.pixels[0].2, [0u8; 4], "inverse = was transparent");
        assert_eq!(dir.pixels[0].2, [7, 8, 9, 255], "direct = new color");
    }

    // TC-PIX-13: Frame-targeted write hits target cel, not active frame.
    #[test]
    fn frame_targeted_write_hits_correct_cel() {
        use drawkov_model::{Cel, Frame};
        use uuid::Uuid;
        // Build a 2-frame doc with active_frame = 0.
        let mut doc = make_rgba_doc(4, 4);
        // Add a second frame.
        let frame2 = Frame {
            id: Uuid::new_v4(),
            index: 1,
            duration_ms: 100,
        };
        let frame2_id = frame2.id;
        let layer_id = doc.layers[0].id;
        doc.frames.push(frame2);
        doc.cels.push(Cel {
            id: Uuid::new_v4(),
            frame_id: frame2_id,
            layer_id,
            linked_cel_id: None,
            buffer: PixelBuffer::new(4, 4),
        });
        assert_eq!(doc.active_frame, 0, "pre: active_frame must be 0");

        // Write to frame 1 (non-active).
        apply_draw_pixel_raw(
            &mut doc,
            None,
            None,
            None,
            1, // target frame 1
            Coord { x: 0, y: 0 },
            Color::Rgba(99, 88, 77, 255),
        )
        .unwrap();

        // active_frame must NOT have changed.
        assert_eq!(
            doc.active_frame, 0,
            "active_frame must be unchanged after targeted write"
        );

        // Frame 0 (active) pixel must be empty.
        let frame0_id = doc.frames[0].id;
        let cel0 = doc
            .cels
            .iter()
            .find(|c| c.frame_id == frame0_id && c.layer_id == layer_id)
            .unwrap();
        assert_eq!(cel0.buffer.get(0, 0), None, "frame 0 must be untouched");

        // Frame 1 pixel must be written.
        let cel1 = doc
            .cels
            .iter()
            .find(|c| c.frame_id == frame2_id && c.layer_id == layer_id)
            .unwrap();
        assert_eq!(
            cel1.buffer.get(0, 0),
            Some([99, 88, 77, 255]),
            "frame 1 must have the pixel"
        );
    }

    // TC-PIX-14: get_pixels_at reads non-active frame without mutating active_frame.
    #[test]
    fn get_pixels_at_reads_non_active_frame() {
        use drawkov_model::{Cel, Frame};
        use uuid::Uuid;
        let mut doc = make_rgba_doc(4, 4);
        // Write red pixel to frame 0 (active).
        apply_draw_pixel_raw(
            &mut doc,
            None,
            None,
            None,
            0,
            Coord { x: 0, y: 0 },
            Color::Rgba(255, 0, 0, 255),
        )
        .unwrap();

        // Add frame 1 with a green pixel.
        let frame2 = Frame {
            id: Uuid::new_v4(),
            index: 1,
            duration_ms: 100,
        };
        let frame2_id = frame2.id;
        let layer_id = doc.layers[0].id;
        doc.frames.push(frame2);
        let mut buf2 = PixelBuffer::new(4, 4);
        buf2.set(0, 0, [0, 255, 0, 255]);
        doc.cels.push(Cel {
            id: Uuid::new_v4(),
            frame_id: frame2_id,
            layer_id,
            linked_cel_id: None,
            buffer: buf2,
        });

        // Reading frame 1 returns the green pixel.
        let pixels = get_pixels_from_doc(&doc, Some(1), 0, 0, 1, 1).unwrap();
        assert_eq!(
            pixels,
            vec![Color::Rgba(0, 255, 0, 255)],
            "should read frame 1 green"
        );

        // active_frame unchanged.
        assert_eq!(
            doc.active_frame, 0,
            "active_frame must not change after get_pixels_from_doc"
        );

        // Reading frame 0 (via None) still gets the red pixel.
        let pixels0 = get_pixels_from_doc(&doc, None, 0, 0, 1, 1).unwrap();
        assert_eq!(
            pixels0,
            vec![Color::Rgba(255, 0, 0, 255)],
            "frame 0 should still be red"
        );
    }

    // TC-PIX-15: get_pixels follows linked_cel_id (linked cel reads source buffer).
    #[test]
    fn get_pixels_follows_link() {
        use crate::ops::anim::apply_link_cel;
        use drawkov_model::{Cel, Frame};
        use uuid::Uuid;

        // Build a 2-frame, 1-layer RGBA doc (frame 0 = active, frame 1 = link target).
        let mut doc = make_rgba_doc(4, 4);
        let frame1 = Frame {
            id: Uuid::new_v4(),
            index: 1,
            duration_ms: 100,
        };
        let frame1_id = frame1.id;
        let layer_id = doc.layers[0].id;
        doc.frames.push(frame1);
        doc.cels.push(Cel {
            id: Uuid::new_v4(),
            frame_id: frame1_id,
            layer_id,
            linked_cel_id: None,
            buffer: PixelBuffer::new(4, 4),
        });

        // Before any linking: unlinked empty cel at frame 1 must read transparent.
        let pre_link = get_pixels_from_doc(&doc, Some(1), 1, 1, 1, 1).unwrap();
        assert_eq!(
            pre_link,
            vec![Color::Rgba(0, 0, 0, 0)],
            "unlinked empty cel must be transparent (no-link path)"
        );

        // Write a distinctive pixel into frame 0 at (1, 1).
        apply_draw_pixel_raw(
            &mut doc,
            None,
            None,
            None,
            0,
            Coord { x: 1, y: 1 },
            Color::Rgba(77, 88, 99, 255),
        )
        .unwrap();

        // Link frame 1 → frame 0 on layer 0.
        // apply_link_cel clears frame 1's buffer and sets its linked_cel_id = frame 0 cel id.
        apply_link_cel(&mut doc, 1, 0, 0).unwrap();

        // Reading frame 1 must resolve through the link and return the source pixel.
        let pixels = get_pixels_from_doc(&doc, Some(1), 1, 1, 1, 1).unwrap();
        assert_eq!(
            pixels,
            vec![Color::Rgba(77, 88, 99, 255)],
            "linked cel must return source buffer pixel, not empty/transparent"
        );
    }
}
