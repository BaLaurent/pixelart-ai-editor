//! Single-entry command dispatcher.
//!
//! The frontend sends every draw / layer / palette / animation / history
//! mutation through one Tauri command, `submit_command`, carrying the whole
//! `Command` discriminated union (`{ "type": "set_pixels", .. }`).  The
//! `Command` enum is `#[serde(tag = "type", rename_all = "snake_case")]`, so it
//! deserializes directly from that wire payload.  All human-originated commands
//! are submitted with `Actor::Human` (no consent gate; governance applies only
//! to AI clients via the MCP layer).

use tauri::State;

use drawkov_model::{Actor, Command, CommandSink, Receipt};

use crate::error::IpcError;
use crate::state::AppState;

/// Apply one `Command` to the engine on behalf of the local human operator.
#[tauri::command]
pub fn submit_command(state: State<AppState>, cmd: Command) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(Actor::Human, cmd, None)
        .map_err(Into::into)
}
