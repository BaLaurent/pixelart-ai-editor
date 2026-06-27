//! MPSC channel types for the single-writer command queue.
//!
//! `CommandEnvelope` carries a command from any number of producers to the single
//! applier thread (the sole document writer).  The `reply` field is a zero-capacity
//! sync channel that the applier sends the result back through, making `submit` a
//! synchronous call from the caller's perspective.
//!
//! `Envelope` allows the engine to also send out-of-band control messages (rollback).

use std::sync::mpsc;

use drawkov_model::{Actor, Command, CoreError, Receipt, Revision};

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
    /// The bounding box of changed pixels `(x, y, w, h)`, or `None` when the
    /// whole canvas was potentially affected (e.g. `NewDocument`, `ClearLayer`).
    pub dirty: Option<(u32, u32, u32, u32)>,
}
