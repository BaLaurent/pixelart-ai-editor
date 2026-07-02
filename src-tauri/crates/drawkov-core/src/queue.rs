//! MPSC channel types for the single-writer command queue.
//!
//! `CommandEnvelope` carries a command from any number of producers to the single
//! applier thread (the sole document writer).  The `reply` field is a zero-capacity
//! sync channel that the applier sends the result back through, making `submit` a
//! synchronous call from the caller's perspective.
//!
//! `Envelope` allows the engine to also send out-of-band control messages (rollback).

use std::sync::mpsc;

use drawkov_model::{
    Actor, Command, CoreError, HistorySummary, Receipt, Revision, SelectionInfo, SelectionMask,
};

use crate::history::RollbackMode;

/// A single command queued from a producer (UI, MCP, macros) to the applier thread.
pub struct CommandEnvelope {
    pub actor: Actor,
    pub cmd: Command,
    /// Optimistic-concurrency guard: if `Some(rev)` and the live revision differs,
    /// the applier returns `StaleRevision`.
    pub expected_revision: Option<Revision>,
    /// Reply channel — zero-capacity so the sender blocks until the applier responds.
    pub reply: mpsc::SyncSender<Result<Receipt, CoreError>>,
}

/// Top-level message variants accepted by the applier thread.
pub enum Envelope {
    /// A normal document mutation.
    Command(CommandEnvelope),
    /// Rollback all commands from `actor` according to `mode`.
    ///
    /// Used by the app-shell on client disconnect/panic.
    Rollback {
        actor: Actor,
        mode: RollbackMode,
        /// Notified (with `()`) once the rollback is complete.
        reply: mpsc::SyncSender<()>,
    },

    /// Read a snapshot of the undo history (out-of-band query).
    ///
    /// Served by the applier thread, the sole owner of the history stack.
    /// `actor = Some(a)` filters to that actor's entries; `None` returns all.
    QueryHistory {
        actor: Option<Actor>,
        offset: usize,
        limit: usize,
        /// Receives the most-recent-first summaries.
        reply: mpsc::SyncSender<Vec<HistorySummary>>,
    },

    /// Read the active selection (out-of-band query).
    ///
    /// Served by the applier thread, the sole owner of the editor state.
    /// Replies with `None` when nothing is selected (or the selection is empty).
    QuerySelection {
        /// Receives the active selection snapshot.
        reply: mpsc::SyncSender<Option<SelectionInfo>>,
    },

    /// Read the full active-selection pixel mask (out-of-band query).
    ///
    /// Heavier than [`QuerySelection`](Self::QuerySelection); served the same way.
    /// Replies with `None` when nothing is selected.
    QuerySelectionMask {
        /// Receives the full selection mask.
        reply: mpsc::SyncSender<Option<SelectionMask>>,
    },
}

/// A cel-scoped dirty hint emitted by the applier: which `(layer, frame)` cel
/// changed and the bounding box of changed pixels within it.
///
/// A zero-size `rect` (`w == 0 || h == 0`) means the cel's metadata changed but
/// no pixel data did (selection/copy) — the UI skips all cel work.
#[derive(Debug, Clone, Copy)]
pub struct CelDirty {
    pub layer: usize,
    pub frame: usize,
    /// Changed-pixel bounding box `(x, y, w, h)` within the cel.
    pub rect: (u32, u32, u32, u32),
}

/// Notification emitted by the applier after each successful command.
///
/// The UI thread consumes this channel to know when to re-render.
/// The channel is unbounded; the UI should drain it before each repaint,
/// taking only the latest revision.
#[derive(Debug, Clone)]
pub struct UpdateNotification {
    /// The document revision after the command that triggered this notification.
    pub revision: Revision,
    /// The changed cel + rect, or `None` when the whole document was potentially
    /// affected (structural changes, undo/redo) and a full reload is required.
    pub dirty: Option<CelDirty>,
    /// Monotonic counter bumped whenever a command changed the active selection.
    /// The UI compares it against its last-seen value to decide when to pull the
    /// full selection mask, so selection-neutral hot-path draws transfer nothing.
    pub selection_epoch: u64,
}
