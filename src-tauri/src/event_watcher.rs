//! Update-notification watcher task.
//!
//! Bridges the core applier's sync `mpsc::Receiver<UpdateNotification>` to
//! Tauri events (`doc-updated`, `timeline-updated`).  Notifications are
//! coalesced per 16 ms frame so the UI is never flooded.
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use tauri::{AppHandle, Emitter};

use drawkov_core::{CelDirty, UpdateNotification};
use drawkov_model::ipc::{EVT_DOC_UPDATED, EVT_TIMELINE_UPDATED};
use serde::Serialize;

#[derive(Debug, Serialize, Clone, Copy)]
struct DirtyRectPayload {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
}

#[derive(Debug, Serialize, Clone, Copy)]
struct CelDirtyPayload {
    layer: usize,
    frame: usize,
    rect: DirtyRectPayload,
}

#[derive(Debug, Serialize, Clone)]
struct DocUpdatedPayload {
    revision: u64,
    dirty: Option<CelDirtyPayload>,
    /// Monotonic selection counter (max across the coalesced batch); the UI pulls
    /// the full selection mask only when this advances past its last-seen value.
    selection_epoch: u64,
}

/// Spawn the update-watcher task on the Tokio runtime.
///
/// Returns an `AbortHandle` that the caller can use to stop the task when the
/// engine is replaced (open/new document).
pub fn spawn_update_watcher(
    app: AppHandle,
    receiver: Receiver<UpdateNotification>,
) -> tauri::async_runtime::JoinHandle<()> {
    let task = tauri::async_runtime::spawn(async move {
        loop {
            // Try to receive; if nothing is ready, yield for ~16 ms.
            match receiver.try_recv() {
                Ok(first) => {
                    // Coalesce all notifications that arrived in the same batch.
                    let mut revision = first.revision;
                    let mut dirty = first.dirty;
                    let mut selection_epoch = first.selection_epoch;

                    while let Ok(n) = receiver.try_recv() {
                        // Keep the highest revision.
                        if n.revision > revision {
                            revision = n.revision;
                        }
                        // Merge dirty rects: None means whole-canvas.
                        dirty = merge_dirty(dirty, n.dirty);
                        // Keep the highest selection epoch.
                        if n.selection_epoch > selection_epoch {
                            selection_epoch = n.selection_epoch;
                        }
                    }

                    let payload = DocUpdatedPayload {
                        revision,
                        dirty: dirty.map(|d| CelDirtyPayload {
                            layer: d.layer,
                            frame: d.frame,
                            rect: DirtyRectPayload {
                                x: d.rect.0,
                                y: d.rect.1,
                                w: d.rect.2,
                                h: d.rect.3,
                            },
                        }),
                        selection_epoch,
                    };
                    let _ = app.emit(EVT_DOC_UPDATED, payload);

                    // EVT_TIMELINE_UPDATED: emit on every structural notification
                    // (dirty == None means the document structure may have changed).
                    if dirty.is_none() {
                        let _ = app.emit(
                            EVT_TIMELINE_UPDATED,
                            serde_json::json!({ "revision": revision }),
                        );
                    }
                }

                Err(TryRecvError::Empty) => {
                    tokio::time::sleep(Duration::from_millis(16)).await;
                }

                Err(TryRecvError::Disconnected) => {
                    // Engine was dropped (swap happened) — task is done.
                    break;
                }
            }
        }
    });

    task
}

/// Merge two cel-scoped dirty hints from the same coalescing batch.
///
/// `None` ("whole document / structural") dominates. Two hints for *different*
/// cels also collapse to `None` (full reload) since one rect payload can only
/// describe one cel. Same-cel hints union their rects.
fn merge_dirty(a: Option<CelDirty>, b: Option<CelDirty>) -> Option<CelDirty> {
    match (a, b) {
        (None, _) | (_, None) => None,
        (Some(a), Some(b)) => {
            if a.layer != b.layer || a.frame != b.frame {
                return None;
            }
            Some(CelDirty {
                layer: a.layer,
                frame: a.frame,
                rect: union_rect(a.rect, b.rect),
            })
        }
    }
}

/// Union of two `(x, y, w, h)` rects, treating a zero-size rect as empty
/// (identity): `union(empty, r) = r`, `union(empty, empty) = (0, 0, 0, 0)`.
fn union_rect(a: (u32, u32, u32, u32), b: (u32, u32, u32, u32)) -> (u32, u32, u32, u32) {
    let a_empty = a.2 == 0 || a.3 == 0;
    let b_empty = b.2 == 0 || b.3 == 0;
    if a_empty && b_empty {
        return (0, 0, 0, 0);
    }
    if a_empty {
        return b;
    }
    if b_empty {
        return a;
    }
    let x0 = a.0.min(b.0);
    let y0 = a.1.min(b.1);
    let x1 = (a.0 + a.2).max(b.0 + b.2);
    let y1 = (a.1 + a.3).max(b.1 + b.3);
    (x0, y0, x1 - x0, y1 - y0)
}
