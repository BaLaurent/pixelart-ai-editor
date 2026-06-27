//! Animation IPC commands.

use tauri::State;

use drawkov_model::{Actor, Command, CommandSink, Receipt, TagDirection};

use crate::error::IpcError;
use crate::state::AppState;

#[tauri::command]
pub fn add_frame(state: State<AppState>, after: Option<usize>) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(Actor::Human, Command::AddFrame { after }, None)
        .map_err(Into::into)
}

#[tauri::command]
pub fn delete_frame(state: State<AppState>, index: usize) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(Actor::Human, Command::DeleteFrame { index }, None)
        .map_err(Into::into)
}

#[tauri::command]
pub fn duplicate_frame(state: State<AppState>, index: usize) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(Actor::Human, Command::DuplicateFrame { index }, None)
        .map_err(Into::into)
}

#[tauri::command]
pub fn set_active_frame(state: State<AppState>, index: usize) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(Actor::Human, Command::SetActiveFrame { index }, None)
        .map_err(Into::into)
}

#[tauri::command]
pub fn set_frame_duration(
    state: State<AppState>,
    index: usize,
    duration_ms: u32,
) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(
            Actor::Human,
            Command::SetFrameDuration { index, duration_ms },
            None,
        )
        .map_err(Into::into)
}

#[tauri::command]
pub fn set_onion_skin(
    state: State<AppState>,
    enabled: bool,
    prev_frames: u32,
    next_frames: u32,
) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(
            Actor::Human,
            Command::SetOnionSkin {
                enabled,
                prev_frames,
                next_frames,
            },
            None,
        )
        .map_err(Into::into)
}

#[tauri::command]
pub fn add_frame_tag(
    state: State<AppState>,
    name: String,
    from_frame: usize,
    to_frame: usize,
    direction: TagDirection,
) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(
            Actor::Human,
            Command::AddFrameTag {
                name,
                from_frame,
                to_frame,
                direction,
            },
            None,
        )
        .map_err(Into::into)
}

#[tauri::command]
pub fn link_cel(
    state: State<AppState>,
    frame: usize,
    layer: usize,
    linked_frame: usize,
) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(
            Actor::Human,
            Command::LinkCel {
                frame,
                layer,
                linked_frame,
            },
            None,
        )
        .map_err(Into::into)
}

#[tauri::command]
pub fn reorder_frame(
    state: State<AppState>,
    index: usize,
    to_index: usize,
) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(
            Actor::Human,
            Command::ReorderFrame { index, to_index },
            None,
        )
        .map_err(Into::into)
}
