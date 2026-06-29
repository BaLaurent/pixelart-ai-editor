//! `drawkov-core` — the single source of truth for pixels.
//!
//! Owns the live [`Document`][drawkov_model::Document], the single-writer MPSC
//! command queue + applier thread, the monotonic revision counter, and the
//! invertible-patch history (undo/redo/rollback).
//!
//! ## Quick start (Phase-4 wiring)
//!
//! ```rust,ignore
//! use drawkov_core::{start_engine, RollbackMode};
//! use drawkov_model::{ColorMode, Settings};
//! use std::sync::Arc;
//!
//! let (engine, sink, updates) = start_engine(
//!     drawkov_core::create_initial_document(64, 64, ColorMode::Rgba, None),
//!     Settings::default().history_limit,
//! );
//!
//! // Share the sink with MCP, macros, and UI:
//! let sink = Arc::new(sink);  // Arc<dyn CommandSink>
//!
//! // Read the document (no lock held after the call):
//! let snap = engine.snapshot();   // -> DocSnapshot : DocRead
//!
//! // Direct Arc access for persistence / render:
//! let doc_arc = engine.doc_arc();
//! let rev_arc = engine.revision_arc();
//!
//! // UI update loop:
//! while let Ok(notif) = updates.try_recv() { /* schedule repaint */ }
//! ```

pub mod applier;
pub mod engine;
pub mod history;
pub mod ops;
pub mod queue;
pub mod state;
pub mod validate;

// Primary re-exports.
pub use applier::create_initial_document;
pub use engine::{start_engine, start_engine_blank, CoreSink, DocSnapshot, Engine};
pub use history::RollbackMode;
pub use ops::pixels::{get_cel_pixels_from_doc, get_cel_pixels_rect_from_doc};
pub use queue::{CelDirty, UpdateNotification};
pub use state::EditorState;
