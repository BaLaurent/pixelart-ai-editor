//! Read-only IPC queries — no mutation, no Receipt.

use tauri::State;

use drawkov_model::{Color, DocInfo, DocRead, FrameInfo, LayerInfo, PaletteInfo};

use crate::error::IpcError;
use crate::state::AppState;

#[tauri::command]
pub fn get_canvas_info(state: State<AppState>) -> Result<DocInfo, IpcError> {
    Ok(state.app_doc.info())
}

#[tauri::command]
pub fn get_pixels(
    state: State<AppState>,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
) -> Result<Vec<Color>, IpcError> {
    state.app_doc.get_pixels(x, y, w, h).map_err(Into::into)
}

#[tauri::command]
pub fn get_layers(state: State<AppState>) -> Result<Vec<LayerInfo>, IpcError> {
    Ok(state.app_doc.layers())
}

#[tauri::command]
pub fn get_frames(state: State<AppState>) -> Result<Vec<FrameInfo>, IpcError> {
    Ok(state.app_doc.frames())
}

#[tauri::command]
pub fn get_palette(state: State<AppState>) -> Result<PaletteInfo, IpcError> {
    Ok(state.app_doc.palette())
}
