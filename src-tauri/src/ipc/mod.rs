//! IPC command handlers.
//!
//! All document mutations (draw, layers, palette, animation, history) flow
//! through `dispatch::submit_command`, which deserializes the `Command`
//! discriminated union and submits it with `Actor::Human`:
//!
//! ```text
//! Command (serde-tagged JSON)  →  sink.submit(Human, cmd, None)
//!                                →  Ok(Receipt) | Err(IpcError)
//! ```
//!
//! Read-only handlers use `DocRead::snapshot` (no lock held after the call).
//! Document lifecycle, macros, and governance keep dedicated commands.

pub mod dispatch;
pub mod doc_lifecycle;
pub mod governance;
pub mod macros;
pub mod reads;
