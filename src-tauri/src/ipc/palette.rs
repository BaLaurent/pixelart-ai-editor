//! Palette IPC commands.

use tauri::State;

use drawkov_model::{Actor, Color, Command, CommandSink, Palette, Receipt};

use crate::error::IpcError;
use crate::state::AppState;

#[tauri::command]
pub fn set_palette(state: State<AppState>, palette: Palette) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(Actor::Human, Command::SetPalette { palette }, None)
        .map_err(Into::into)
}

#[tauri::command]
pub fn set_color_index(
    state: State<AppState>,
    index: u16,
    color: Color,
) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(Actor::Human, Command::SetColorIndex { index, color }, None)
        .map_err(Into::into)
}

#[tauri::command]
pub fn remap_palette(state: State<AppState>, mapping: Vec<u16>) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(Actor::Human, Command::RemapPalette { mapping }, None)
        .map_err(Into::into)
}
