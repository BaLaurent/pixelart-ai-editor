//! `drawkov-mcp` — the MCP server adaptation seam for Drawkov.
//!
//! Provides:
//! - [`server::DrawkovMcp`] — the `rmcp` `ServerHandler` with injected state.
//! - All MCP tools (draw, read, structure, animation, palette, macro).
//! - All MCP resources (`canvas://grid`, `canvas://preview.png`, `canvas://layers`,
//!   `canvas://frames`, `canvas://palette`).
//! - The `pixel_art_assistant` prompt.
//! - [`transport::build_service`] — the axum router with the Streamable HTTP
//!   transport and the §6.1 garde-fou tower guard layer.
//!
//! # Adaptation seam invariant
//! This crate MUST NOT depend on `drawkov-core`, `drawkov-format-*`, or any
//! crate that writes to the filesystem.  `DrawkovMcp` is constructed with
//! injected trait objects only, enforcing this at compile time.

pub mod error;
pub mod prompt;
pub mod resources;
pub mod server;
pub mod tools;
pub mod transport;

pub use server::DrawkovMcp;
pub use transport::{build_service, McpConfig};
