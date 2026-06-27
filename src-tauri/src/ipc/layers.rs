//! Layer IPC commands.

use tauri::State;

use drawkov_model::{Actor, BlendMode, Command, CommandSink, Receipt};

use crate::error::IpcError;
use crate::state::AppState;

#[tauri::command]
pub fn new_layer(
    state: State<AppState>,
    name: Option<String>,
    above: Option<usize>,
) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(Actor::Human, Command::NewLayer { name, above }, None)
        .map_err(Into::into)
}

#[tauri::command]
pub fn delete_layer(state: State<AppState>, layer: usize) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(Actor::Human, Command::DeleteLayer { layer }, None)
        .map_err(Into::into)
}

#[tauri::command]
pub fn rename_layer(
    state: State<AppState>,
    layer: usize,
    name: String,
) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(Actor::Human, Command::RenameLayer { layer, name }, None)
        .map_err(Into::into)
}

#[tauri::command]
pub fn reorder_layer(
    state: State<AppState>,
    layer: usize,
    z_order: i32,
) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(Actor::Human, Command::ReorderLayer { layer, z_order }, None)
        .map_err(Into::into)
}

#[tauri::command]
pub fn set_active_layer(state: State<AppState>, layer: usize) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(Actor::Human, Command::SetActiveLayer { layer }, None)
        .map_err(Into::into)
}

#[tauri::command]
pub fn set_layer_opacity(
    state: State<AppState>,
    layer: usize,
    opacity: f32,
) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(
            Actor::Human,
            Command::SetLayerOpacity { layer, opacity },
            None,
        )
        .map_err(Into::into)
}

#[tauri::command]
pub fn set_blend_mode(
    state: State<AppState>,
    layer: usize,
    blend_mode: BlendMode,
) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(
            Actor::Human,
            Command::SetBlendMode { layer, blend_mode },
            None,
        )
        .map_err(Into::into)
}

#[tauri::command]
pub fn merge_layer(state: State<AppState>, layer: usize) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(Actor::Human, Command::MergeLayer { layer }, None)
        .map_err(Into::into)
}

#[tauri::command]
pub fn set_layer_visible(
    state: State<AppState>,
    layer: usize,
    visible: bool,
) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(
            Actor::Human,
            Command::SetLayerVisible { layer, visible },
            None,
        )
        .map_err(Into::into)
}

#[tauri::command]
pub fn set_layer_locked(
    state: State<AppState>,
    layer: usize,
    locked: bool,
) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(
            Actor::Human,
            Command::SetLayerLocked { layer, locked },
            None,
        )
        .map_err(Into::into)
}

#[tauri::command]
pub fn duplicate_layer(state: State<AppState>, layer: usize) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(Actor::Human, Command::DuplicateLayer { layer }, None)
        .map_err(Into::into)
}

#[tauri::command]
pub fn set_layer_group(
    state: State<AppState>,
    layer: usize,
    group_id: Option<String>,
) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(
            Actor::Human,
            Command::SetLayerGroup { layer, group_id },
            None,
        )
        .map_err(Into::into)
}
