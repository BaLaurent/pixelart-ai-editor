//! Draw / edit IPC commands.

use tauri::State;

use drawkov_model::{Actor, Color, Command, CommandSink, Coord, Receipt};

use crate::error::IpcError;
use crate::state::AppState;

#[tauri::command]
pub fn draw_pixel(
    state: State<AppState>,
    layer: Option<usize>,
    at: Coord,
    color: Color,
) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(Actor::Human, Command::DrawPixel { layer, at, color }, None)
        .map_err(Into::into)
}

#[tauri::command]
pub fn set_pixels(
    state: State<AppState>,
    layer: Option<usize>,
    pixels: Vec<drawkov_model::PixelEntry>,
) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(Actor::Human, Command::SetPixels { layer, pixels }, None)
        .map_err(Into::into)
}

#[tauri::command]
pub fn erase(state: State<AppState>, layer: Option<usize>, at: Coord) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(Actor::Human, Command::Erase { layer, at }, None)
        .map_err(Into::into)
}

#[tauri::command]
pub fn clear_layer(state: State<AppState>, layer: usize) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(Actor::Human, Command::ClearLayer { layer }, None)
        .map_err(Into::into)
}

#[tauri::command]
pub fn draw_line(
    state: State<AppState>,
    layer: Option<usize>,
    from: Coord,
    to: Coord,
    color: Color,
) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(
            Actor::Human,
            Command::DrawLine {
                layer,
                from,
                to,
                color,
            },
            None,
        )
        .map_err(Into::into)
}

#[tauri::command]
pub fn draw_rect(
    state: State<AppState>,
    layer: Option<usize>,
    from: Coord,
    to: Coord,
    color: Color,
    filled: bool,
) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(
            Actor::Human,
            Command::DrawRect {
                layer,
                from,
                to,
                color,
                filled,
            },
            None,
        )
        .map_err(Into::into)
}

#[tauri::command]
pub fn draw_ellipse(
    state: State<AppState>,
    layer: Option<usize>,
    center: Coord,
    rx: u32,
    ry: u32,
    color: Color,
    filled: bool,
) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(
            Actor::Human,
            Command::DrawEllipse {
                layer,
                center,
                rx,
                ry,
                color,
                filled,
            },
            None,
        )
        .map_err(Into::into)
}

#[tauri::command]
pub fn draw_curve(
    state: State<AppState>,
    layer: Option<usize>,
    points: Vec<Coord>,
    color: Color,
) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(
            Actor::Human,
            Command::DrawCurve {
                layer,
                points,
                color,
            },
            None,
        )
        .map_err(Into::into)
}

#[tauri::command]
pub fn fill_bucket(
    state: State<AppState>,
    layer: Option<usize>,
    at: Coord,
    color: Color,
) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(Actor::Human, Command::FillBucket { layer, at, color }, None)
        .map_err(Into::into)
}

#[tauri::command]
pub fn select_region(
    state: State<AppState>,
    layer: Option<usize>,
    from: Coord,
    to: Coord,
) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(
            Actor::Human,
            Command::SelectRegion { layer, from, to },
            None,
        )
        .map_err(Into::into)
}

#[tauri::command]
pub fn move_selection(state: State<AppState>, dx: i32, dy: i32) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(Actor::Human, Command::MoveSelection { dx, dy }, None)
        .map_err(Into::into)
}

#[tauri::command]
pub fn copy(state: State<AppState>) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(Actor::Human, Command::Copy, None)
        .map_err(Into::into)
}

#[tauri::command]
pub fn paste(
    state: State<AppState>,
    at: Option<Coord>,
    layer: Option<usize>,
) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(Actor::Human, Command::Paste { at, layer }, None)
        .map_err(Into::into)
}

#[tauri::command]
pub fn delete_selection(state: State<AppState>) -> Result<Receipt, IpcError> {
    state
        .app_sink
        .submit(Actor::Human, Command::DeleteSelection, None)
        .map_err(Into::into)
}
