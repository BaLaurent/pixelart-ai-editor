//! Invertible-patch history engine: undo, redo, per-actor undo, and panic rollback.
//!
//! ## Data model
//!
//! Every mutating command produces a `HistoryEntry` containing two `Patch`es:
//! - `patch_inverse` — the exact state *before* the command (apply to undo).
//! - `patch_direct`  — the exact state *after*  the command (apply to redo).
//!
//! `Patch` is one of:
//! - `Patch::Pixel(PixelPatch)` — pixel-level changes (draw, erase, shapes, fill, …).
//! - `Patch::Meta(MetaPatch)`   — structural changes (layers, frames, palette, selection, …).
//! - `Patch::Compound(PixelPatch, MetaPatch)` — both together (e.g. MoveSelection).
//!
//! ## Conflict model for non-top actor undo
//!
//! For pure pixel entries: coordinate-based conflict detection.
//! For meta/compound entries: treated as conflicting with any other actor's later entry
//! (conservative; avoids partially-reverted structural changes).

use std::collections::{HashSet, VecDeque};

use chrono::{DateTime, Utc};
use drawkov_model::{
    Actor, Cel, CoreError, Frame, FrameTag, Layer, Palette, PixelBuffer, Revision,
};
use uuid::Uuid;

use crate::state::{ClipboardBuffer, EditorState, OnionSkinSettings, SelectionRegion};

// ─── PixelPatch ────────────────────────────────────────────────────────────

/// One side of an invertible pixel patch.
///
/// All touched coordinates share a single `(layer_idx, frame_idx)`.
/// `pixels` = `(x, y, rgba)` pairs; `[0,0,0,0]` means "erase/transparent".
#[derive(Debug, Clone)]
pub struct PixelPatch {
    pub layer_idx: usize,
    pub frame_idx: usize,
    pub pixels: Vec<(u32, u32, [u8; 4])>,
}

impl PixelPatch {
    /// Construct an empty patch (no-op side of a command with no pixel effect).
    pub fn empty(layer_idx: usize, frame_idx: usize) -> Self {
        PixelPatch {
            layer_idx,
            frame_idx,
            pixels: Vec::new(),
        }
    }
}

// ─── DocSnap ──────────────────────────────────────────────────────────────

/// Partial document snapshot: only `Some` fields are restored when applied.
#[derive(Debug, Clone, Default)]
pub struct DocSnap {
    pub layers: Option<Vec<Layer>>,
    pub frames: Option<Vec<Frame>>,
    pub tags: Option<Vec<FrameTag>>,
    pub cels: Option<Vec<Cel>>,
    pub palette: Option<Palette>,
    /// `Some(idx)` → restore `doc.active_layer = idx`.
    pub active_layer: Option<usize>,
    /// `Some(idx)` → restore `doc.active_frame = idx`.
    pub active_frame: Option<usize>,
}

// ─── EditorSnap ───────────────────────────────────────────────────────────

/// Partial editor-state snapshot.
///
/// The outer `Option` means "this field is part of this patch".
/// The inner value is the actual content to restore.
#[derive(Debug, Clone, Default)]
pub struct EditorSnap {
    /// `Some(Some(r))` → selection becomes `r`; `Some(None)` → cleared.
    pub selection: Option<Option<SelectionRegion>>,
    /// `Some(Some(c))` → clipboard becomes `c`; `Some(None)` → cleared.
    pub clipboard: Option<Option<ClipboardBuffer>>,
    /// `Some(s)` → onion skin becomes `s`.
    pub onion_skin: Option<OnionSkinSettings>,
}

// ─── MetaPatch ────────────────────────────────────────────────────────────

/// A structural/metadata patch (possibly combined with a pixel change).
#[derive(Debug, Clone, Default)]
pub struct MetaPatch {
    pub doc: DocSnap,
    pub editor: EditorSnap,
}

impl MetaPatch {
    pub fn layers(v: Vec<Layer>, active_layer: usize) -> Self {
        MetaPatch {
            doc: DocSnap {
                layers: Some(v),
                active_layer: Some(active_layer),
                ..Default::default()
            },
            ..Default::default()
        }
    }
    pub fn layers_cels(v: Vec<Layer>, cels: Vec<Cel>, active_layer: usize) -> Self {
        MetaPatch {
            doc: DocSnap {
                layers: Some(v),
                cels: Some(cels),
                active_layer: Some(active_layer),
                ..Default::default()
            },
            ..Default::default()
        }
    }
    pub fn frames_cels(frames: Vec<Frame>, cels: Vec<Cel>, active_frame: usize) -> Self {
        MetaPatch {
            doc: DocSnap {
                frames: Some(frames),
                cels: Some(cels),
                active_frame: Some(active_frame),
                ..Default::default()
            },
            ..Default::default()
        }
    }
    pub fn frames(frames: Vec<Frame>, active_frame: usize) -> Self {
        MetaPatch {
            doc: DocSnap {
                frames: Some(frames),
                active_frame: Some(active_frame),
                ..Default::default()
            },
            ..Default::default()
        }
    }
    pub fn tags(tags: Vec<FrameTag>) -> Self {
        MetaPatch {
            doc: DocSnap {
                tags: Some(tags),
                ..Default::default()
            },
            ..Default::default()
        }
    }
    pub fn cels(cels: Vec<Cel>) -> Self {
        MetaPatch {
            doc: DocSnap {
                cels: Some(cels),
                ..Default::default()
            },
            ..Default::default()
        }
    }
    pub fn palette(p: Palette) -> Self {
        MetaPatch {
            doc: DocSnap {
                palette: Some(p),
                ..Default::default()
            },
            ..Default::default()
        }
    }
    pub fn active_layer(idx: usize) -> Self {
        MetaPatch {
            doc: DocSnap {
                active_layer: Some(idx),
                ..Default::default()
            },
            ..Default::default()
        }
    }
    pub fn active_frame(idx: usize) -> Self {
        MetaPatch {
            doc: DocSnap {
                active_frame: Some(idx),
                ..Default::default()
            },
            ..Default::default()
        }
    }
    pub fn selection(s: Option<SelectionRegion>) -> Self {
        MetaPatch {
            editor: EditorSnap {
                selection: Some(s),
                ..Default::default()
            },
            ..Default::default()
        }
    }
    pub fn clipboard(c: Option<ClipboardBuffer>) -> Self {
        MetaPatch {
            editor: EditorSnap {
                clipboard: Some(c),
                ..Default::default()
            },
            ..Default::default()
        }
    }
    pub fn onion_skin(s: OnionSkinSettings) -> Self {
        MetaPatch {
            editor: EditorSnap {
                onion_skin: Some(s),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

// ─── Patch ────────────────────────────────────────────────────────────────

/// One side of an invertible history entry.
#[derive(Debug, Clone)]
pub enum Patch {
    /// Pure pixel change (draw, erase, shapes, fill, …).
    Pixel(PixelPatch),
    /// Structural/metadata change (layers, frames, palette, selection, …).
    Meta(Box<MetaPatch>),
    /// Both a pixel change and a structural change applied atomically.
    /// Meta is applied first, then pixels. Used by `MoveSelection`.
    Compound(Box<PixelPatch>, Box<MetaPatch>),
}

impl Patch {
    pub fn meta(mp: MetaPatch) -> Self {
        Patch::Meta(Box::new(mp))
    }
    pub fn compound(pp: PixelPatch, mp: MetaPatch) -> Self {
        Patch::Compound(Box::new(pp), Box::new(mp))
    }
}

// ─── History entry ─────────────────────────────────────────────────────────

/// One entry on the undo stack.
#[derive(Debug, Clone)]
pub struct HistoryEntry {
    pub id: Uuid,
    pub actor: Actor,
    /// Apply to reverse the command (undo).
    pub patch_inverse: Patch,
    /// Apply to re-execute the command (redo).
    pub patch_direct: Patch,
    pub revision: Revision,
    /// Units affected by this command (pixels for pixel commands, structural
    /// elements for metadata commands).  Recorded at commit; replayed verbatim
    /// on undo/redo so the reported count stays consistent across do/undo/redo.
    pub affected: u64,
    pub ts: DateTime<Utc>,
}

// ─── Rollback mode ─────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RollbackMode {
    /// Skip entries that conflict with another actor's later changes.
    Safe,
    /// Undo all entries regardless of conflicts.
    Aggressive,
}

// ─── History stack ─────────────────────────────────────────────────────────

pub struct HistoryStack {
    entries: VecDeque<HistoryEntry>,
    redo_stack: Vec<HistoryEntry>,
    max_entries: usize,
}

impl HistoryStack {
    pub fn new(max_entries: usize) -> Self {
        HistoryStack {
            entries: VecDeque::new(),
            redo_stack: Vec::new(),
            max_entries: max_entries.max(1),
        }
    }

    /// Push a new entry; clear the redo stack; trim oldest if over capacity.
    pub fn push(&mut self, entry: HistoryEntry) {
        self.redo_stack.clear();
        self.entries.push_back(entry);
        while self.entries.len() > self.max_entries {
            self.entries.pop_front();
        }
    }

    /// Read-only access to the most recently pushed entry (the top of the undo
    /// stack). Used by the applier to derive the post-commit dirty hint.
    pub fn last_entry(&self) -> Option<&HistoryEntry> {
        self.entries.back()
    }

    /// Undo the top (most recent) entry regardless of actor.
    pub fn undo_global(
        &mut self,
        doc: &mut drawkov_model::Document,
        editor: &mut EditorState,
    ) -> Result<HistoryEntry, CoreError> {
        let entry = self
            .entries
            .pop_back()
            .ok_or_else(|| CoreError::NotFound("no history to undo".to_string()))?;
        apply_history_patch(doc, editor, &entry.patch_inverse)?;
        self.redo_stack.push(entry.clone());
        Ok(entry)
    }

    /// Undo the most recent entry for `actor`.
    ///
    /// - If top entry: simple undo.
    /// - If non-top: check conflicts; on conflict return `Err`; else apply inverse
    ///   and replay all later `patch_direct`s in order.
    /// - Meta/Compound entries can only be undone if they are the top entry.
    pub fn undo_for_actor(
        &mut self,
        actor: &Actor,
        doc: &mut drawkov_model::Document,
        editor: &mut EditorState,
    ) -> Result<HistoryEntry, CoreError> {
        let pos = self
            .entries
            .iter()
            .rposition(|e| &e.actor == actor)
            .ok_or_else(|| CoreError::NotFound(format!("no history for actor {actor:?}")))?;

        let last = self.entries.len() - 1;
        if pos == last {
            return self.undo_global(doc, editor);
        }

        // Non-top entry: meta/compound ops cannot be undone here (conservative).
        if patch_has_meta(&self.entries[pos].patch_inverse) {
            return Err(CoreError::InvalidParams(
                "cannot non-top undo a structural operation; use global undo".into(),
            ));
        }

        // Build conflict data before consuming entries.
        let target_coords = pixel_coord_set(&self.entries[pos].patch_inverse);
        let target_lf = pixel_layer_frame(&self.entries[pos].patch_inverse);

        for later in self.entries.range(pos + 1..) {
            if later.actor == *actor {
                continue;
            }
            // A later meta change from a different actor always conflicts.
            if patch_has_meta(&later.patch_inverse) {
                return Err(CoreError::InvalidParams(
                    "later structural change from different actor conflicts".into(),
                ));
            }
            // Pixel conflict check.
            if let (Some((tl, tf)), Some((ll, lf))) =
                (target_lf, pixel_layer_frame(&later.patch_inverse))
            {
                if tl == ll && tf == lf {
                    let later_coords = pixel_coord_set(&later.patch_inverse);
                    if target_coords.iter().any(|c| later_coords.contains(c)) {
                        return Err(CoreError::InvalidParams(format!(
                            "undo conflict: later change by {:?} touches the same pixels",
                            later.actor
                        )));
                    }
                }
            }
        }

        // Apply inverse then re-apply all later directs.
        let target = self.entries.remove(pos).expect("pos was valid");
        apply_history_patch(doc, editor, &target.patch_inverse)?;
        let later_directs: Vec<Patch> = self
            .entries
            .range(pos..)
            .map(|e| e.patch_direct.clone())
            .collect();
        for patch in &later_directs {
            apply_history_patch(doc, editor, patch)?;
        }
        self.redo_stack.clear();
        Ok(target)
    }

    /// Redo the most recently undone entry.
    pub fn redo(
        &mut self,
        doc: &mut drawkov_model::Document,
        editor: &mut EditorState,
    ) -> Result<HistoryEntry, CoreError> {
        let entry = self
            .redo_stack
            .pop()
            .ok_or_else(|| CoreError::NotFound("no redo history".to_string()))?;
        apply_history_patch(doc, editor, &entry.patch_direct)?;
        self.entries.push_back(entry.clone());
        Ok(entry)
    }

    /// Roll back all entries from `actor` according to `mode`.
    ///
    /// Non-undoable (does not push to redo stack).
    /// Returns the number of entries rolled back.
    pub fn rollback_actor(
        &mut self,
        actor: &Actor,
        doc: &mut drawkov_model::Document,
        editor: &mut EditorState,
        mode: RollbackMode,
    ) -> usize {
        let mut rolled_back = 0usize;
        let mut i = self.entries.len();

        while i > 0 {
            i -= 1;
            if &self.entries[i].actor != actor {
                continue;
            }

            let should_undo = match mode {
                RollbackMode::Aggressive => true,
                RollbackMode::Safe => {
                    // Meta entries: conflict if ANY later entry from a different actor exists.
                    if patch_has_meta(&self.entries[i].patch_inverse) {
                        !self.entries.range(i + 1..).any(|e| &e.actor != actor)
                    } else {
                        // Pixel conflict check.
                        let target_lf = pixel_layer_frame(&self.entries[i].patch_inverse);
                        let target_coords = pixel_coord_set(&self.entries[i].patch_inverse);
                        !self.entries.range(i + 1..).any(|e| {
                            if &e.actor == actor {
                                return false;
                            }
                            if patch_has_meta(&e.patch_inverse) {
                                return true;
                            }
                            if let (Some((tl, tf)), Some((ll, lf))) =
                                (target_lf, pixel_layer_frame(&e.patch_inverse))
                            {
                                if tl == ll && tf == lf {
                                    let ec = pixel_coord_set(&e.patch_inverse);
                                    return target_coords.iter().any(|c| ec.contains(c));
                                }
                            }
                            false
                        })
                    }
                }
            };

            if should_undo {
                let entry = self.entries.remove(i).expect("i was valid");
                let _ = apply_history_patch(doc, editor, &entry.patch_inverse);
                // Re-apply directs of entries now at positions i..len.
                let later: Vec<Patch> = self
                    .entries
                    .range(i..)
                    .map(|e| e.patch_direct.clone())
                    .collect();
                for patch in &later {
                    let _ = apply_history_patch(doc, editor, patch);
                }
                rolled_back += 1;
            }
        }

        self.redo_stack.clear();
        rolled_back
    }

    /// Clear all history (used after `NewDocument`).
    pub fn clear(&mut self) {
        self.entries.clear();
        self.redo_stack.clear();
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

// ─── Internal patch application ────────────────────────────────────────────

pub(crate) fn apply_history_patch(
    doc: &mut drawkov_model::Document,
    editor: &mut EditorState,
    patch: &Patch,
) -> Result<(), CoreError> {
    match patch {
        Patch::Pixel(pp) => apply_pixel_patch(doc, pp),
        Patch::Meta(mp) => apply_meta_patch(doc, editor, mp),
        Patch::Compound(pp, mp) => {
            apply_meta_patch(doc, editor, mp)?;
            apply_pixel_patch(doc, pp)
        }
    }
}

fn apply_meta_patch(
    doc: &mut drawkov_model::Document,
    editor: &mut EditorState,
    patch: &MetaPatch,
) -> Result<(), CoreError> {
    let d = &patch.doc;
    if let Some(v) = &d.layers {
        doc.layers = v.clone();
    }
    if let Some(v) = &d.frames {
        doc.frames = v.clone();
    }
    if let Some(v) = &d.tags {
        doc.tags = v.clone();
    }
    if let Some(v) = &d.cels {
        doc.cels = v.clone();
    }
    if let Some(v) = &d.palette {
        doc.palette = v.clone();
    }
    if let Some(idx) = d.active_layer {
        doc.active_layer = idx;
    }
    if let Some(idx) = d.active_frame {
        doc.active_frame = idx;
    }

    let e = &patch.editor;
    if let Some(s) = &e.selection {
        editor.selection = s.clone();
    }
    if let Some(c) = &e.clipboard {
        editor.clipboard = c.clone();
    }
    if let Some(o) = &e.onion_skin {
        editor.onion_skin = o.clone();
    }

    Ok(())
}

fn apply_pixel_patch(
    doc: &mut drawkov_model::Document,
    patch: &PixelPatch,
) -> Result<(), CoreError> {
    if patch.pixels.is_empty() {
        return Ok(());
    }
    let frame_id = doc
        .frames
        .get(patch.frame_idx)
        .ok_or_else(|| CoreError::NotFound(format!("frame {}", patch.frame_idx)))?
        .id;
    let layer_id = doc
        .layers
        .get(patch.layer_idx)
        .ok_or_else(|| CoreError::NotFound(format!("layer {}", patch.layer_idx)))?
        .id;
    let (width, height) = (doc.width, doc.height);

    // Ensure the cel exists.
    if !doc
        .cels
        .iter()
        .any(|c| c.frame_id == frame_id && c.layer_id == layer_id)
    {
        if patch.pixels.iter().any(|(_, _, rgba)| rgba != &[0u8; 4]) {
            doc.cels.push(drawkov_model::Cel {
                id: Uuid::new_v4(),
                frame_id,
                layer_id,
                linked_cel_id: None,
                buffer: PixelBuffer::new(width, height),
            });
        } else {
            return Ok(());
        }
    }

    let cel = doc
        .cels
        .iter_mut()
        .find(|c| c.frame_id == frame_id && c.layer_id == layer_id)
        .expect("cel exists");

    for (x, y, rgba) in &patch.pixels {
        cel.buffer.set(*x, *y, *rgba);
    }
    Ok(())
}

// ─── Conflict-detection helpers ─────────────────────────────────────────

fn patch_has_meta(p: &Patch) -> bool {
    matches!(p, Patch::Meta(_) | Patch::Compound(_, _))
}

fn pixel_coord_set(p: &Patch) -> HashSet<(u32, u32)> {
    match p {
        Patch::Pixel(pp) => pp.pixels.iter().map(|(x, y, _)| (*x, *y)).collect(),
        Patch::Compound(pp, _) => pp.pixels.iter().map(|(x, y, _)| (*x, *y)).collect(),
        Patch::Meta(_) => HashSet::new(),
    }
}

fn pixel_layer_frame(p: &Patch) -> Option<(usize, usize)> {
    match p {
        Patch::Pixel(pp) => Some((pp.layer_idx, pp.frame_idx)),
        Patch::Compound(pp, _) => Some((pp.layer_idx, pp.frame_idx)),
        Patch::Meta(_) => None,
    }
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use drawkov_model::{BlendMode, ColorMode, Document, Frame, Layer, Palette};
    use uuid::Uuid;

    fn make_doc() -> Document {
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
        let cel = drawkov_model::Cel {
            id: Uuid::new_v4(),
            frame_id: frame.id,
            layer_id: layer.id,
            linked_cel_id: None,
            buffer: PixelBuffer::new(8, 8),
        };
        Document {
            id: Uuid::new_v4(),
            name: "test".into(),
            width: 8,
            height: 8,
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

    fn make_pixel_entry(
        actor: Actor,
        layer_idx: usize,
        frame_idx: usize,
        x: u32,
        y: u32,
        old_rgba: [u8; 4],
        new_rgba: [u8; 4],
        revision: Revision,
    ) -> HistoryEntry {
        HistoryEntry {
            id: Uuid::new_v4(),
            actor,
            patch_inverse: Patch::Pixel(PixelPatch {
                layer_idx,
                frame_idx,
                pixels: vec![(x, y, old_rgba)],
            }),
            patch_direct: Patch::Pixel(PixelPatch {
                layer_idx,
                frame_idx,
                pixels: vec![(x, y, new_rgba)],
            }),
            revision,
            affected: 1,
            ts: Utc::now(),
        }
    }

    /// TC-HIST-01: 1 mutation = exactly 1 invertible entry.
    #[test]
    fn one_mutation_one_entry() {
        let mut doc = make_doc();
        let mut editor = EditorState::default();
        let mut stack = HistoryStack::new(200);

        let entry = make_pixel_entry(Actor::Human, 0, 0, 2, 2, [0, 0, 0, 0], [255, 0, 0, 255], 1);
        apply_history_patch(&mut doc, &mut editor, &entry.patch_direct).unwrap();
        stack.push(entry);

        assert_eq!(stack.len(), 1);

        let undone = stack.undo_global(&mut doc, &mut editor).unwrap();
        assert_eq!(stack.len(), 0);
        assert_eq!(stack.redo_stack.len(), 1);
        assert!(matches!(undone.patch_inverse, Patch::Pixel(_)));

        stack.redo(&mut doc, &mut editor).unwrap();
        assert_eq!(doc.cels[0].buffer.get(2, 2), Some([255, 0, 0, 255]));
        assert_eq!(stack.len(), 1);
    }

    /// TC-HIST-02: Interleaved human/AI undo.
    #[test]
    fn interleaved_human_ai_undo() {
        let mut doc = make_doc();
        let mut editor = EditorState::default();
        let mut stack = HistoryStack::new(200);

        let h = make_pixel_entry(Actor::Human, 0, 0, 1, 1, [0, 0, 0, 0], [0, 255, 0, 255], 1);
        apply_history_patch(&mut doc, &mut editor, &h.patch_direct).unwrap();
        stack.push(h);

        let ai = make_pixel_entry(
            Actor::Ai("bot".into()),
            0,
            0,
            3,
            3,
            [0, 0, 0, 0],
            [0, 0, 255, 255],
            2,
        );
        apply_history_patch(&mut doc, &mut editor, &ai.patch_direct).unwrap();
        stack.push(ai);

        stack.undo_global(&mut doc, &mut editor).unwrap();
        assert_eq!(doc.cels[0].buffer.get(3, 3), None);
        assert_eq!(doc.cels[0].buffer.get(1, 1), Some([0, 255, 0, 255]));

        stack.undo_global(&mut doc, &mut editor).unwrap();
        assert_eq!(doc.cels[0].buffer.get(1, 1), None);
    }

    /// TC-HIST-03: Non-top actor undo replay correctness.
    #[test]
    fn non_top_actor_undo() {
        let mut doc = make_doc();
        let mut editor = EditorState::default();
        let mut stack = HistoryStack::new(200);

        let h = make_pixel_entry(Actor::Human, 0, 0, 5, 5, [0, 0, 0, 0], [255, 0, 0, 255], 1);
        apply_history_patch(&mut doc, &mut editor, &h.patch_direct).unwrap();
        stack.push(h);

        let ai = make_pixel_entry(
            Actor::Ai("bot".into()),
            0,
            0,
            2,
            2,
            [0, 0, 0, 0],
            [0, 0, 255, 255],
            2,
        );
        apply_history_patch(&mut doc, &mut editor, &ai.patch_direct).unwrap();
        stack.push(ai);

        stack
            .undo_for_actor(&Actor::Human, &mut doc, &mut editor)
            .unwrap();
        assert_eq!(
            doc.cels[0].buffer.get(5, 5),
            None,
            "(5,5) transparent after human undo"
        );
        assert_eq!(
            doc.cels[0].buffer.get(2, 2),
            Some([0, 0, 255, 255]),
            "(2,2) still blue"
        );
        assert_eq!(stack.len(), 1);
    }

    /// TC-HIST-04: Non-top undo with pixel conflict is rejected.
    #[test]
    fn non_top_undo_conflict_rejected() {
        let mut doc = make_doc();
        let mut editor = EditorState::default();
        let mut stack = HistoryStack::new(200);

        let h = make_pixel_entry(Actor::Human, 0, 0, 4, 4, [0, 0, 0, 0], [255, 0, 0, 255], 1);
        apply_history_patch(&mut doc, &mut editor, &h.patch_direct).unwrap();
        stack.push(h);

        let ai = make_pixel_entry(
            Actor::Ai("bot".into()),
            0,
            0,
            4,
            4,
            [255, 0, 0, 255],
            [0, 0, 255, 255],
            2,
        );
        apply_history_patch(&mut doc, &mut editor, &ai.patch_direct).unwrap();
        stack.push(ai);

        let result = stack.undo_for_actor(&Actor::Human, &mut doc, &mut editor);
        assert!(matches!(result, Err(CoreError::InvalidParams(_))));
    }

    /// TC-HIST-05: Meta op non-top undo is rejected.
    #[test]
    fn meta_non_top_undo_rejected() {
        let mut doc = make_doc();
        let mut editor = EditorState::default();
        let mut stack = HistoryStack::new(200);

        // Push a meta op for Human.
        let meta_entry = HistoryEntry {
            id: Uuid::new_v4(),
            actor: Actor::Human,
            patch_inverse: Patch::meta(MetaPatch::active_layer(0)),
            patch_direct: Patch::meta(MetaPatch::active_layer(0)),
            revision: 1,
            affected: 1,
            ts: Utc::now(),
        };
        stack.push(meta_entry);

        // Push a pixel op for AI on top.
        let ai = make_pixel_entry(
            Actor::Ai("bot".into()),
            0,
            0,
            2,
            2,
            [0, 0, 0, 0],
            [255, 0, 0, 255],
            2,
        );
        stack.push(ai);

        // Human's meta op is non-top → rejected.
        let result = stack.undo_for_actor(&Actor::Human, &mut doc, &mut editor);
        assert!(matches!(result, Err(CoreError::InvalidParams(_))));
    }

    /// TC-HIST-06: Rollback Safe skips conflicting entries.
    #[test]
    fn rollback_safe_skips_conflicts() {
        let mut doc = make_doc();
        let mut editor = EditorState::default();
        let mut stack = HistoryStack::new(200);

        let ai1 = make_pixel_entry(
            Actor::Ai("bot".into()),
            0,
            0,
            0,
            0,
            [0, 0, 0, 0],
            [255, 0, 0, 255],
            1,
        );
        apply_history_patch(&mut doc, &mut editor, &ai1.patch_direct).unwrap();
        stack.push(ai1);

        let ai2 = make_pixel_entry(
            Actor::Ai("bot".into()),
            0,
            0,
            1,
            1,
            [0, 0, 0, 0],
            [0, 255, 0, 255],
            2,
        );
        apply_history_patch(&mut doc, &mut editor, &ai2.patch_direct).unwrap();
        stack.push(ai2);

        let h = make_pixel_entry(
            Actor::Human,
            0,
            0,
            0,
            0,
            [255, 0, 0, 255],
            [255, 128, 0, 255],
            3,
        );
        apply_history_patch(&mut doc, &mut editor, &h.patch_direct).unwrap();
        stack.push(h);

        let n = stack.rollback_actor(
            &Actor::Ai("bot".into()),
            &mut doc,
            &mut editor,
            RollbackMode::Safe,
        );
        assert_eq!(n, 1);
        assert_eq!(doc.cels[0].buffer.get(1, 1), None);
        assert_eq!(doc.cels[0].buffer.get(0, 0), Some([255, 128, 0, 255]));
    }

    /// TC-HIST-07: Rollback Aggressive overwrites conflicts.
    #[test]
    fn rollback_aggressive_overwrites() {
        let mut doc = make_doc();
        let mut editor = EditorState::default();
        let mut stack = HistoryStack::new(200);

        let ai1 = make_pixel_entry(
            Actor::Ai("bot".into()),
            0,
            0,
            0,
            0,
            [0, 0, 0, 0],
            [255, 0, 0, 255],
            1,
        );
        apply_history_patch(&mut doc, &mut editor, &ai1.patch_direct).unwrap();
        stack.push(ai1);
        let ai2 = make_pixel_entry(
            Actor::Ai("bot".into()),
            0,
            0,
            1,
            1,
            [0, 0, 0, 0],
            [0, 255, 0, 255],
            2,
        );
        apply_history_patch(&mut doc, &mut editor, &ai2.patch_direct).unwrap();
        stack.push(ai2);
        let h = make_pixel_entry(
            Actor::Human,
            0,
            0,
            0,
            0,
            [255, 0, 0, 255],
            [0, 0, 0, 255],
            3,
        );
        apply_history_patch(&mut doc, &mut editor, &h.patch_direct).unwrap();
        stack.push(h);

        let n = stack.rollback_actor(
            &Actor::Ai("bot".into()),
            &mut doc,
            &mut editor,
            RollbackMode::Aggressive,
        );
        assert_eq!(n, 2);
        assert_eq!(doc.cels[0].buffer.get(1, 1), None);
        assert_eq!(doc.cels[0].buffer.get(0, 0), Some([0, 0, 0, 255]));
    }

    /// TC-HIST-08: Stack trim.
    #[test]
    fn stack_trim() {
        let mut doc = make_doc();
        let mut editor = EditorState::default();
        let mut stack = HistoryStack::new(3);
        for i in 0u32..5 {
            let e = make_pixel_entry(
                Actor::Human,
                0,
                0,
                i,
                0,
                [0, 0, 0, 0],
                [255, 0, 0, 255],
                i as u64 + 1,
            );
            stack.push(e);
        }
        assert_eq!(stack.len(), 3);
        for _ in 0..3 {
            stack.undo_global(&mut doc, &mut editor).unwrap();
        }
        assert!(stack.undo_global(&mut doc, &mut editor).is_err());
    }

    /// TC-HIST-09: Meta undo/redo (property: one mutation = one invertible entry).
    #[test]
    fn meta_undo_redo() {
        let mut doc = make_doc();
        let mut editor = EditorState::default();
        let mut stack = HistoryStack::new(200);

        let old_layer = doc.active_layer;
        // Simulate SetActiveLayer
        let inv = Patch::meta(MetaPatch::active_layer(old_layer));
        let dir = Patch::meta(MetaPatch::active_layer(1)); // would be layer 1

        let entry = HistoryEntry {
            id: Uuid::new_v4(),
            actor: Actor::Human,
            patch_inverse: inv,
            patch_direct: dir,
            revision: 1,
            affected: 1,
            ts: Utc::now(),
        };
        stack.push(entry);
        assert_eq!(stack.len(), 1);

        // Undo restores active_layer; redo re-applies the change.
        stack.undo_global(&mut doc, &mut editor).unwrap();
        assert_eq!(doc.active_layer, old_layer);
        assert_eq!(stack.len(), 0);

        stack.redo(&mut doc, &mut editor).unwrap();
        // active_layer would be 1 if we had two layers; doc only has one,
        // so this merely stores the index. Real ops validate before applying.
        assert_eq!(doc.active_layer, 1);
    }
}
