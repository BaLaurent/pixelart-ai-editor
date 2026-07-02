//! Read-only IPC queries — no mutation, no Receipt.

use tauri::ipc::Response;
use tauri::State;

use drawkov_model::{
    Color, DocInfo, DocRead, FrameInfo, LayerInfo, PaletteInfo, SelectionMask, SelectionRead,
};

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

/// Read one layer×frame cel as a flat row-major RGBA byte buffer
/// (`docHeight * docWidth * 4` bytes).  `layer` is a layer index (defaults to
/// the active layer when `None`); the renderer composites layers itself, so it
/// needs each cel's raw pixels rather than the composited region `get_pixels`
/// returns.
#[tauri::command]
pub fn get_cel_pixels(
    state: State<AppState>,
    layer: Option<usize>,
    frame: usize,
) -> Result<Response, IpcError> {
    let doc = state.app_doc.document_owned();
    let layer_idx = layer.unwrap_or(doc.active_layer);
    Ok(Response::new(drawkov_core::get_cel_pixels_from_doc(
        &doc, layer_idx, frame,
    )))
}

/// Read a rectangular window of one layer×frame cel as raw RGBA8 bytes
/// (`w * h * 4`, row-major).  Backs the incremental dirty-rect commit path so a
/// committed edit refetches only the changed rect of the one changed cel.
#[tauri::command]
pub fn get_cel_pixels_rect(
    state: State<AppState>,
    layer: usize,
    frame: usize,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
) -> Result<Response, IpcError> {
    let doc = state.app_doc.document_owned();
    Ok(Response::new(drawkov_core::get_cel_pixels_rect_from_doc(
        &doc, layer, frame, x, y, w, h,
    )))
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

/// Read the full active-selection pixel mask, or `None` when nothing is selected.
///
/// Backs the FE selection reconciliation: after a backend-driven selection change
/// (MCP tool, undo/redo) the UI pulls the authoritative mask to refresh its
/// optimistic mirror. Gated by the `selection_epoch` carried in `doc-updated`.
#[tauri::command]
pub fn get_selection(state: State<AppState>) -> Result<Option<SelectionMask>, IpcError> {
    Ok(state.app_selection.selection_mask())
}
