//! IPC command handlers — one `#[tauri::command]` per CMD_* constant.
//!
//! Each sub-module owns one logical group of commands.  All handlers follow
//! the same pattern:
//!
//! ```text
//! payload deserialization  →  Command construction  →  sink.submit(Human, cmd, None)
//!                                                     →  Ok(Receipt) | Err(IpcError)
//! ```
//!
//! Read-only handlers use `DocRead::snapshot` (no lock held after the call).

pub mod anim;
pub mod doc_lifecycle;
pub mod draw;
pub mod governance;
pub mod history;
pub mod layers;
pub mod macros;
pub mod palette;
pub mod reads;
