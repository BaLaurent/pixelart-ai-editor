//! `drawkov-model` — plain data model and all cross-module contracts.
//!
//! Every backend crate (`drawkov-core`, `drawkov-mcp`, …) depends on this crate.
//! It contains:
//! - Scalar/id types (`ids`)
//! - Plain document model (`model`) — owned solely by the core applier at runtime
//! - The full command enum (`command`) — the write contract
//! - Core seam traits and read DTOs (`api`)
//! - Error type with stable JSON-RPC codes (`error`)
//! - RO/RW capability table (`capability`)
//! - Audit types and sink trait (`audit`)
//! - Settings DTO (`settings`)
//! - Macro definition (`macro_def`)
//! - IPC/event name constants (`ipc`)

pub mod api;
pub mod audit;
pub mod capability;
pub mod command;
pub mod error;
pub mod ids;
pub mod ipc;
pub mod macro_def;
pub mod model;
pub mod settings;

// Primary re-exports for ergonomic crate-level usage.
pub use api::{
    CommandSink, DocInfo, DocRead, FrameInfo, HistoryRead, HistorySummary, LayerInfo, PaletteInfo,
    Receipt, SelectionInfo, SelectionMask, SelectionRead, TagInfo,
};
pub use audit::{AuditEntry, AuditKind, AuditSink};
pub use capability::requires_rw;
pub use command::{Command, PixelEntry, TransformOp};
pub use error::CoreError;
pub use ids::{Actor, BlendMode, Color, ColorMode, Coord, Revision, TagDirection};
pub use macro_def::MacroDef;
pub use model::{
    decode_index, encode_index, Cel, Document, Frame, FrameTag, Layer, Palette, PixelBuffer,
};
pub use settings::Settings;
