//! History IPC commands: undo and redo.

use tauri::State;

use drawkov_model::{Actor, Command, CommandSink, Receipt};

use crate::error::IpcError;
use crate::state::AppState;

#[tauri::command]
pub fn undo(state: State<AppState>) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(Actor::Human, Command::Undo, None)
        .map_err(Into::into)
}

#[tauri::command]
pub fn redo(state: State<AppState>) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(Actor::Human, Command::Redo, None)
        .map_err(Into::into)
}
