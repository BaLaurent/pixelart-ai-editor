//! The single-writer applier thread.
//!
//! # Invariant
//!
//! **The applier thread is the SOLE WRITER of the live `Document`.**
//! All other code reads through `DocRead`/`DocSnapshot` or a parking_lot read guard.
//! The applier holds the only `write()` access path; no other code is permitted to
//! call `doc.write()` for mutations.
//!
//! # History patches
//!
//! Every mutating command produces exactly ONE `HistoryEntry` with a `Patch`
//! that is one of:
//! - `Patch::Pixel`    — pixel-level changes.
//! - `Patch::Meta`     — structural changes (layers, frames, palette, selection, …).
//! - `Patch::Compound` — both a pixel change and a metadata change atomically.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::Arc;

use chrono::Utc;
use drawkov_model::{
    Actor, BlendMode, Cel, ColorMode, Command, Coord, CoreError, Document, Frame, Layer, Palette,
    PixelBuffer, Receipt, Revision, SelectionInfo, SelectionMask,
};
use parking_lot::RwLock;
use uuid::Uuid;

use crate::history::{HistoryEntry, HistoryStack, Patch, PixelPatch};
use crate::ops::{anim, layers, palette, pixels, selection, shapes};
use crate::queue::{CelDirty, Envelope, UpdateNotification};
use crate::state::{EditorState, SelectionRegion};

// ─── Public entry point ───────────────────────────────────────────────────

pub fn spawn_applier(
    doc: Arc<RwLock<Document>>,
    revision: Arc<AtomicU64>,
    rx: mpsc::Receiver<Envelope>,
    update_tx: mpsc::Sender<UpdateNotification>,
    history_limit: usize,
) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("drawkov-applier".into())
        .spawn(move || run_applier(doc, revision, rx, update_tx, history_limit))
        .expect("failed to spawn applier thread")
}

// ─── Main applier loop ────────────────────────────────────────────────────

fn run_applier(
    doc: Arc<RwLock<Document>>,
    revision: Arc<AtomicU64>,
    rx: mpsc::Receiver<Envelope>,
    update_tx: mpsc::Sender<UpdateNotification>,
    history_limit: usize,
) {
    let mut history = HistoryStack::new(history_limit);
    let mut editor = EditorState::default();
    // Monotonic; bumped whenever a command changed the active selection so the UI
    // can detect a stale mirror and pull the full mask only when it actually moved.
    let mut selection_epoch: u64 = 0;

    for envelope in rx {
        match envelope {
            Envelope::Command(env) => {
                // Classify the command before `env.cmd` is moved into the applier.
                let undo_redo = matches!(
                    env.cmd,
                    Command::Undo | Command::Redo | Command::UndoEntry { .. }
                );
                let cel_neutral = is_cel_neutral(&env.cmd);
                let affects_sel = affects_selection(&env.cmd);
                let result = {
                    let mut guard = doc.write();
                    apply_command_inner(
                        &mut guard,
                        &mut editor,
                        &revision,
                        &mut history,
                        env.actor,
                        env.cmd,
                        env.expected_revision,
                    )
                };
                if let Ok(receipt) = &result {
                    let dirty = if undo_redo {
                        // Undo/Redo: inverse-patch bbox not derived here — full reload.
                        None
                    } else if cel_neutral {
                        // Selection/clipboard only — no pixel data changed.
                        Some(CelDirty {
                            layer: 0,
                            frame: 0,
                            rect: (0, 0, 0, 0),
                        })
                    } else {
                        history.last_entry().and_then(patch_dirty)
                    };
                    if affects_sel {
                        selection_epoch += 1;
                    }
                    let _ = update_tx.send(UpdateNotification {
                        revision: receipt.revision,
                        dirty,
                        selection_epoch,
                    });
                }
                let _ = env.reply.send(result);
            }

            Envelope::Rollback { actor, mode, reply } => {
                let mut guard = doc.write();
                history.rollback_actor(&actor, &mut guard, &mut editor, mode);
                drop(guard);
                let _ = reply.send(());
            }

            Envelope::QueryHistory {
                actor,
                offset,
                limit,
                reply,
            } => {
                // History is owned by this loop — no document lock needed.
                let summaries = history.summaries(actor.as_ref(), offset, limit);
                let _ = reply.send(summaries);
            }

            Envelope::QuerySelection { reply } => {
                // Selection lives in this loop's editor state — no document lock.
                let info = editor.selection.as_ref().and_then(selection_info);
                let _ = reply.send(info);
            }

            Envelope::QuerySelectionMask { reply } => {
                let mask = editor.selection.as_ref().and_then(selection_mask);
                let _ = reply.send(mask);
            }
        }
    }
}

/// Returns `true` for commands that change selection/clipboard state but never
/// touch cel pixel data — the UI can skip all cel fetch/upload work for these.
fn is_cel_neutral(cmd: &Command) -> bool {
    matches!(
        cmd,
        Command::SelectRegion { .. }
            | Command::SelectMask { .. }
            | Command::ClearSelection
            | Command::Copy
    )
}

/// Returns `true` for commands that may change the active selection, so the UI
/// should reconcile its selection mirror. Excludes `Copy` (reads the selection
/// but never mutates it). `NewDocument` clears it; undo/redo can restore it.
fn affects_selection(cmd: &Command) -> bool {
    matches!(
        cmd,
        Command::SelectRegion { .. }
            | Command::SelectMask { .. }
            | Command::ClearSelection
            | Command::MoveSelection { .. }
            | Command::TransformSelection { .. }
            | Command::ScaleSelection { .. }
            | Command::Paste { .. }
            | Command::DeleteSelection
            | Command::NewDocument { .. }
            | Command::Undo
            | Command::Redo
            | Command::UndoEntry { .. }
    )
}

/// Build a [`SelectionInfo`] snapshot from the live selection, or `None` when it
/// is empty (an empty selection is equivalent to no selection for clipping).
fn selection_info(sel: &SelectionRegion) -> Option<SelectionInfo> {
    let (x0, y0, x1, y1) = sel.bounds()?;
    Some(SelectionInfo {
        layer: sel.layer_idx,
        pixel_count: sel.pixels.len() as u64,
        bounds: [x0, y0, x1, y1],
    })
}

/// Build a full [`SelectionMask`] from the live selection, or `None` when it is
/// empty. Carries every selected pixel for exact FE-overlay reconciliation.
fn selection_mask(sel: &SelectionRegion) -> Option<SelectionMask> {
    if sel.is_empty() {
        return None;
    }
    Some(SelectionMask {
        layer: sel.layer_idx,
        pixels: sel.pixels.iter().map(|&(x, y)| Coord { x, y }).collect(),
    })
}

/// Derive a cel-scoped dirty hint from a freshly-committed history entry.
///
/// Returns `None` (→ full reload) for structural (`Meta`) patches or empty
/// pixel patches; otherwise the `(layer, frame)` plus the min/max bounding box
/// of every changed pixel.
fn patch_dirty(entry: &HistoryEntry) -> Option<CelDirty> {
    let pp = match &entry.patch_direct {
        Patch::Pixel(pp) => pp,
        Patch::Compound(pp, _) => pp.as_ref(),
        Patch::Meta(_) => return None,
    };
    if pp.pixels.is_empty() {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
    for (x, y, _) in &pp.pixels {
        x0 = x0.min(*x);
        y0 = y0.min(*y);
        x1 = x1.max(*x);
        y1 = y1.max(*y);
    }
    Some(CelDirty {
        layer: pp.layer_idx,
        frame: pp.frame_idx,
        rect: (x0, y0, x1 - x0 + 1, y1 - y0 + 1),
    })
}

// ─── Optimistic-concurrency check ─────────────────────────────────────────

fn check_revision(expected: Option<Revision>, revision: &Arc<AtomicU64>) -> Result<(), CoreError> {
    let current = revision.load(Ordering::SeqCst);
    if let Some(exp) = expected {
        if exp != current {
            return Err(CoreError::StaleRevision {
                expected: exp,
                actual: current,
            });
        }
    }
    Ok(())
}

/// Returns `true` if the command is mutating (requires the revision check).
fn is_mutating(cmd: &Command) -> bool {
    !matches!(
        cmd,
        Command::Undo | Command::Redo | Command::UndoEntry { .. }
    )
}

// ─── Command dispatch ─────────────────────────────────────────────────────

fn apply_command_inner(
    doc: &mut Document,
    editor: &mut EditorState,
    revision: &Arc<AtomicU64>,
    history: &mut HistoryStack,
    actor: Actor,
    cmd: Command,
    expected_revision: Option<Revision>,
) -> Result<Receipt, CoreError> {
    // Optimistic-concurrency check for mutating commands.
    if is_mutating(&cmd) {
        check_revision(expected_revision, revision)?;
    }

    // Capture the label before `cmd` is moved into the match; stamped onto the
    // committed history entry afterwards.
    let label = cmd.label();

    let result = match cmd {
        // ── Document ────────────────────────────────────────────────────────
        Command::NewDocument {
            width,
            height,
            mode,
            palette,
        } => {
            // Clear the stale selection from the previous document before the reset.
            // Draws are clipped to the active selection, so a leftover selection would
            // mask all pixels on the new (empty) document to nothing (affected:0).
            // NewDocument clears history too, so no history patch is needed.
            editor.selection = None;
            apply_new_document(doc, revision, history, width, height, mode, palette)
        }

        // ── Pixel ops ───────────────────────────────────────────────────────
        Command::DrawPixel {
            layer,
            layer_id,
            layer_name,
            frame,
            at,
            color,
        } => {
            let f = frame.unwrap_or(doc.active_frame);
            let (inv, dir, _) = pixels::apply_draw_pixel_raw(
                doc,
                layer,
                layer_id.as_deref(),
                layer_name.as_deref(),
                f,
                at,
                color,
            )?;
            let (inv, dir, n) =
                constrain_to_selection(doc, editor, Patch::Pixel(inv), Patch::Pixel(dir));
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::SetPixels {
            layer,
            layer_id,
            layer_name,
            frame,
            pixels: px,
        } => {
            let f = frame.unwrap_or(doc.active_frame);
            let (inv, dir, _) = pixels::apply_set_pixels_raw(
                doc,
                layer,
                layer_id.as_deref(),
                layer_name.as_deref(),
                f,
                px,
            )?;
            let (inv, dir, n) =
                constrain_to_selection(doc, editor, Patch::Pixel(inv), Patch::Pixel(dir));
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::Erase {
            layer,
            layer_id,
            layer_name,
            frame,
            at,
        } => {
            let f = frame.unwrap_or(doc.active_frame);
            let (inv, dir, _) = pixels::apply_erase_raw(
                doc,
                layer,
                layer_id.as_deref(),
                layer_name.as_deref(),
                f,
                at,
            )?;
            let (inv, dir, n) =
                constrain_to_selection(doc, editor, Patch::Pixel(inv), Patch::Pixel(dir));
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::ClearLayer {
            layer,
            layer_id,
            layer_name,
            frame,
        } => {
            let f = frame.unwrap_or(doc.active_frame);
            let (inv, dir, n) = pixels::apply_clear_layer_raw(
                doc,
                layer,
                layer_id.as_deref(),
                layer_name.as_deref(),
                f,
            )?;
            Ok(commit(
                revision,
                history,
                actor,
                Patch::Pixel(inv),
                Patch::Pixel(dir),
                n,
            ))
        }

        // ── History ─────────────────────────────────────────────────────────
        Command::Undo => apply_undo(doc, editor, revision, history, actor),
        Command::Redo => apply_redo(doc, editor, revision, history),
        Command::UndoEntry { id } => apply_undo_entry(doc, editor, revision, history, actor, id),

        // ── Draw shapes (F-02 / F-03) ────────────────────────────────────────
        Command::DrawLine {
            layer,
            layer_id,
            layer_name,
            frame,
            from,
            to,
            color,
        } => {
            let f = frame.unwrap_or(doc.active_frame);
            let (inv, dir, _) = shapes::apply_draw_line_raw(
                doc,
                layer,
                layer_id.as_deref(),
                layer_name.as_deref(),
                f,
                from,
                to,
                color,
            )?;
            let (inv, dir, n) = constrain_to_selection(doc, editor, inv, dir);
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::DrawRect {
            layer,
            layer_id,
            layer_name,
            frame,
            from,
            to,
            color,
            filled,
        } => {
            let f = frame.unwrap_or(doc.active_frame);
            let (inv, dir, _) = shapes::apply_draw_rect_raw(
                doc,
                layer,
                layer_id.as_deref(),
                layer_name.as_deref(),
                f,
                from,
                to,
                color,
                filled,
            )?;
            let (inv, dir, n) = constrain_to_selection(doc, editor, inv, dir);
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::DrawEllipse {
            layer,
            layer_id,
            layer_name,
            frame,
            center,
            rx,
            ry,
            color,
            filled,
        } => {
            let f = frame.unwrap_or(doc.active_frame);
            let (inv, dir, _) = shapes::apply_draw_ellipse_raw(
                doc,
                layer,
                layer_id.as_deref(),
                layer_name.as_deref(),
                f,
                center,
                rx,
                ry,
                color,
                filled,
            )?;
            let (inv, dir, n) = constrain_to_selection(doc, editor, inv, dir);
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::DrawCurve {
            layer,
            layer_id,
            layer_name,
            frame,
            points,
            color,
        } => {
            let f = frame.unwrap_or(doc.active_frame);
            let (inv, dir, _) = shapes::apply_draw_curve_raw(
                doc,
                layer,
                layer_id.as_deref(),
                layer_name.as_deref(),
                f,
                points,
                color,
            )?;
            let (inv, dir, n) = constrain_to_selection(doc, editor, inv, dir);
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::FillBucket {
            layer,
            layer_id,
            layer_name,
            frame,
            at,
            color,
        } => {
            let f = frame.unwrap_or(doc.active_frame);
            let (inv, dir, _) = shapes::apply_fill_bucket_raw(
                doc,
                layer,
                layer_id.as_deref(),
                layer_name.as_deref(),
                f,
                at,
                color,
            )?;
            let (inv, dir, n) = constrain_to_selection(doc, editor, inv, dir);
            Ok(commit(revision, history, actor, inv, dir, n))
        }

        // ── Selection (F-04) ─────────────────────────────────────────────────
        Command::SelectRegion {
            layer,
            layer_id,
            layer_name,
            from,
            to,
        } => {
            let (inv, dir, n) = selection::apply_select_region(
                doc,
                editor,
                layer,
                layer_id.as_deref(),
                layer_name.as_deref(),
                from,
                to,
            )?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::MoveSelection { dx, dy } => {
            let (inv, dir, n) = selection::apply_move_selection(doc, editor, dx, dy)?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::Copy => {
            let (inv, dir, n) = selection::apply_copy(doc, editor)?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::Paste {
            at,
            layer,
            layer_id,
            layer_name,
        } => {
            let (inv, dir, n) = selection::apply_paste(
                doc,
                editor,
                at,
                layer,
                layer_id.as_deref(),
                layer_name.as_deref(),
            )?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::DeleteSelection => {
            let (inv, dir, n) = selection::apply_delete_selection(doc, editor)?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::SelectMask {
            layer,
            layer_id,
            layer_name,
            pixels: px,
        } => {
            let (inv, dir, n) = selection::apply_select_mask(
                doc,
                editor,
                layer,
                layer_id.as_deref(),
                layer_name.as_deref(),
                px,
            )?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::ClearSelection => {
            let (inv, dir, n) = selection::apply_clear_selection(doc, editor)?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::TransformSelection { op } => {
            let (inv, dir, n) = selection::apply_transform_selection(doc, editor, op)?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::ScaleSelection {
            origin,
            width,
            height,
        } => {
            let (inv, dir, n) =
                selection::apply_scale_selection(doc, editor, origin, width, height)?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }

        // ── Layers ──────────────────────────────────────────────────────────
        Command::NewLayer { name, above } => {
            let (inv, dir, n) = layers::apply_new_layer(doc, name, above)?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::DeleteLayer {
            layer,
            layer_id,
            layer_name,
        } => {
            let (inv, dir, n) =
                layers::apply_delete_layer(doc, layer, layer_id.as_deref(), layer_name.as_deref())?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::RenameLayer {
            layer,
            layer_id,
            layer_name,
            name,
        } => {
            let (inv, dir, n) = layers::apply_rename_layer(
                doc,
                layer,
                layer_id.as_deref(),
                layer_name.as_deref(),
                name,
            )?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::ReorderLayer {
            layer,
            layer_id,
            layer_name,
            z_order,
        } => {
            let (inv, dir, n) = layers::apply_reorder_layer(
                doc,
                layer,
                layer_id.as_deref(),
                layer_name.as_deref(),
                z_order,
            )?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::SetActiveLayer {
            layer,
            layer_id,
            layer_name,
        } => {
            let (inv, dir, n) = layers::apply_set_active_layer(
                doc,
                layer,
                layer_id.as_deref(),
                layer_name.as_deref(),
            )?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::SetLayerOpacity {
            layer,
            layer_id,
            layer_name,
            opacity,
        } => {
            let (inv, dir, n) = layers::apply_set_layer_opacity(
                doc,
                layer,
                layer_id.as_deref(),
                layer_name.as_deref(),
                opacity,
            )?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::SetBlendMode {
            layer,
            layer_id,
            layer_name,
            blend_mode,
        } => {
            let (inv, dir, n) = layers::apply_set_blend_mode(
                doc,
                layer,
                layer_id.as_deref(),
                layer_name.as_deref(),
                blend_mode,
            )?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::MergeLayer {
            layer,
            layer_id,
            layer_name,
        } => {
            let (inv, dir, n) =
                layers::apply_merge_layer(doc, layer, layer_id.as_deref(), layer_name.as_deref())?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::SetLayerVisible {
            layer,
            layer_id,
            layer_name,
            visible,
        } => {
            let (inv, dir, n) = layers::apply_set_layer_visible(
                doc,
                layer,
                layer_id.as_deref(),
                layer_name.as_deref(),
                visible,
            )?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::SetLayerLocked {
            layer,
            layer_id,
            layer_name,
            locked,
        } => {
            let (inv, dir, n) = layers::apply_set_layer_locked(
                doc,
                layer,
                layer_id.as_deref(),
                layer_name.as_deref(),
                locked,
            )?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::DuplicateLayer {
            layer,
            layer_id,
            layer_name,
        } => {
            let (inv, dir, n) = layers::apply_duplicate_layer(
                doc,
                layer,
                layer_id.as_deref(),
                layer_name.as_deref(),
            )?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::SetLayerGroup {
            layer,
            layer_id,
            layer_name,
            group_id,
        } => {
            let (inv, dir, n) = layers::apply_set_layer_group(
                doc,
                layer,
                layer_id.as_deref(),
                layer_name.as_deref(),
                group_id,
            )?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::ImportLayer {
            name,
            above,
            frame,
            buffer,
        } => {
            let (inv, dir, n) = layers::apply_import_layer(doc, name, above, frame, buffer)?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }

        // ── Palette ─────────────────────────────────────────────────────────
        Command::SetPalette { palette } => {
            let (inv, dir, n) = palette::apply_set_palette(doc, palette)?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::SetColorIndex { index, color } => {
            let (inv, dir, n) = palette::apply_set_color_index(doc, index, color)?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::RemapPalette { mapping } => {
            let (inv, dir, n) = palette::apply_remap_palette(doc, mapping)?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }

        // ── Animation ───────────────────────────────────────────────────────
        Command::AddFrame { after } => {
            let (inv, dir, n) = anim::apply_add_frame(doc, after)?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::DeleteFrame { index } => {
            let (inv, dir, n) = anim::apply_delete_frame(doc, index)?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::DuplicateFrame { index } => {
            let (inv, dir, n) = anim::apply_duplicate_frame(doc, index)?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::ReorderFrame { index, to_index } => {
            let (inv, dir, n) = anim::apply_reorder_frame(doc, index, to_index)?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::SetActiveFrame { index } => {
            let (inv, dir, n) = anim::apply_set_active_frame(doc, index)?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::SetFrameDuration { index, duration_ms } => {
            let (inv, dir, n) = anim::apply_set_frame_duration(doc, index, duration_ms)?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::SetOnionSkin {
            enabled,
            prev_frames,
            next_frames,
        } => {
            let (inv, dir, n) =
                anim::apply_set_onion_skin(editor, enabled, prev_frames, next_frames);
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::AddFrameTag {
            name,
            from_frame,
            to_frame,
            direction,
        } => {
            let (inv, dir, n) =
                anim::apply_add_frame_tag(doc, name, from_frame, to_frame, direction)?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
        Command::LinkCel {
            frame,
            layer,
            linked_frame,
        } => {
            let (inv, dir, n) = anim::apply_link_cel(doc, frame, layer, linked_frame)?;
            Ok(commit(revision, history, actor, inv, dir, n))
        }
    };

    // Stamp the command label onto the entry just pushed by `commit` (if any).
    // The revision guard skips undo/redo/undo_entry, which push no new entry.
    if let Ok(receipt) = &result {
        if let Some(entry) = history.last_entry_mut() {
            if entry.revision == receipt.revision {
                entry.label = label;
            }
        }
    }
    result
}

// ─── commit helper ────────────────────────────────────────────────────────

/// Restrict a freshly-applied draw patch to the active selection.
///
/// `write_raw_pixels_on_layer` emits `inv`/`dir` index-aligned, so any pixel the
/// draw wrote outside the selection is reverted in the document and dropped from
/// both patch sides. With no active (non-empty) selection the patches pass through.
fn constrain_to_selection(
    doc: &mut Document,
    editor: &EditorState,
    inv: Patch,
    dir: Patch,
) -> (Patch, Patch, u64) {
    let sel = match &editor.selection {
        Some(s) if !s.is_empty() => s,
        _ => {
            let n = pixel_patch_len(&dir);
            return (inv, dir, n);
        }
    };

    let (Patch::Pixel(inv_pp), Patch::Pixel(dir_pp)) = (&inv, &dir) else {
        let n = pixel_patch_len(&dir);
        return (inv, dir, n);
    };

    let layer_idx = dir_pp.layer_idx;
    let frame_idx = dir_pp.frame_idx;
    let mut keep_inv: Vec<(u32, u32, [u8; 4])> = Vec::new();
    let mut keep_dir: Vec<(u32, u32, [u8; 4])> = Vec::new();
    let mut revert: Vec<(u32, u32, [u8; 4])> = Vec::new();
    for (i, &(x, y, _after)) in dir_pp.pixels.iter().enumerate() {
        if sel.contains(x, y) {
            keep_inv.push(inv_pp.pixels[i]);
            keep_dir.push(dir_pp.pixels[i]);
        } else {
            revert.push(inv_pp.pixels[i]);
        }
    }

    let n = keep_dir.len() as u64;
    if !revert.is_empty() {
        // Restore out-of-selection pixels; the revert's own patches are unused.
        let _ = pixels::write_raw_pixels_on_layer(doc, layer_idx, frame_idx, &revert);
    }

    (
        Patch::Pixel(PixelPatch {
            layer_idx,
            frame_idx,
            pixels: keep_inv,
        }),
        Patch::Pixel(PixelPatch {
            layer_idx,
            frame_idx,
            pixels: keep_dir,
        }),
        n,
    )
}

/// Number of pixels touched by a patch (0 for non-pixel patches).
fn pixel_patch_len(p: &Patch) -> u64 {
    match p {
        Patch::Pixel(pp) => pp.pixels.len() as u64,
        _ => 0,
    }
}

/// Increment the revision, push a history entry, and build a `Receipt`.
fn commit(
    revision: &Arc<AtomicU64>,
    history: &mut HistoryStack,
    actor: Actor,
    patch_inverse: Patch,
    patch_direct: Patch,
    affected: u64,
) -> Receipt {
    let new_rev = revision.fetch_add(1, Ordering::SeqCst) + 1;
    let entry = HistoryEntry {
        id: Uuid::new_v4(),
        actor,
        patch_inverse,
        patch_direct,
        revision: new_rev,
        affected,
        ts: Utc::now(),
        label: "",
    };
    let history_id = entry.id;
    history.push(entry);
    Receipt {
        revision: new_rev,
        affected,
        history_id,
    }
}

// ─── Undo / Redo ──────────────────────────────────────────────────────────

fn apply_undo(
    doc: &mut Document,
    editor: &mut EditorState,
    revision: &Arc<AtomicU64>,
    history: &mut HistoryStack,
    actor: Actor,
) -> Result<Receipt, CoreError> {
    // AI clients undo only their OWN most-recent stroke (actor-scoped); the
    // human's Ctrl+Z stays global LIFO.
    let entry = match actor {
        Actor::Ai(_) => history.undo_for_actor(&actor, doc, editor)?,
        Actor::Human => history.undo_global(doc, editor)?,
    };
    let new_rev = revision.fetch_add(1, Ordering::SeqCst) + 1;
    let affected = entry.affected;
    Ok(Receipt {
        revision: new_rev,
        affected,
        history_id: entry.id,
    })
}

/// Surgically undo a specific past entry by id (MCP `undo_command`).
///
/// The entry must be owned by `actor`; the engine restores the pixels beneath
/// it and replays later non-conflicting commands.
fn apply_undo_entry(
    doc: &mut Document,
    editor: &mut EditorState,
    revision: &Arc<AtomicU64>,
    history: &mut HistoryStack,
    actor: Actor,
    id: Uuid,
) -> Result<Receipt, CoreError> {
    let entry = history.undo_entry_by_id(id, &actor, doc, editor)?;
    let new_rev = revision.fetch_add(1, Ordering::SeqCst) + 1;
    let affected = entry.affected;
    Ok(Receipt {
        revision: new_rev,
        affected,
        history_id: entry.id,
    })
}

fn apply_redo(
    doc: &mut Document,
    editor: &mut EditorState,
    revision: &Arc<AtomicU64>,
    history: &mut HistoryStack,
) -> Result<Receipt, CoreError> {
    let entry = history.redo(doc, editor)?;
    let new_rev = revision.fetch_add(1, Ordering::SeqCst) + 1;
    let affected = entry.affected;
    Ok(Receipt {
        revision: new_rev,
        affected,
        history_id: entry.id,
    })
}

// ─── NewDocument ──────────────────────────────────────────────────────────

fn apply_new_document(
    doc: &mut Document,
    revision: &Arc<AtomicU64>,
    history: &mut HistoryStack,
    width: u32,
    height: u32,
    mode: ColorMode,
    palette: Option<Palette>,
) -> Result<Receipt, CoreError> {
    if width == 0 || height == 0 {
        return Err(CoreError::InvalidParams(
            "document dimensions must be non-zero".into(),
        ));
    }
    *doc = create_initial_document(width, height, mode, palette);
    history.clear();
    let new_rev = revision.fetch_add(1, Ordering::SeqCst) + 1;
    Ok(Receipt {
        revision: new_rev,
        affected: 0,
        history_id: Uuid::new_v4(),
    })
}

// ─── Document factory ─────────────────────────────────────────────────────

/// Create a brand-new `Document` with one layer, one frame, and one empty cel.
pub fn create_initial_document(
    width: u32,
    height: u32,
    mode: ColorMode,
    palette: Option<Palette>,
) -> Document {
    let layer = Layer {
        id: Uuid::new_v4(),
        z_order: 0,
        name: "Layer 1".into(),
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
        buffer: PixelBuffer::new(width, height),
    };
    let palette = palette.unwrap_or_else(|| Palette {
        id: Uuid::new_v4(),
        name: "Default".into(),
        indexed: mode == ColorMode::Indexed,
        colors: if mode == ColorMode::Indexed {
            default_palette()
        } else {
            vec![]
        },
    });
    Document {
        id: Uuid::new_v4(),
        name: "Untitled".into(),
        width,
        height,
        color_mode: mode,
        active_frame: 0,
        active_layer: 0,
        layers: vec![layer],
        frames: vec![frame],
        tags: vec![],
        cels: vec![cel],
        palette,
    }
}

fn default_palette() -> Vec<[u8; 4]> {
    vec![
        [0, 0, 0, 0],         // 0: transparent
        [0, 0, 0, 255],       // 1: black
        [255, 255, 255, 255], // 2: white
        [255, 0, 0, 255],     // 3: red
        [0, 255, 0, 255],     // 4: green
        [0, 0, 255, 255],     // 5: blue
        [255, 255, 0, 255],   // 6: yellow
        [0, 255, 255, 255],   // 7: cyan
        [255, 0, 255, 255],   // 8: magenta
        [128, 0, 0, 255],     // 9: dark red
        [0, 128, 0, 255],     // 10: dark green
        [0, 0, 128, 255],     // 11: dark blue
        [128, 128, 0, 255],   // 12: olive
        [128, 0, 128, 255],   // 13: purple
        [0, 128, 128, 255],   // 14: teal
        [128, 128, 128, 255], // 15: grey
    ]
}

// ─── Tests ────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::HistoryStack;
    use crate::state::{EditorState, SelectionRegion};
    use drawkov_model::Color;

    // selection_info: a non-empty selection yields layer / pixel_count / bbox.
    #[test]
    fn selection_info_reports_bounds_and_count() {
        let sel = SelectionRegion::from_rect(2, (1, 1), (3, 4), 8, 8);
        let info = selection_info(&sel).expect("non-empty selection -> Some");
        assert_eq!(info.layer, 2);
        assert_eq!(info.pixel_count, 3 * 4); // x:1..=3 (3) * y:1..=4 (4)
        assert_eq!(info.bounds, [1, 1, 3, 4]);
    }

    // selection_info: an empty selection (all pixels clipped out) reads as None,
    // matching "no selection" — an empty selection never masks a draw.
    #[test]
    fn selection_info_empty_is_none() {
        // A rect entirely outside an 8x8 canvas clips to zero pixels.
        let sel = SelectionRegion::from_rect(0, (20, 20), (25, 25), 8, 8);
        assert!(sel.is_empty());
        assert!(selection_info(&sel).is_none());
    }

    // affects_selection: selection/structural commands flag a reconcile; pure
    // pixel draws and Copy (reads selection, never mutates) do not.
    #[test]
    fn affects_selection_whitelist() {
        let coord = Coord { x: 0, y: 0 };
        assert!(affects_selection(&Command::SelectRegion {
            layer: None,
            layer_id: None,
            layer_name: None,
            from: coord,
            to: coord,
        }));
        assert!(affects_selection(&Command::ClearSelection));
        assert!(affects_selection(&Command::MoveSelection { dx: 1, dy: 0 }));
        assert!(affects_selection(&Command::DeleteSelection));
        assert!(affects_selection(&Command::Undo));
        assert!(affects_selection(&Command::Redo));
        assert!(affects_selection(&Command::NewDocument {
            width: 8,
            height: 8,
            mode: ColorMode::Rgba,
            palette: None,
        }));

        assert!(!affects_selection(&Command::Copy));
        assert!(!affects_selection(&Command::DrawPixel {
            layer: None,
            layer_id: None,
            layer_name: None,
            frame: None,
            at: coord,
            color: Color::Rgba(0, 0, 0, 255),
        }));
        assert!(!affects_selection(&Command::ClearLayer {
            layer: Some(0),
            layer_id: None,
            layer_name: None,
            frame: None,
        }));
    }

    /// Regression test for: new_document leaves a stale selection in EditorState.
    ///
    /// Before the fix, `apply_new_document` never received `editor` and so never
    /// cleared `editor.selection`. A subsequent draw would be clipped by the
    /// stale selection (which references the old document's layer/coords) and
    /// produce `affected:0` — a silent no-op.
    ///
    /// After the fix, `editor.selection` must be `None` after `NewDocument`.
    #[test]
    fn new_document_clears_stale_selection() {
        let mut doc = create_initial_document(8, 8, ColorMode::Rgba, None);
        let revision = Arc::new(AtomicU64::new(0));
        let mut history = HistoryStack::new(100);
        let mut editor = EditorState::default();

        // Inject a stale selection (as if the user had selected something before
        // issuing new_document via MCP/keyboard).
        editor.selection = Some(SelectionRegion::from_rect(0, (0, 0), (3, 3), 8, 8));
        assert!(
            editor.selection.is_some(),
            "pre-condition: selection must be set before the command"
        );

        apply_command_inner(
            &mut doc,
            &mut editor,
            &revision,
            &mut history,
            Actor::Human,
            Command::NewDocument {
                width: 16,
                height: 16,
                mode: ColorMode::Rgba,
                palette: None,
            },
            None,
        )
        .unwrap();

        // The stale selection MUST be cleared; if it persists, any draw on the
        // new document is silently masked to nothing (affected:0).
        assert!(
            editor.selection.is_none(),
            "new_document must clear editor.selection; stale selection masks all draws to nothing"
        );
    }

    /// Clipboard is intentionally preserved across new_document (cross-document
    /// paste is a valid workflow). Verify it is untouched.
    #[test]
    fn new_document_preserves_clipboard() {
        use crate::state::ClipboardBuffer;

        let mut doc = create_initial_document(8, 8, ColorMode::Rgba, None);
        let revision = Arc::new(AtomicU64::new(0));
        let mut history = HistoryStack::new(100);
        let mut editor = EditorState::default();

        // Put something in the clipboard.
        editor.clipboard = Some(ClipboardBuffer {
            width: 2,
            height: 2,
            buffer: PixelBuffer::new(2, 2),
            color_mode: ColorMode::Rgba,
        });

        apply_command_inner(
            &mut doc,
            &mut editor,
            &revision,
            &mut history,
            Actor::Human,
            Command::NewDocument {
                width: 4,
                height: 4,
                mode: ColorMode::Rgba,
                palette: None,
            },
            None,
        )
        .unwrap();

        assert!(
            editor.clipboard.is_some(),
            "clipboard must be preserved across new_document (cross-document paste is valid)"
        );
    }
}
