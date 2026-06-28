//! Update-notification watcher task.
//!
//! Bridges the core applier's sync `mpsc::Receiver<UpdateNotification>` to
//! Tauri events (`doc-updated`, `timeline-updated`).  Notifications are
//! coalesced per 16 ms frame so the UI is never flooded.
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use tauri::{AppHandle, Emitter};

use drawkov_core::UpdateNotification;
use drawkov_model::ipc::{EVT_DOC_UPDATED, EVT_TIMELINE_UPDATED};
use serde::Serialize;

#[derive(Debug, Serialize, Clone)]
struct DocUpdatedPayload {
    revision: u64,
    dirty: Option<(u32, u32, u32, u32)>,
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

                    while let Ok(n) = receiver.try_recv() {
                        // Keep the highest revision.
                        if n.revision > revision {
                            revision = n.revision;
                        }
                        // Merge dirty rects: None means whole-canvas.
                        dirty = merge_dirty(dirty, n.dirty);
                    }

                    let payload = DocUpdatedPayload { revision, dirty };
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

/// Merge two dirty rectangles.
///
/// `None` means "whole canvas affected" and dominates any specific rect.
fn merge_dirty(
    a: Option<(u32, u32, u32, u32)>,
    b: Option<(u32, u32, u32, u32)>,
) -> Option<(u32, u32, u32, u32)> {
    match (a, b) {
        (None, _) | (_, None) => None,
        (Some((ax, ay, aw, ah)), Some((bx, by, bw, bh))) => {
            let x0 = ax.min(bx);
            let y0 = ay.min(by);
            let x1 = (ax + aw).max(bx + bw);
            let y1 = (ay + ah).max(by + bh);
            Some((x0, y0, x1 - x0, y1 - y0))
        }
    }
}
