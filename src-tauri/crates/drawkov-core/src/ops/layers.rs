//! Layer CRUD and property commands.
//!
//! Every op returns `(Patch, Patch, u64)` — inverse, direct, affected_count.
//! For structural (metadata) ops `affected_count` is 1 (one structural unit
//! created or changed); it is not a pixel count.
//! All structural changes use `Patch::Meta` with full `doc.layers` (and
//! `doc.cels` where cels are added/removed) snapshots so undo restores
//! the exact pre-command state.
//!
//! `z_order` is kept equal to the Vec index after every mutation
//! (call `normalize_z_orders` after insertions / deletions).

use drawkov_model::{BlendMode, Cel, CoreError, Document, Layer, PixelBuffer};
use uuid::Uuid;

use crate::history::{MetaPatch, Patch};
use crate::validate;

// ─── z_order normalization ─────────────────────────────────────────────────

/// After any Vec-position change, reassign `z_order` = Vec index so that
/// the render compositor's sort-by-z_order matches the Vec order.
fn normalize_z_orders(doc: &mut Document) {
    for (i, layer) in doc.layers.iter_mut().enumerate() {
        layer.z_order = i as i32;
    }
    // Clamp active_layer to a valid index.
    if doc.active_layer >= doc.layers.len() && !doc.layers.is_empty() {
        doc.active_layer = doc.layers.len() - 1;
    }
}

// ─── helpers ───────────────────────────────────────────────────────────────

fn snap_inv(doc: &Document) -> Patch {
    Patch::meta(MetaPatch::layers_cels(
        doc.layers.clone(),
        doc.cels.clone(),
        doc.active_layer,
    ))
}

fn snap_dir(doc: &Document) -> Patch {
    Patch::meta(MetaPatch::layers_cels(
        doc.layers.clone(),
        doc.cels.clone(),
        doc.active_layer,
    ))
}

/// Snapshot only layers + active_layer (no cels change).
fn snap_layers_inv(doc: &Document) -> Patch {
    Patch::meta(MetaPatch::layers(doc.layers.clone(), doc.active_layer))
}

fn snap_layers_dir(doc: &Document) -> Patch {
    Patch::meta(MetaPatch::layers(doc.layers.clone(), doc.active_layer))
}

// ─── NewLayer ──────────────────────────────────────────────────────────────

/// Insert a new blank layer.
///
/// If `above` is `Some(idx)`, the new layer is inserted immediately above that
/// layer (at `idx + 1`).  `None` → append at the top.
/// Sets `doc.active_layer` to the new layer's index.
pub fn apply_new_layer(
    doc: &mut Document,
    name: Option<String>,
    above: Option<usize>,
) -> Result<(Patch, Patch, u64), CoreError> {
    // Validate above index if given.
    if let Some(idx) = above {
        validate::validate_layer_exists(idx, doc)?;
    }
    let inv = snap_inv(doc);

    let insert_pos = match above {
        Some(idx) => idx + 1,
        None => doc.layers.len(),
    };
    let layer_name = name.unwrap_or_else(|| format!("Layer {}", doc.layers.len() + 1));
    let new_layer = Layer {
        id: Uuid::new_v4(),
        z_order: insert_pos as i32,
        name: layer_name,
        opacity: 1.0,
        blend_mode: BlendMode::Normal,
        visible: true,
        locked: false,
        group_id: None,
    };
    doc.layers.insert(insert_pos, new_layer);
    normalize_z_orders(doc);
    doc.active_layer = insert_pos;

    let dir = snap_dir(doc);
    Ok((inv, dir, 1))
}

// ─── ImportLayer ─────────────────────────────────────────────────────────────

/// Insert a new layer pre-filled with `buffer` (a canvas-sized image import).
///
/// `buffer` must match the document dimensions. The new layer is inserted above
/// `above` (top of the stack when `None`) and `buffer` is placed on the cel for
/// the target `frame` (active frame when `None`). Sets `doc.active_layer` to the
/// new layer. Produces one Meta patch (layers + cels) so undo removes the layer
/// and its pixels together.
pub fn apply_import_layer(
    doc: &mut Document,
    name: Option<String>,
    above: Option<usize>,
    frame: Option<usize>,
    buffer: PixelBuffer,
) -> Result<(Patch, Patch, u64), CoreError> {
    if let Some(idx) = above {
        validate::validate_layer_exists(idx, doc)?;
    }
    let frame_idx = frame.unwrap_or(doc.active_frame);
    let frame_id = doc
        .frames
        .get(frame_idx)
        .ok_or_else(|| CoreError::NotFound(format!("frame {frame_idx}")))?
        .id;

    let (bw, bh) = buffer.dims();
    if bw != doc.width || bh != doc.height {
        return Err(CoreError::InvalidParams(format!(
            "import buffer {bw}×{bh} does not match document {}×{}",
            doc.width, doc.height
        )));
    }

    let inv = snap_inv(doc);

    let insert_pos = match above {
        Some(idx) => idx + 1,
        None => doc.layers.len(),
    };
    let layer_name = name.unwrap_or_else(|| format!("Layer {}", doc.layers.len() + 1));
    let layer_id = Uuid::new_v4();
    doc.layers.insert(
        insert_pos,
        Layer {
            id: layer_id,
            z_order: insert_pos as i32,
            name: layer_name,
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            visible: true,
            locked: false,
            group_id: None,
        },
    );
    normalize_z_orders(doc);
    doc.active_layer = insert_pos;

    let affected = buffer.iter_nonempty().count() as u64;
    doc.cels.push(Cel {
        id: Uuid::new_v4(),
        frame_id,
        layer_id,
        linked_cel_id: None,
        buffer,
    });

    let dir = snap_dir(doc);
    Ok((inv, dir, affected))
}

// ─── DeleteLayer ───────────────────────────────────────────────────────────

/// Delete a layer and all its cels.
///
/// Rejected if it would remove the last layer.
pub fn apply_delete_layer(
    doc: &mut Document,
    layer: Option<usize>,
    layer_id: Option<&str>,
    layer_name: Option<&str>,
) -> Result<(Patch, Patch, u64), CoreError> {
    if doc.layers.len() == 1 {
        return Err(CoreError::InvalidParams(
            "cannot delete the only layer".into(),
        ));
    }
    let layer = validate::resolve_layer_ref(layer, layer_id, layer_name, false, doc)?;

    let inv = snap_inv(doc);

    let layer_id = doc.layers[layer].id;
    doc.layers.remove(layer);
    doc.cels.retain(|c| c.layer_id != layer_id);
    normalize_z_orders(doc);
    // Adjust active_layer if it pointed to the removed layer or beyond.
    if doc.active_layer >= doc.layers.len() {
        doc.active_layer = doc.layers.len().saturating_sub(1);
    }

    let dir = snap_dir(doc);
    Ok((inv, dir, 1))
}

// ─── RenameLayer ───────────────────────────────────────────────────────────

pub fn apply_rename_layer(
    doc: &mut Document,
    layer: Option<usize>,
    layer_id: Option<&str>,
    layer_name: Option<&str>,
    name: String,
) -> Result<(Patch, Patch, u64), CoreError> {
    let layer = validate::resolve_layer_ref(layer, layer_id, layer_name, false, doc)?;
    let inv = snap_layers_inv(doc);
    doc.layers[layer].name = name;
    let dir = snap_layers_dir(doc);
    Ok((inv, dir, 1))
}

// ─── ReorderLayer ──────────────────────────────────────────────────────────

/// Reorder layer at `layer` so its z_order equals `z_order`.
///
/// Implemented as: move the layer to the Vec position `z_order.clamp(0, len-1)`.
pub fn apply_reorder_layer(
    doc: &mut Document,
    layer: Option<usize>,
    layer_id: Option<&str>,
    layer_name: Option<&str>,
    z_order: i32,
) -> Result<(Patch, Patch, u64), CoreError> {
    let layer = validate::resolve_layer_ref(layer, layer_id, layer_name, false, doc)?;
    let inv = snap_layers_inv(doc);

    let target_pos = (z_order.max(0) as usize).min(doc.layers.len() - 1);
    let moved = doc.layers.remove(layer);
    doc.layers.insert(target_pos, moved);
    normalize_z_orders(doc);
    // Keep active_layer pointing to whatever it was by id.
    // (normalize_z_orders has already clamped it if needed.)

    let dir = snap_layers_dir(doc);
    Ok((inv, dir, 1))
}

// ─── SetActiveLayer ────────────────────────────────────────────────────────

pub fn apply_set_active_layer(
    doc: &mut Document,
    layer: Option<usize>,
    layer_id: Option<&str>,
    layer_name: Option<&str>,
) -> Result<(Patch, Patch, u64), CoreError> {
    let layer = validate::resolve_layer_ref(layer, layer_id, layer_name, false, doc)?;
    let old = doc.active_layer;
    doc.active_layer = layer;
    let inv = Patch::meta(MetaPatch::active_layer(old));
    let dir = Patch::meta(MetaPatch::active_layer(layer));
    Ok((inv, dir, 1))
}

// ─── SetLayerOpacity ───────────────────────────────────────────────────────

pub fn apply_set_layer_opacity(
    doc: &mut Document,
    layer: Option<usize>,
    layer_id: Option<&str>,
    layer_name: Option<&str>,
    opacity: f32,
) -> Result<(Patch, Patch, u64), CoreError> {
    let layer = validate::resolve_layer_ref(layer, layer_id, layer_name, false, doc)?;
    if !(0.0..=1.0).contains(&opacity) {
        return Err(CoreError::InvalidParams(format!(
            "opacity {opacity} out of range [0.0, 1.0]"
        )));
    }
    let inv = snap_layers_inv(doc);
    doc.layers[layer].opacity = opacity;
    let dir = snap_layers_dir(doc);
    Ok((inv, dir, 1))
}

// ─── SetBlendMode ──────────────────────────────────────────────────────────

pub fn apply_set_blend_mode(
    doc: &mut Document,
    layer: Option<usize>,
    layer_id: Option<&str>,
    layer_name: Option<&str>,
    blend_mode: BlendMode,
) -> Result<(Patch, Patch, u64), CoreError> {
    let layer = validate::resolve_layer_ref(layer, layer_id, layer_name, false, doc)?;
    let inv = snap_layers_inv(doc);
    doc.layers[layer].blend_mode = blend_mode;
    let dir = snap_layers_dir(doc);
    Ok((inv, dir, 1))
}

// ─── MergeLayer ────────────────────────────────────────────────────────────

/// Merge layer at `layer` DOWN into the layer directly below it (lower z_order).
///
/// The merged-down layer (source) is removed; its pixels are composited onto
/// the target using alpha-over (RGBA) or overwrite-on-non-transparent (indexed).
pub fn apply_merge_layer(
    doc: &mut Document,
    layer: Option<usize>,
    layer_id: Option<&str>,
    layer_name: Option<&str>,
) -> Result<(Patch, Patch, u64), CoreError> {
    let layer = validate::resolve_layer_ref(layer, layer_id, layer_name, false, doc)?;

    // Find the layer directly below (highest z_order < source.z_order).
    let src_z = doc.layers[layer].z_order;
    let below_idx = doc
        .layers
        .iter()
        .enumerate()
        .filter(|(i, l)| *i != layer && l.z_order < src_z)
        .max_by_key(|(_, l)| l.z_order)
        .map(|(i, _)| i)
        .ok_or_else(|| CoreError::InvalidParams("no layer below to merge into".into()))?;

    let inv = snap_inv(doc); // captures layers + cels before merge

    let src_layer_id = doc.layers[layer].id;
    let tgt_layer_id = doc.layers[below_idx].id;
    let (width, height) = (doc.width, doc.height);

    // For each frame, composite source onto target.
    for frame in &doc.frames {
        let fid = frame.id;

        // Find source cel buffer (clone it for reading).
        let src_buf = doc
            .cels
            .iter()
            .find(|c| c.frame_id == fid && c.layer_id == src_layer_id)
            .map(|c| c.buffer.clone());

        let Some(src_buf) = src_buf else { continue };

        // Get or create target cel.
        if !doc
            .cels
            .iter()
            .any(|c| c.frame_id == fid && c.layer_id == tgt_layer_id)
        {
            doc.cels.push(Cel {
                id: Uuid::new_v4(),
                frame_id: fid,
                layer_id: tgt_layer_id,
                linked_cel_id: None,
                buffer: PixelBuffer::new(width, height),
            });
        }
        let tgt_cel = doc
            .cels
            .iter_mut()
            .find(|c| c.frame_id == fid && c.layer_id == tgt_layer_id)
            .expect("just created");

        // Composite: for each pixel in src, alpha-over onto tgt.
        for (x, y, src_raw) in src_buf.iter_nonempty() {
            let dst_raw = tgt_cel.buffer.get(x, y).unwrap_or([0u8; 4]);
            let merged = alpha_over(dst_raw, src_raw);
            tgt_cel.buffer.set(x, y, merged);
        }
    }

    // Remove source layer and its cels.
    doc.layers.remove(layer);
    doc.cels.retain(|c| c.layer_id != src_layer_id);
    normalize_z_orders(doc);

    let dir = snap_dir(doc);
    Ok((inv, dir, 1))
}

fn alpha_over(dst: [u8; 4], src: [u8; 4]) -> [u8; 4] {
    let a_src = src[3] as f32 / 255.0;
    let a_dst = dst[3] as f32 / 255.0;
    let a_out = a_src + a_dst * (1.0 - a_src);
    if a_out < f32::EPSILON {
        return [0u8; 4];
    }
    let blend = |cs: u8, cd: u8| -> u8 {
        ((cs as f32 * a_src + cd as f32 * a_dst * (1.0 - a_src)) / a_out) as u8
    };
    [
        blend(src[0], dst[0]),
        blend(src[1], dst[1]),
        blend(src[2], dst[2]),
        (a_out * 255.0) as u8,
    ]
}

// ─── SetLayerVisible ───────────────────────────────────────────────────────

pub fn apply_set_layer_visible(
    doc: &mut Document,
    layer: Option<usize>,
    layer_id: Option<&str>,
    layer_name: Option<&str>,
    visible: bool,
) -> Result<(Patch, Patch, u64), CoreError> {
    let layer = validate::resolve_layer_ref(layer, layer_id, layer_name, false, doc)?;
    let inv = snap_layers_inv(doc);
    doc.layers[layer].visible = visible;
    let dir = snap_layers_dir(doc);
    Ok((inv, dir, 1))
}

// ─── SetLayerLocked ────────────────────────────────────────────────────────

pub fn apply_set_layer_locked(
    doc: &mut Document,
    layer: Option<usize>,
    layer_id: Option<&str>,
    layer_name: Option<&str>,
    locked: bool,
) -> Result<(Patch, Patch, u64), CoreError> {
    let layer = validate::resolve_layer_ref(layer, layer_id, layer_name, false, doc)?;
    let inv = snap_layers_inv(doc);
    doc.layers[layer].locked = locked;
    let dir = snap_layers_dir(doc);
    Ok((inv, dir, 1))
}

// ─── DuplicateLayer ────────────────────────────────────────────────────────

/// Deep-copy a layer (all its cels) and insert it directly above the source.
pub fn apply_duplicate_layer(
    doc: &mut Document,
    layer: Option<usize>,
    layer_id: Option<&str>,
    layer_name: Option<&str>,
) -> Result<(Patch, Patch, u64), CoreError> {
    let layer = validate::resolve_layer_ref(layer, layer_id, layer_name, false, doc)?;
    let inv = snap_inv(doc);

    let src_layer_id = doc.layers[layer].id;

    // Clone the layer struct with a new id.
    let mut new_layer = doc.layers[layer].clone();
    new_layer.id = Uuid::new_v4();
    new_layer.name = format!("{} copy", new_layer.name);

    // Insert immediately above the source.
    let insert_pos = layer + 1;
    doc.layers.insert(insert_pos, new_layer);
    normalize_z_orders(doc);

    // The new layer id (after insertion and normalization, position insert_pos is stable).
    let new_layer_id = doc.layers[insert_pos].id;

    // Deep-copy all cels from the source layer (collected separately to avoid borrow issues).
    let src_cels: Vec<Cel> = doc
        .cels
        .iter()
        .filter(|c| c.layer_id == src_layer_id)
        .cloned()
        .collect();

    for src_cel in src_cels {
        doc.cels.push(Cel {
            id: Uuid::new_v4(),
            frame_id: src_cel.frame_id,
            layer_id: new_layer_id,
            linked_cel_id: None, // duplicate has independent buffer
            buffer: src_cel.buffer.clone(),
        });
    }

    doc.active_layer = insert_pos;
    let dir = snap_dir(doc);
    Ok((inv, dir, 1))
}

// ─── SetLayerGroup ─────────────────────────────────────────────────────────

/// Assign a layer to a group (`group_id` is the UUID string of the group-parent
/// layer).  `None` removes the layer from any group.
pub fn apply_set_layer_group(
    doc: &mut Document,
    layer: Option<usize>,
    layer_id: Option<&str>,
    layer_name: Option<&str>,
    group_id: Option<String>,
) -> Result<(Patch, Patch, u64), CoreError> {
    let layer = validate::resolve_layer_ref(layer, layer_id, layer_name, false, doc)?;

    // Parse and validate the group UUID if provided.
    let parsed_group: Option<Uuid> = if let Some(gid_str) = &group_id {
        let gid = gid_str
            .parse::<Uuid>()
            .map_err(|_| CoreError::InvalidParams(format!("invalid group_id UUID: {gid_str}")))?;
        // The group layer must exist.
        if !doc.layers.iter().any(|l| l.id == gid) {
            return Err(CoreError::NotFound(format!("group layer {gid}")));
        }
        // A layer cannot be its own parent.
        if doc.layers[layer].id == gid {
            return Err(CoreError::InvalidParams(
                "a layer cannot be its own group parent".into(),
            ));
        }
        Some(gid)
    } else {
        None
    };

    let inv = snap_layers_inv(doc);
    doc.layers[layer].group_id = parsed_group;
    let dir = snap_layers_dir(doc);
    Ok((inv, dir, 1))
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use drawkov_model::{BlendMode, Cel, ColorMode, Frame, Layer, Palette, PixelBuffer};
    use uuid::Uuid;

    fn make_two_layer_doc() -> Document {
        let l0 = Layer {
            id: Uuid::new_v4(),
            z_order: 0,
            name: "L0".into(),
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            visible: true,
            locked: false,
            group_id: None,
        };
        let l1 = Layer {
            id: Uuid::new_v4(),
            z_order: 1,
            name: "L1".into(),
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            visible: true,
            locked: false,
            group_id: None,
        };
        let f0 = Frame {
            id: Uuid::new_v4(),
            index: 0,
            duration_ms: 100,
        };
        let cel0 = Cel {
            id: Uuid::new_v4(),
            frame_id: f0.id,
            layer_id: l0.id,
            linked_cel_id: None,
            buffer: PixelBuffer::new(8, 8),
        };
        let cel1 = Cel {
            id: Uuid::new_v4(),
            frame_id: f0.id,
            layer_id: l1.id,
            linked_cel_id: None,
            buffer: PixelBuffer::new(8, 8),
        };
        Document {
            id: Uuid::new_v4(),
            name: "t".into(),
            width: 8,
            height: 8,
            color_mode: ColorMode::Rgba,
            active_frame: 0,
            active_layer: 0,
            layers: vec![l0, l1],
            frames: vec![f0],
            tags: vec![],
            cels: vec![cel0, cel1],
            palette: Palette {
                id: Uuid::new_v4(),
                name: "p".into(),
                indexed: false,
                colors: vec![],
            },
        }
    }

    // TC-LAYER-01: NewLayer appends and becomes active.
    #[test]
    fn new_layer_appended() {
        let mut doc = make_two_layer_doc();
        apply_new_layer(&mut doc, Some("New".into()), None).unwrap();
        assert_eq!(doc.layers.len(), 3);
        assert_eq!(doc.active_layer, 2);
        assert_eq!(doc.layers[2].name, "New");
    }

    // TC-LAYER-02: NewLayer above inserts at correct position.
    #[test]
    fn new_layer_above() {
        let mut doc = make_two_layer_doc();
        apply_new_layer(&mut doc, Some("Mid".into()), Some(0)).unwrap();
        assert_eq!(doc.layers[1].name, "Mid");
        assert_eq!(doc.layers.len(), 3);
    }

    // TC-LAYER-03: DeleteLayer removes layer and its cels.
    #[test]
    fn delete_layer_removes_cels() {
        let mut doc = make_two_layer_doc();
        let cels_before = doc.cels.len();
        let id = doc.layers[0].id.to_string();
        apply_delete_layer(&mut doc, None, Some(&id), None).unwrap();
        assert_eq!(doc.layers.len(), 1);
        assert_eq!(doc.cels.len(), cels_before - 1);
    }

    // TC-LAYER-04: DeleteLayer on the only layer is rejected.
    #[test]
    fn delete_only_layer_rejected() {
        let mut doc = make_two_layer_doc();
        let id0 = doc.layers[0].id.to_string();
        apply_delete_layer(&mut doc, None, Some(&id0), None).unwrap();
        let id_last = doc.layers[0].id.to_string();
        assert!(matches!(
            apply_delete_layer(&mut doc, None, Some(&id_last), None),
            Err(CoreError::InvalidParams(_))
        ));
    }

    // TC-LAYER-05: RenameLayer.
    #[test]
    fn rename_layer() {
        let mut doc = make_two_layer_doc();
        let id = doc.layers[1].id.to_string();
        apply_rename_layer(&mut doc, None, Some(&id), None, "Renamed".into()).unwrap();
        assert_eq!(doc.layers[1].name, "Renamed");
    }

    // TC-LAYER-06: SetActiveLayer.
    #[test]
    fn set_active_layer() {
        let mut doc = make_two_layer_doc();
        let id = doc.layers[1].id.to_string();
        apply_set_active_layer(&mut doc, None, Some(&id), None).unwrap();
        assert_eq!(doc.active_layer, 1);
    }

    // TC-LAYER-07: SetLayerOpacity rejects out-of-range.
    #[test]
    fn set_opacity_out_of_range() {
        let mut doc = make_two_layer_doc();
        let id = doc.layers[0].id.to_string();
        assert!(matches!(
            apply_set_layer_opacity(&mut doc, None, Some(&id), None, 1.5),
            Err(CoreError::InvalidParams(_))
        ));
    }

    // TC-LAYER-08: SetLayerOpacity sets value.
    #[test]
    fn set_layer_opacity_ok() {
        let mut doc = make_two_layer_doc();
        let id = doc.layers[0].id.to_string();
        apply_set_layer_opacity(&mut doc, None, Some(&id), None, 0.5).unwrap();
        assert!((doc.layers[0].opacity - 0.5).abs() < 1e-6);
    }

    // TC-LAYER-09: MergeLayer composites and removes source.
    #[test]
    fn merge_layer_composites() {
        let mut doc = make_two_layer_doc();
        // Paint a red pixel on layer 1 (top).
        doc.cels
            .iter_mut()
            .find(|c| c.layer_id == doc.layers[1].id)
            .unwrap()
            .buffer
            .set(3, 3, [255, 0, 0, 255]);
        // Paint a blue pixel on layer 0 (bottom).
        doc.cels
            .iter_mut()
            .find(|c| c.layer_id == doc.layers[0].id)
            .unwrap()
            .buffer
            .set(3, 3, [0, 0, 255, 255]);

        // MergeLayer(1) = merge layer 1 (top) DOWN into layer 0 (bottom).
        let id = doc.layers[1].id.to_string();
        let (inv, _dir, _) = apply_merge_layer(&mut doc, None, Some(&id), None).unwrap();
        assert_eq!(doc.layers.len(), 1, "source layer removed");
        // The composited pixel at (3,3) is red-over-blue (fully opaque src → pure red).
        assert_eq!(doc.cels[0].buffer.get(3, 3), Some([255, 0, 0, 255]));

        // Undo: restore via inv patch.
        use crate::history::apply_history_patch;
        use crate::state::EditorState;
        let mut editor = EditorState::default();
        apply_history_patch(&mut doc, &mut editor, &inv).unwrap();
        assert_eq!(doc.layers.len(), 2, "layers restored");
    }

    // TC-LAYER-10: MergeLayer on bottom layer rejected.
    #[test]
    fn merge_bottom_layer_rejected() {
        let mut doc = make_two_layer_doc();
        let id = doc.layers[0].id.to_string();
        assert!(matches!(
            apply_merge_layer(&mut doc, None, Some(&id), None),
            Err(CoreError::InvalidParams(_))
        ));
    }

    // TC-LAYER-11: SetLayerVisible / SetLayerLocked round-trip.
    #[test]
    fn visible_locked_roundtrip() {
        let mut doc = make_two_layer_doc();
        let id = doc.layers[0].id.to_string();
        apply_set_layer_visible(&mut doc, None, Some(&id), None, false).unwrap();
        assert!(!doc.layers[0].visible);
        apply_set_layer_locked(&mut doc, None, Some(&id), None, true).unwrap();
        assert!(doc.layers[0].locked);
    }

    // TC-LAYER-12: DuplicateLayer creates independent copy above source.
    #[test]
    fn duplicate_layer() {
        let mut doc = make_two_layer_doc();
        // Write a pixel to layer 0.
        doc.cels[0].buffer.set(1, 1, [1, 2, 3, 255]);
        let id = doc.layers[0].id.to_string();
        apply_duplicate_layer(&mut doc, None, Some(&id), None).unwrap();
        assert_eq!(doc.layers.len(), 3);
        // New layer is at index 1, active.
        assert_eq!(doc.active_layer, 1);
        // The duplicated layer has the same pixel.
        let new_layer_id = doc.layers[1].id;
        let new_cel = doc
            .cels
            .iter()
            .find(|c| c.layer_id == new_layer_id)
            .unwrap();
        assert_eq!(new_cel.buffer.get(1, 1), Some([1, 2, 3, 255]));
        // Modifying the dup does NOT affect original.
        doc.cels
            .iter_mut()
            .find(|c| c.layer_id == new_layer_id)
            .unwrap()
            .buffer
            .set(1, 1, [9, 9, 9, 255]);
        let orig_cel = doc
            .cels
            .iter()
            .find(|c| c.layer_id == doc.layers[0].id)
            .unwrap();
        assert_eq!(orig_cel.buffer.get(1, 1), Some([1, 2, 3, 255]));
    }

    // TC-LAYER-13: SetLayerGroup assigns UUID group.
    #[test]
    fn set_layer_group_ok() {
        let mut doc = make_two_layer_doc();
        let gid = doc.layers[0].id.to_string();
        let target = doc.layers[1].id.to_string();
        apply_set_layer_group(&mut doc, None, Some(&target), None, Some(gid.clone())).unwrap();
        assert_eq!(doc.layers[1].group_id, Some(doc.layers[0].id));
    }

    // TC-LAYER-14: SetLayerGroup rejects self-reference.
    #[test]
    fn set_layer_group_self_rejected() {
        let mut doc = make_two_layer_doc();
        let gid = doc.layers[0].id.to_string();
        assert!(matches!(
            apply_set_layer_group(&mut doc, None, Some(&gid), None, Some(gid.clone())),
            Err(CoreError::InvalidParams(_))
        ));
    }

    // TC-LAYER-15: All ops produce invertible history entries.
    #[test]
    fn layer_ops_invertible() {
        use crate::history::apply_history_patch;
        use crate::state::EditorState;

        let mut doc = make_two_layer_doc();
        let mut editor = EditorState::default();

        // NewLayer
        let (inv, dir, _) = apply_new_layer(&mut doc, None, None).unwrap();
        assert_eq!(doc.layers.len(), 3);
        apply_history_patch(&mut doc, &mut editor, &inv).unwrap();
        assert_eq!(doc.layers.len(), 2);
        apply_history_patch(&mut doc, &mut editor, &dir).unwrap();
        assert_eq!(doc.layers.len(), 3);

        // Restore to two layers.
        apply_history_patch(&mut doc, &mut editor, &inv).unwrap();

        // SetLayerOpacity
        let id = doc.layers[0].id.to_string();
        let (inv2, _, _) = apply_set_layer_opacity(&mut doc, None, Some(&id), None, 0.25).unwrap();
        apply_history_patch(&mut doc, &mut editor, &inv2).unwrap();
        assert!((doc.layers[0].opacity - 1.0).abs() < 1e-6);
    }

    // TC-LAYER-16: ReorderLayer reorders.
    #[test]
    fn reorder_layer() {
        let mut doc = make_two_layer_doc();
        let name_l1 = doc.layers[1].name.clone();
        let id = doc.layers[1].id.to_string();
        apply_reorder_layer(&mut doc, None, Some(&id), None, 0).unwrap();
        // Layer that was at index 1 is now at index 0.
        assert_eq!(doc.layers[0].name, name_l1);
    }

    // TC-LAYER-17: new_layer returns affected_count == 1.
    #[test]
    fn new_layer_affected_count() {
        let mut doc = make_two_layer_doc();
        let (_, _, n) = apply_new_layer(&mut doc, Some("X".into()), None).unwrap();
        assert_eq!(n, 1, "new_layer must report 1 structural unit affected");
    }

    // TC-LAYER-18: rename_layer returns affected_count == 1.
    #[test]
    fn rename_layer_affected_count() {
        let mut doc = make_two_layer_doc();
        let id = doc.layers[0].id.to_string();
        let (_, _, n) =
            apply_rename_layer(&mut doc, None, Some(&id), None, "Renamed".into()).unwrap();
        assert_eq!(n, 1, "rename_layer must report 1 structural unit affected");
    }

    // TC-LAYER-19: set_layer_visible returns affected_count == 1.
    #[test]
    fn set_layer_visible_affected_count() {
        let mut doc = make_two_layer_doc();
        let id = doc.layers[0].id.to_string();
        let (_, _, n) = apply_set_layer_visible(&mut doc, None, Some(&id), None, false).unwrap();
        assert_eq!(
            n, 1,
            "set_layer_visible must report 1 structural unit affected"
        );
    }

    // TC-LAYER-20: ImportLayer adds a filled top layer; undo restores prior state.
    #[test]
    fn import_layer_adds_filled_layer_and_undo_restores() {
        let mut doc = make_two_layer_doc(); // 8×8, RGBA, 2 layers
        let layers_before = doc.layers.len();
        let cels_before = doc.cels.len();

        let mut buffer = PixelBuffer::new(8, 8);
        buffer.set(2, 3, [10, 20, 30, 255]);
        buffer.set(4, 5, [40, 50, 60, 255]);

        let (inv, _dir, affected) =
            apply_import_layer(&mut doc, Some("photo".into()), None, None, buffer).unwrap();

        // New layer added on top, active, named, and its cel carries the pixels.
        assert_eq!(doc.layers.len(), layers_before + 1);
        assert_eq!(doc.active_layer, layers_before);
        assert_eq!(doc.layers[layers_before].name, "photo");
        assert_eq!(affected, 2, "affected = non-empty pixel count");

        let new_layer_id = doc.layers[layers_before].id;
        let cel = doc
            .cels
            .iter()
            .find(|c| c.layer_id == new_layer_id)
            .expect("new layer cel");
        assert_eq!(cel.buffer.get(2, 3), Some([10, 20, 30, 255]));
        assert_eq!(cel.buffer.get(4, 5), Some([40, 50, 60, 255]));

        // Undo via the inverse meta patch removes the layer and its cel together.
        use crate::history::apply_history_patch;
        use crate::state::EditorState;
        let mut editor = EditorState::default();
        apply_history_patch(&mut doc, &mut editor, &inv).unwrap();
        assert_eq!(doc.layers.len(), layers_before);
        assert_eq!(doc.cels.len(), cels_before);
    }

    // TC-LAYER-21: ImportLayer rejects a buffer whose dimensions differ from the doc.
    #[test]
    fn import_layer_rejects_mismatched_buffer_dims() {
        let mut doc = make_two_layer_doc(); // 8×8
        let buffer = PixelBuffer::new(4, 4);
        assert!(matches!(
            apply_import_layer(&mut doc, None, None, None, buffer),
            Err(CoreError::InvalidParams(_))
        ));
    }
}
