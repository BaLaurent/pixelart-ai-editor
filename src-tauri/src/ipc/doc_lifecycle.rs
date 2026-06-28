//! Document lifecycle IPC commands:
//! new, open, save, save-as, close, recent list, import/export.

use std::path::PathBuf;

use tauri::{AppHandle, State};

use drawkov_core::{create_initial_document, start_engine, start_engine_blank};
use drawkov_format_native::{
    export_gif as format_export_gif, export_png as format_export_png,
    export_spritesheet as format_export_spritesheet,
    import_image_layer_buffer as format_import_image_layer_buffer, import_png as format_import_png,
    read_ase,
    read_drawkov, read_gpl, read_pal, read_png_palette, write_ase, write_drawkov, write_gpl,
    write_pal, write_png_palette,
};
use drawkov_model::{Actor, ColorMode, Command, CommandSink, DocInfo, DocRead, Palette, Receipt};
use drawkov_persistence::RecentProject;

use crate::error::IpcError;
use crate::event_watcher::spawn_update_watcher;
use crate::state::{swap_engine_handles, AppState};

// ─── Sub-types ────────────────────────────────────────────────────────────────

/// Format selector for `export_image`.
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Png,
    Gif,
    Spritesheet,
    Ora,
    Aseprite,
}

/// Format selector for `export_palette`.
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaletteFormat {
    Pal,
    Gpl,
    Ase,
    Png,
}

// ─── Internal helper ─────────────────────────────────────────────────────────

/// Abort the old update-watcher task, atomically swap the engine handles,
/// and spawn a fresh watcher for the new engine's update receiver.
fn do_swap_engine(
    state: &AppState,
    app: &AppHandle,
    engine: drawkov_core::Engine,
    sink: drawkov_core::CoreSink,
    updates: std::sync::mpsc::Receiver<drawkov_core::UpdateNotification>,
) {
    let old = state.update_watcher.lock().take();
    if let Some(h) = old {
        h.abort();
    }

    swap_engine_handles(state, engine, sink);

    let abort = spawn_update_watcher(app.clone(), updates);
    *state.update_watcher.lock() = Some(abort);
}

// ─── Commands ─────────────────────────────────────────────────────────────────

/// Create a new blank document (replaces the current one immediately).
#[tauri::command]
pub fn new_document(
    state: State<AppState>,
    app: AppHandle,
    width: u32,
    height: u32,
    mode: ColorMode,
    palette: Option<Palette>,
) -> Result<DocInfo, IpcError> {
    let limit = state.settings.read().history_limit;
    let doc = create_initial_document(width, height, mode, palette);
    let (engine, sink, updates) = start_engine(doc, limit);
    let info = engine.snapshot().info();
    do_swap_engine(&state, &app, engine, sink, updates);
    *state.current_path.write() = None;
    Ok(info)
}

/// Open a document from disk (`.drawkov`, `.ora`, `.aseprite`).
#[tauri::command]
pub fn open_document(
    state: State<AppState>,
    app: AppHandle,
    path: String,
) -> Result<DocInfo, IpcError> {
    let p = PathBuf::from(&path);
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    let doc = match ext.as_str() {
        "drawkov" => read_drawkov(&p).map_err(|e| IpcError::from(format!("open failed: {e}")))?,

        "ora" => {
            let bytes =
                std::fs::read(&p).map_err(|e| IpcError::from(format!("read ORA failed: {e}")))?;
            let mut cur = std::io::Cursor::new(bytes);
            drawkov_format_interop::ora::read_ora(&mut cur)
                .map_err(|e| IpcError::from(format!("parse ORA failed: {e}")))?
        }

        "aseprite" | "ase" => {
            let bytes =
                std::fs::read(&p).map_err(|e| IpcError::from(format!("read ASE failed: {e}")))?;
            let mut cur = std::io::Cursor::new(bytes);
            drawkov_format_interop::aseprite::read_aseprite(&mut cur)
                .map_err(|e| IpcError::from(format!("parse ASE failed: {e}")))?
        }

        _ => return Err(IpcError::from(format!("unsupported format: .{ext}"))),
    };

    let limit = state.settings.read().history_limit;
    let (engine, sink, updates) = start_engine(doc, limit);
    let info = engine.snapshot().info();
    do_swap_engine(&state, &app, engine, sink, updates);
    *state.current_path.write() = Some(p.clone());

    let name = p
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("untitled")
        .to_owned();
    let _ = state.db.recent_push(RecentProject {
        path: path.clone(),
        name,
        opened_at: chrono::Utc::now(),
    });

    Ok(info)
}

/// Save the current document to its last-used path.
///
/// Returns an error if no path is set; call `save_document_as` for the first save.
#[tauri::command]
pub fn save_document(state: State<AppState>) -> Result<(), IpcError> {
    let path = state
        .current_path
        .read()
        .clone()
        .ok_or_else(|| IpcError::from("no path set; use save_document_as"))?;
    let snap = state.engine_handles.load().engine.snapshot();
    write_drawkov(&path, snap.document()).map_err(|e| IpcError::from(format!("save failed: {e}")))
}

/// Save the current document to a new path and update the stored path.
#[tauri::command]
pub fn save_document_as(state: State<AppState>, path: String) -> Result<(), IpcError> {
    let p = PathBuf::from(&path);
    let snap = state.engine_handles.load().engine.snapshot();
    write_drawkov(&p, snap.document())
        .map_err(|e| IpcError::from(format!("save-as failed: {e}")))?;
    *state.current_path.write() = Some(p.clone());

    let name = p
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("untitled")
        .to_owned();
    let _ = state.db.recent_push(RecentProject {
        path,
        name,
        opened_at: chrono::Utc::now(),
    });
    Ok(())
}

/// Close the current document (reset to a 64×64 blank canvas).
///
/// The caller must confirm unsaved-changes before invoking this.
#[tauri::command]
pub fn close_document(state: State<AppState>, app: AppHandle) -> Result<DocInfo, IpcError> {
    let limit = state.settings.read().history_limit;
    let (engine, sink, updates) = start_engine_blank(64, 64, ColorMode::Rgba, None, limit);
    let info = engine.snapshot().info();
    do_swap_engine(&state, &app, engine, sink, updates);
    *state.current_path.write() = None;
    Ok(info)
}

/// Return the recent-projects list, most-recently-opened first.
#[tauri::command]
pub fn recent_list(state: State<AppState>) -> Result<Vec<serde_json::Value>, IpcError> {
    let rows = state
        .db
        .recent_list()
        .map_err(|e| IpcError::from(format!("recent_list: {e}")))?;
    Ok(rows
        .into_iter()
        .map(|r| {
            serde_json::json!({
                "path": r.path,
                "name": r.name,
                "opened_at": r.opened_at.to_rfc3339(),
            })
        })
        .collect())
}

/// Import a PNG file as a new document (replaces current).
#[tauri::command]
pub fn import_png(
    state: State<AppState>,
    app: AppHandle,
    path: String,
) -> Result<DocInfo, IpcError> {
    let p = PathBuf::from(&path);
    let doc = format_import_png(&p).map_err(|e| IpcError::from(format!("import_png: {e}")))?;
    let limit = state.settings.read().history_limit;
    let (engine, sink, updates) = start_engine(doc, limit);
    let info = engine.snapshot().info();
    do_swap_engine(&state, &app, engine, sink, updates);
    *state.current_path.write() = None;
    Ok(info)
}

/// Import an image file as a new layer in the current document.
///
/// Supports any raster format the `image` crate can decode (`.png`, `.jpg`,
/// `.jpeg`, `.bmp`, `.gif`, `.webp`, …). The image is fitted to the canvas
/// (downscaled to fit, centred, clipped), converted to the document's colour
/// mode, and placed on a new top layer. Undoable as a single step.
#[tauri::command]
pub fn import_image_layer(state: State<AppState>, path: String) -> Result<Receipt, IpcError> {
    let p = PathBuf::from(&path);
    let buffer = {
        let handles = state.engine_handles.load();
        let snap = handles.engine.snapshot();
        let doc = snap.document();
        format_import_image_layer_buffer(
            &p,
            doc.width,
            doc.height,
            doc.color_mode,
            &doc.palette.colors,
        )
        .map_err(|e| IpcError::from(format!("import_image_layer: {e}")))?
    };
    let name = p.file_stem().and_then(|s| s.to_str()).map(|s| s.to_owned());
    let cmd = Command::ImportLayer {
        name,
        above: None,
        frame: None,
        buffer,
    };
    state
        .app_sink
        .submit(Actor::Human, cmd, None)
        .map_err(Into::into)
}

/// Export the current document to a file.
///
/// For `"png"`: `frame` selects the frame index (default 0), `scale` sets pixel scale (default 1).
#[tauri::command]
pub fn export_image(
    state: State<AppState>,
    path: String,
    format: ExportFormat,
    frame: Option<usize>,
    scale: Option<u32>,
) -> Result<(), IpcError> {
    let p = PathBuf::from(&path);
    let snap = state.engine_handles.load().engine.snapshot();

    match format {
        ExportFormat::Png => {
            let fi = frame.unwrap_or(0);
            let sc = scale.unwrap_or(1).max(1);
            format_export_png(&p, &snap, fi, sc)
                .map_err(|e| IpcError::from(format!("export_png: {e}")))?;
        }
        ExportFormat::Gif => {
            format_export_gif(&p, &snap).map_err(|e| IpcError::from(format!("export_gif: {e}")))?;
        }
        ExportFormat::Spritesheet => {
            format_export_spritesheet(&p, &snap)
                .map_err(|e| IpcError::from(format!("export_spritesheet: {e}")))?;
        }
        ExportFormat::Ora => {
            let file = std::fs::File::create(&p)
                .map_err(|e| IpcError::from(format!("create file: {e}")))?;
            drawkov_format_interop::ora::write_ora(snap.document(), std::io::BufWriter::new(file))
                .map_err(|e| IpcError::from(format!("export ORA: {e}")))?;
        }
        ExportFormat::Aseprite => {
            let file = std::fs::File::create(&p)
                .map_err(|e| IpcError::from(format!("create file: {e}")))?;
            drawkov_format_interop::aseprite::write_aseprite(
                snap.document(),
                std::io::BufWriter::new(file),
            )
            .map_err(|e| IpcError::from(format!("export ASE: {e}")))?;
        }
    }

    Ok(())
}

/// Import a palette from a `.pal`, `.gpl`, `.ase`, or `.png` file.
#[tauri::command]
pub fn import_palette(state: State<AppState>, path: String) -> Result<(), IpcError> {
    use drawkov_model::{Actor, Command};
    let p = PathBuf::from(&path);
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    let colors: Vec<[u8; 4]> = match ext.as_str() {
        "pal" => read_pal(&p).map_err(|e| IpcError::from(format!("read_pal: {e}")))?,
        "gpl" => read_gpl(&p).map_err(|e| IpcError::from(format!("read_gpl: {e}")))?,
        "ase" => read_ase(&p).map_err(|e| IpcError::from(format!("read_ase: {e}")))?,
        "png" => read_png_palette(&p).map_err(|e| IpcError::from(format!("read_png_pal: {e}")))?,
        _ => {
            return Err(IpcError::from(format!(
                "unsupported palette format: .{ext}"
            )))
        }
    };

    let palette = build_palette_from_colors(colors, &state);
    state
        .app_sink
        .submit(Actor::Human, Command::SetPalette { palette }, None)
        .map_err(Into::into)
        .map(|_| ())
}

/// Export the current document palette to a file.
#[tauri::command]
pub fn export_palette(
    state: State<AppState>,
    path: String,
    format: PaletteFormat,
) -> Result<(), IpcError> {
    use drawkov_model::DocRead;
    let p = PathBuf::from(&path);
    let pal_info = state.app_doc.palette();
    let colors = pal_info.colors.clone();

    match format {
        PaletteFormat::Pal => {
            write_pal(&p, &colors).map_err(|e| IpcError::from(format!("write_pal: {e}")))?
        }
        PaletteFormat::Gpl => write_gpl(&p, &pal_info.name, &colors)
            .map_err(|e| IpcError::from(format!("write_gpl: {e}")))?,
        PaletteFormat::Ase => {
            write_ase(&p, &colors).map_err(|e| IpcError::from(format!("write_ase: {e}")))?
        }
        PaletteFormat::Png => write_png_palette(&p, &colors)
            .map_err(|e| IpcError::from(format!("write_png_pal: {e}")))?,
    }

    Ok(())
}

// ─── Helpers ─────────────────────────────────────────────────────────────────

/// Build a `Palette` from raw RGBA quad colors, preserving the existing
/// palette's metadata (id, name, indexed flag).
fn build_palette_from_colors(colors: Vec<[u8; 4]>, state: &AppState) -> Palette {
    use drawkov_model::DocRead;
    let current = state.app_doc.palette();
    let id = uuid::Uuid::parse_str(&current.id).unwrap_or_else(|_| uuid::Uuid::new_v4());
    Palette {
        id,
        name: current.name,
        indexed: current.indexed,
        colors,
    }
}
