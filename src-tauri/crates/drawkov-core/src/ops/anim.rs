//! Animation commands: frames, tags, onion-skin, linked cels.
//!
//! ## Linked-cel semantics
//!
//! `LinkCel{frame, layer, linked_frame}` sets `linked_cel_id` on the
//! `(frame, layer)` cel so it points to the `(linked_frame, layer)` cel.
//! After linking, any write that goes through `get_cel_buffer_linked` in
//! the shapes / pixel modules will follow the link to the authoritative buffer,
//! so edits propagate automatically.  The linked cel's own buffer is unused.

use drawkov_model::{Cel, CoreError, Document, Frame, FrameTag, PixelBuffer, TagDirection};
use uuid::Uuid;

use crate::history::{MetaPatch, Patch};
use crate::state::{EditorState, OnionSkinSettings};
use crate::validate;

// ─── helpers ───────────────────────────────────────────────────────────────

fn snap_frames_cels(doc: &Document) -> Patch {
    Patch::meta(MetaPatch::frames_cels(
        doc.frames.clone(),
        doc.cels.clone(),
        doc.active_frame,
    ))
}

// ─── AddFrame ──────────────────────────────────────────────────────────────

/// Insert a blank frame after `after` (or append if `None`).
/// Sets `doc.active_frame` to the new frame's index.
pub fn apply_add_frame(
    doc: &mut Document,
    after: Option<usize>,
) -> Result<(Patch, Patch, u64), CoreError> {
    if let Some(idx) = after {
        validate_frame_exists(idx, doc)?;
    }
    let inv = snap_frames_cels(doc);

    let insert_pos = match after {
        Some(idx) => idx + 1,
        None => doc.frames.len(),
    };
    let new_frame = Frame {
        id: Uuid::new_v4(),
        index: insert_pos,
        duration_ms: 100,
    };
    doc.frames.insert(insert_pos, new_frame);
    normalize_frame_indices(doc);
    doc.active_frame = insert_pos;

    let dir = snap_frames_cels(doc);
    Ok((inv, dir, 1))
}

fn normalize_frame_indices(doc: &mut Document) {
    for (i, f) in doc.frames.iter_mut().enumerate() {
        f.index = i;
    }
    if doc.active_frame >= doc.frames.len() && !doc.frames.is_empty() {
        doc.active_frame = doc.frames.len() - 1;
    }
}

// ─── DeleteFrame ───────────────────────────────────────────────────────────

/// Delete a frame and all its cels.  Last frame cannot be deleted.
pub fn apply_delete_frame(
    doc: &mut Document,
    index: usize,
) -> Result<(Patch, Patch, u64), CoreError> {
    if doc.frames.len() == 1 {
        return Err(CoreError::InvalidParams(
            "cannot delete the only frame".into(),
        ));
    }
    validate_frame_exists(index, doc)?;

    let inv = snap_frames_cels(doc);

    let frame_id = doc.frames[index].id;
    doc.frames.remove(index);
    doc.cels.retain(|c| c.frame_id != frame_id);
    normalize_frame_indices(doc);
    if doc.active_frame >= doc.frames.len() {
        doc.active_frame = doc.frames.len().saturating_sub(1);
    }

    let dir = snap_frames_cels(doc);
    Ok((inv, dir, 1))
}

// ─── DuplicateFrame ────────────────────────────────────────────────────────

/// Deep-copy a frame (all its cels) and insert it immediately after the source.
pub fn apply_duplicate_frame(
    doc: &mut Document,
    index: usize,
) -> Result<(Patch, Patch, u64), CoreError> {
    validate_frame_exists(index, doc)?;
    let inv = snap_frames_cels(doc);

    let src_frame_id = doc.frames[index].id;
    let insert_pos = index + 1;

    let new_frame = Frame {
        id: Uuid::new_v4(),
        index: insert_pos,
        duration_ms: doc.frames[index].duration_ms,
    };
    doc.frames.insert(insert_pos, new_frame);
    normalize_frame_indices(doc);

    let new_frame_id = doc.frames[insert_pos].id;

    // Deep-copy all cels from the source frame.
    let src_cels: Vec<Cel> = doc
        .cels
        .iter()
        .filter(|c| c.frame_id == src_frame_id)
        .cloned()
        .collect();

    for src_cel in src_cels {
        doc.cels.push(Cel {
            id: Uuid::new_v4(),
            frame_id: new_frame_id,
            layer_id: src_cel.layer_id,
            linked_cel_id: None,
            buffer: src_cel.buffer.clone(),
        });
    }

    doc.active_frame = insert_pos;
    let dir = snap_frames_cels(doc);
    Ok((inv, dir, 1))
}

// ─── ReorderFrame ──────────────────────────────────────────────────────────

/// Move frame at `index` to `to_index` in the timeline.
pub fn apply_reorder_frame(
    doc: &mut Document,
    index: usize,
    to_index: usize,
) -> Result<(Patch, Patch, u64), CoreError> {
    validate_frame_exists(index, doc)?;
    let n = doc.frames.len();
    let target = to_index.min(n - 1);

    let inv = Patch::meta(MetaPatch::frames(doc.frames.clone(), doc.active_frame));

    let moved = doc.frames.remove(index);
    doc.frames.insert(target, moved);
    normalize_frame_indices(doc);

    let dir = Patch::meta(MetaPatch::frames(doc.frames.clone(), doc.active_frame));
    Ok((inv, dir, 1))
}

// ─── SetActiveFrame ────────────────────────────────────────────────────────

pub fn apply_set_active_frame(
    doc: &mut Document,
    index: usize,
) -> Result<(Patch, Patch, u64), CoreError> {
    validate_frame_exists(index, doc)?;
    let old = doc.active_frame;
    doc.active_frame = index;
    let inv = Patch::meta(MetaPatch::active_frame(old));
    let dir = Patch::meta(MetaPatch::active_frame(index));
    Ok((inv, dir, 1))
}

// ─── SetFrameDuration ──────────────────────────────────────────────────────

pub fn apply_set_frame_duration(
    doc: &mut Document,
    index: usize,
    duration_ms: u32,
) -> Result<(Patch, Patch, u64), CoreError> {
    validate_frame_exists(index, doc)?;
    let inv = Patch::meta(MetaPatch::frames(doc.frames.clone(), doc.active_frame));
    doc.frames[index].duration_ms = duration_ms;
    let dir = Patch::meta(MetaPatch::frames(doc.frames.clone(), doc.active_frame));
    Ok((inv, dir, 1))
}

// ─── SetOnionSkin ──────────────────────────────────────────────────────────

pub fn apply_set_onion_skin(
    editor: &mut EditorState,
    enabled: bool,
    prev_frames: u32,
    next_frames: u32,
) -> (Patch, Patch, u64) {
    let old = editor.onion_skin.clone();
    let new_settings = OnionSkinSettings {
        enabled,
        prev_frames,
        next_frames,
    };
    editor.onion_skin = new_settings.clone();
    let inv = Patch::meta(MetaPatch::onion_skin(old));
    let dir = Patch::meta(MetaPatch::onion_skin(new_settings));
    (inv, dir, 1)
}

// ─── AddFrameTag ───────────────────────────────────────────────────────────

/// Create a frame tag spanning `[from_frame, to_frame]`.
///
/// Returns `affected = 1` representing the single `FrameTag` structural
/// element created.  This is not a pixel count.
pub fn apply_add_frame_tag(
    doc: &mut Document,
    name: String,
    from_frame: usize,
    to_frame: usize,
    direction: TagDirection,
) -> Result<(Patch, Patch, u64), CoreError> {
    validate_frame_exists(from_frame, doc)?;
    validate_frame_exists(to_frame, doc)?;
    if from_frame > to_frame {
        return Err(CoreError::InvalidParams(format!(
            "from_frame {from_frame} > to_frame {to_frame}"
        )));
    }

    let inv = Patch::meta(MetaPatch::tags(doc.tags.clone()));
    doc.tags.push(FrameTag {
        id: Uuid::new_v4(),
        name,
        from_frame,
        to_frame,
        direction,
    });
    let dir = Patch::meta(MetaPatch::tags(doc.tags.clone()));
    Ok((inv, dir, 1))
}

// ─── LinkCel ───────────────────────────────────────────────────────────────

/// Link `(frame, layer)` to the cel on `(linked_frame, layer)`.
///
/// After this, any write to the `(frame, layer)` cel via `get_cel_buffer_linked`
/// is redirected to the `(linked_frame, layer)` cel's buffer.
///
/// The linked cel's own buffer is cleared (it is now just a reference).
///
/// Returns `affected = 1` representing the single cel link established.
/// This is not a pixel count.
pub fn apply_link_cel(
    doc: &mut Document,
    frame: usize,
    layer: usize,
    linked_frame: usize,
) -> Result<(Patch, Patch, u64), CoreError> {
    validate_frame_exists(frame, doc)?;
    validate::validate_layer_exists(layer, doc)?;
    validate_frame_exists(linked_frame, doc)?;

    if frame == linked_frame {
        return Err(CoreError::InvalidParams(
            "a cel cannot link to itself".into(),
        ));
    }

    let inv = Patch::meta(MetaPatch::cels(doc.cels.clone()));

    let (width, height) = (doc.width, doc.height);

    let frame_id = doc.frames[frame].id;
    let link_frame_id = doc.frames[linked_frame].id;
    let layer_id = doc.layers[layer].id;

    // Ensure the source cel (the one being linked to) exists, capturing its id
    // either from the existing cel or the one we create. Single scan, no panic.
    let source_cel_id = match doc
        .cels
        .iter()
        .find(|c| c.frame_id == link_frame_id && c.layer_id == layer_id)
    {
        Some(c) => c.id,
        None => {
            let id = Uuid::new_v4();
            doc.cels.push(Cel {
                id,
                frame_id: link_frame_id,
                layer_id,
                linked_cel_id: None,
                buffer: PixelBuffer::new(width, height),
            });
            id
        }
    };

    // Get or create the cel that will become the link.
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

    let linking_cel = doc
        .cels
        .iter_mut()
        .find(|c| c.frame_id == frame_id && c.layer_id == layer_id)
        .expect("just created");

    linking_cel.linked_cel_id = Some(source_cel_id);
    // Clear the linking cel's own buffer (reads will follow the link).
    linking_cel.buffer = PixelBuffer::new(width, height);

    let dir = Patch::meta(MetaPatch::cels(doc.cels.clone()));
    Ok((inv, dir, 1))
}

// ─── Validation helper ─────────────────────────────────────────────────────

pub fn validate_frame_exists(index: usize, doc: &Document) -> Result<(), CoreError> {
    if index >= doc.frames.len() {
        Err(CoreError::NotFound(format!("frame {index}")))
    } else {
        Ok(())
    }
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::apply_history_patch;
    use crate::state::EditorState;
    use drawkov_model::{
        BlendMode, Cel, ColorMode, Frame, Layer, Palette, PixelBuffer, TagDirection,
    };
    use uuid::Uuid;

    fn make_doc_2f_2l() -> Document {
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
        let f1 = Frame {
            id: Uuid::new_v4(),
            index: 1,
            duration_ms: 200,
        };
        let c00 = Cel {
            id: Uuid::new_v4(),
            frame_id: f0.id,
            layer_id: l0.id,
            linked_cel_id: None,
            buffer: PixelBuffer::new(8, 8),
        };
        let c01 = Cel {
            id: Uuid::new_v4(),
            frame_id: f0.id,
            layer_id: l1.id,
            linked_cel_id: None,
            buffer: PixelBuffer::new(8, 8),
        };
        let c10 = Cel {
            id: Uuid::new_v4(),
            frame_id: f1.id,
            layer_id: l0.id,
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
            frames: vec![f0, f1],
            tags: vec![],
            cels: vec![c00, c01, c10],
            palette: Palette {
                id: Uuid::new_v4(),
                name: "p".into(),
                indexed: false,
                colors: vec![],
            },
        }
    }

    // TC-ANIM-01: AddFrame appends.
    #[test]
    fn add_frame_appends() {
        let mut doc = make_doc_2f_2l();
        apply_add_frame(&mut doc, None).unwrap();
        assert_eq!(doc.frames.len(), 3);
        assert_eq!(doc.active_frame, 2);
        assert_eq!(doc.frames[2].index, 2);
    }

    // TC-ANIM-02: AddFrame after inserts at correct position.
    #[test]
    fn add_frame_after() {
        let mut doc = make_doc_2f_2l();
        apply_add_frame(&mut doc, Some(0)).unwrap();
        assert_eq!(doc.frames.len(), 3);
        assert_eq!(doc.active_frame, 1);
    }

    // TC-ANIM-03: DeleteFrame removes and cels.
    #[test]
    fn delete_frame_removes_cels() {
        let mut doc = make_doc_2f_2l();
        let cels_before = doc.cels.len();
        apply_delete_frame(&mut doc, 0).unwrap();
        assert_eq!(doc.frames.len(), 1);
        assert!(doc.cels.len() < cels_before);
    }

    // TC-ANIM-04: DeleteFrame on last frame rejected.
    #[test]
    fn delete_last_frame_rejected() {
        let mut doc = make_doc_2f_2l();
        apply_delete_frame(&mut doc, 0).unwrap();
        assert!(matches!(
            apply_delete_frame(&mut doc, 0),
            Err(CoreError::InvalidParams(_))
        ));
    }

    // TC-ANIM-05: DuplicateFrame deep-copies cels.
    #[test]
    fn duplicate_frame_deep_copy() {
        let mut doc = make_doc_2f_2l();
        // Write a pixel to frame 0, layer 0.
        doc.cels[0].buffer.set(1, 1, [255, 0, 0, 255]);
        apply_duplicate_frame(&mut doc, 0).unwrap();
        assert_eq!(doc.frames.len(), 3);
        // New frame (at index 1) should have the pixel.
        let new_frame_id = doc.frames[1].id;
        let l0_id = doc.layers[0].id;
        let dup_cel = doc
            .cels
            .iter()
            .find(|c| c.frame_id == new_frame_id && c.layer_id == l0_id)
            .unwrap();
        assert_eq!(dup_cel.buffer.get(1, 1), Some([255, 0, 0, 255]));
        // Modifying the dup should not affect the original.
        doc.cels
            .iter_mut()
            .find(|c| c.frame_id == new_frame_id && c.layer_id == l0_id)
            .unwrap()
            .buffer
            .set(1, 1, [0, 0, 255, 255]);
        assert_eq!(doc.cels[0].buffer.get(1, 1), Some([255, 0, 0, 255]));
    }

    // TC-ANIM-06: SetActiveFrame.
    #[test]
    fn set_active_frame() {
        let mut doc = make_doc_2f_2l();
        apply_set_active_frame(&mut doc, 1).unwrap();
        assert_eq!(doc.active_frame, 1);
    }

    // TC-ANIM-07: SetFrameDuration.
    #[test]
    fn set_frame_duration() {
        let mut doc = make_doc_2f_2l();
        apply_set_frame_duration(&mut doc, 1, 500).unwrap();
        assert_eq!(doc.frames[1].duration_ms, 500);
    }

    // TC-ANIM-08: SetOnionSkin stores settings.
    #[test]
    fn set_onion_skin() {
        let mut editor = EditorState::default();
        let (inv, _, _) = apply_set_onion_skin(&mut editor, true, 2, 3);
        assert!(editor.onion_skin.enabled);
        assert_eq!(editor.onion_skin.prev_frames, 2);
        // Undo restores.
        let mut doc = make_doc_2f_2l();
        apply_history_patch(&mut doc, &mut editor, &inv).unwrap();
        assert!(!editor.onion_skin.enabled);
    }

    // TC-ANIM-09: AddFrameTag stores tag.
    #[test]
    fn add_frame_tag() {
        let mut doc = make_doc_2f_2l();
        let (_, _, n) =
            apply_add_frame_tag(&mut doc, "run".into(), 0, 1, TagDirection::Forward).unwrap();
        assert_eq!(doc.tags.len(), 1);
        assert_eq!(doc.tags[0].name, "run");
        assert_eq!(doc.tags[0].from_frame, 0);
        assert_eq!(doc.tags[0].to_frame, 1);
        assert_eq!(n, 1, "add_frame_tag affected count must be 1");
    }

    // TC-ANIM-10: AddFrameTag from > to rejected.
    #[test]
    fn add_frame_tag_invalid_range() {
        let mut doc = make_doc_2f_2l();
        assert!(matches!(
            apply_add_frame_tag(&mut doc, "bad".into(), 1, 0, TagDirection::Forward),
            Err(CoreError::InvalidParams(_))
        ));
    }

    // TC-ANIM-LINK: LinkCel links and propagates.
    #[test]
    fn link_cel_propagates_via_linked_read() {
        let mut doc = make_doc_2f_2l();
        // Write a pixel to frame 0, layer 0.
        doc.cels[0].buffer.set(2, 2, [255, 0, 0, 255]);

        // Link frame 1, layer 0 → frame 0, layer 0.
        let (_, _, n) = apply_link_cel(&mut doc, 1, 0, 0).unwrap();

        // The cel at (frame=1, layer=0) should now have linked_cel_id set.
        let f1_id = doc.frames[1].id;
        let l0_id = doc.layers[0].id;
        let linked_cel = doc
            .cels
            .iter()
            .find(|c| c.frame_id == f1_id && c.layer_id == l0_id)
            .unwrap();
        assert!(linked_cel.linked_cel_id.is_some(), "link is set");
        assert_eq!(n, 1, "apply_link_cel affected count must be 1");

        // Reading via linked path: frame1/layer0's linked buffer shows frame0's pixel.
        use crate::ops::pixels::read_pixel_at_linked;
        let val = read_pixel_at_linked(&doc, 0, 1, 2, 2);
        assert_eq!(val, [255, 0, 0, 255], "linked read sees source pixel");
    }

    // TC-ANIM-11: ReorderFrame moves frame.
    #[test]
    fn reorder_frame() {
        let mut doc = make_doc_2f_2l();
        let name_f1_dur = doc.frames[1].duration_ms;
        apply_reorder_frame(&mut doc, 1, 0).unwrap();
        assert_eq!(doc.frames[0].duration_ms, name_f1_dur);
    }

    // TC-ANIM-12: All ops produce one invertible entry.
    #[test]
    fn anim_ops_invertible() {
        let mut doc = make_doc_2f_2l();
        let mut editor = EditorState::default();

        // AddFrame invertible.
        let (inv, dir, _) = apply_add_frame(&mut doc, None).unwrap();
        assert_eq!(doc.frames.len(), 3);
        apply_history_patch(&mut doc, &mut editor, &inv).unwrap();
        assert_eq!(doc.frames.len(), 2);
        apply_history_patch(&mut doc, &mut editor, &dir).unwrap();
        assert_eq!(doc.frames.len(), 3);
    }

    // TC-ANIM-13: apply_add_frame returns affected == 1.
    #[test]
    fn add_frame_affected_count() {
        let mut doc = make_doc_2f_2l();
        let (_, _, n) = apply_add_frame(&mut doc, None).unwrap();
        assert_eq!(n, 1, "apply_add_frame affected count must be 1");
    }

    // TC-ANIM-14: apply_set_frame_duration returns affected == 1.
    #[test]
    fn set_frame_duration_affected_count() {
        let mut doc = make_doc_2f_2l();
        let (_, _, n) = apply_set_frame_duration(&mut doc, 0, 300).unwrap();
        assert_eq!(n, 1, "apply_set_frame_duration affected count must be 1");
    }

    // TC-ANIM-15: apply_set_onion_skin returns affected == 1.
    #[test]
    fn set_onion_skin_affected_count() {
        let mut editor = EditorState::default();
        let (_, _, n) = apply_set_onion_skin(&mut editor, true, 1, 1);
        assert_eq!(n, 1, "apply_set_onion_skin affected count must be 1");
    }
}
