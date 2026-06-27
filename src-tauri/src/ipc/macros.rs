//! Macro IPC commands: record, play, list, save, delete.

use tauri::State;

use drawkov_macros::{manage, record::Recorder, replay};
use drawkov_model::Actor;

use crate::error::IpcError;
use crate::state::AppState;

/// Toggle macro recording on.
///
/// If already recording this is a no-op.  Clears any previously recorded commands.
#[tauri::command]
pub fn record_macro(state: State<AppState>) -> Result<(), IpcError> {
    let mut guard = state.recorder.lock();
    let rec = guard.get_or_insert_with(Recorder::new);
    rec.start();
    Ok(())
}

/// Stop recording and save the result under `name`.
///
/// Returns an error if no recording is in progress or the name is invalid.
#[tauri::command]
pub fn save_macro(state: State<AppState>, name: String) -> Result<(), IpcError> {
    manage::validate_name(&name).map_err(Into::<crate::error::IpcError>::into)?;

    let def = {
        let mut guard = state.recorder.lock();
        let mut rec = guard
            .take()
            .ok_or_else(|| IpcError::from("no recording in progress"))?;
        rec.stop();
        rec.into_macro(name.clone())
    };

    // Persist to SQLite.
    state
        .db
        .macro_save(&def)
        .map_err(|e| IpcError::from(format!("macro_save: {e}")))
}

/// Play back a saved macro.
#[tauri::command]
pub fn play_macro(state: State<AppState>, name: String) -> Result<(), IpcError> {
    let macros = state
        .db
        .macro_list()
        .map_err(|e| IpcError::from(format!("macro_list: {e}")))?;
    let def = macros
        .into_iter()
        .find(|m| m.name == name)
        .ok_or_else(|| IpcError::from(format!("macro not found: {name}")))?;

    replay::play(&*state.app_sink, &def, Actor::Human).map_err(Into::into)
}

/// Return all saved macros (name + command count).
#[tauri::command]
pub fn list_macros(state: State<AppState>) -> Result<Vec<serde_json::Value>, IpcError> {
    let macros = state
        .db
        .macro_list()
        .map_err(|e| IpcError::from(format!("macro_list: {e}")))?;
    Ok(macros
        .into_iter()
        .map(|m| {
            serde_json::json!({
                "name": m.name,
                "command_count": m.commands.len(),
            })
        })
        .collect())
}

/// Delete a saved macro by name.
#[tauri::command]
pub fn delete_macro(state: State<AppState>, name: String) -> Result<(), IpcError> {
    state
        .db
        .macro_delete(&name)
        .map_err(|e| IpcError::from(format!("macro_delete: {e}")))
}
