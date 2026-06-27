//! Drawkov application library entry point.
//!
//! Phase 4: registers all IPC commands, bootstraps the engine + DB,
//! wires the update-watcher task, checks for crash recovery, and launches
//! the Tauri window.

pub mod error;
pub mod event_watcher;
pub mod ipc;
pub mod lifecycle;
pub mod mcp_server;
pub mod state;

use std::sync::Arc;

use tauri::{Emitter, Manager};

use drawkov_persistence::Db;

use crate::event_watcher::spawn_update_watcher;
use crate::ipc::{
    anim::{
        add_frame, add_frame_tag, delete_frame, duplicate_frame, link_cel, reorder_frame,
        set_active_frame, set_frame_duration, set_onion_skin,
    },
    doc_lifecycle::{
        close_document, export_image, export_palette, import_palette, import_png, new_document,
        open_document, recent_list, save_document, save_document_as,
    },
    draw::{
        clear_layer, copy, delete_selection, draw_curve, draw_ellipse, draw_line, draw_pixel,
        draw_rect, erase, fill_bucket, move_selection, paste, select_region, set_pixels,
    },
    governance::{
        ack_privacy_notice, audit_query, consent_deny, consent_escalate, consent_grant,
        consent_revoke, settings_get, settings_set,
    },
    history::{redo, undo},
    layers::{
        delete_layer, duplicate_layer, merge_layer, new_layer, rename_layer, reorder_layer,
        set_active_layer, set_blend_mode, set_layer_group, set_layer_locked, set_layer_opacity,
        set_layer_visible,
    },
    macros::{delete_macro, list_macros, play_macro, record_macro, save_macro},
    palette::{remap_palette, set_color_index, set_palette},
    reads::{get_canvas_info, get_frames, get_layers, get_palette, get_pixels},
};
use crate::lifecycle::{has_recovery_slot, spawn_autosave};
use crate::mcp_server::{get_server_status, mcp_set_enabled};
use crate::state::init_app_state;

/// Launch the Tauri application.
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            // ── Resolve paths ──────────────────────────────────────────────
            let app_data = app
                .path()
                .app_data_dir()
                .expect("platform app-data directory must be available");
            std::fs::create_dir_all(&app_data)?;

            let db_path = app_data.join("drawkov.db");
            let recovery_path = app_data.join("recovery.drawkov");

            // ── Open database ──────────────────────────────────────────────
            let db = Arc::new(Db::open(&db_path)?);

            // ── Load settings ──────────────────────────────────────────────
            let settings = db.settings_load().unwrap_or_default();
            let autosave_interval = settings.autosave_interval_secs;

            // ── Build shared state ─────────────────────────────────────────
            let (app_state, updates) =
                init_app_state(Arc::clone(&db), settings, recovery_path.clone());

            // ── Crash-recovery check ───────────────────────────────────────
            if has_recovery_slot(&recovery_path) {
                let _ = app.emit(
                    "recovery-available",
                    serde_json::json!({ "path": recovery_path.to_string_lossy() }),
                );
            }

            // ── Start update watcher ───────────────────────────────────────
            let watcher_abort = spawn_update_watcher(app.handle().clone(), updates);
            *app_state.update_watcher.lock() = Some(watcher_abort);

            // ── Start auto-save task ───────────────────────────────────────
            spawn_autosave(
                Arc::clone(&app_state.engine_handles),
                recovery_path.clone(),
                autosave_interval,
            );

            // ── Register managed state ─────────────────────────────────────
            app.manage(app_state);

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // ── Draw / Edit ────────────────────────────────────────────────
            draw_pixel,
            set_pixels,
            erase,
            clear_layer,
            draw_line,
            draw_rect,
            draw_ellipse,
            draw_curve,
            fill_bucket,
            select_region,
            move_selection,
            copy,
            paste,
            delete_selection,
            // ── Layers ────────────────────────────────────────────────────
            new_layer,
            delete_layer,
            rename_layer,
            reorder_layer,
            set_active_layer,
            set_layer_opacity,
            set_blend_mode,
            merge_layer,
            set_layer_visible,
            set_layer_locked,
            duplicate_layer,
            set_layer_group,
            // ── Palette ───────────────────────────────────────────────────
            set_palette,
            set_color_index,
            remap_palette,
            // ── Animation ─────────────────────────────────────────────────
            add_frame,
            delete_frame,
            duplicate_frame,
            set_active_frame,
            set_frame_duration,
            set_onion_skin,
            add_frame_tag,
            link_cel,
            reorder_frame,
            // ── History ───────────────────────────────────────────────────
            undo,
            redo,
            // ── Reads ─────────────────────────────────────────────────────
            get_canvas_info,
            get_pixels,
            get_layers,
            get_frames,
            get_palette,
            // ── Document lifecycle ─────────────────────────────────────────
            new_document,
            open_document,
            save_document,
            save_document_as,
            close_document,
            recent_list,
            import_png,
            export_image,
            import_palette,
            export_palette,
            // ── Macros ────────────────────────────────────────────────────
            record_macro,
            save_macro,
            play_macro,
            list_macros,
            delete_macro,
            // ── MCP / Governance ──────────────────────────────────────────
            mcp_set_enabled,
            get_server_status,
            consent_grant,
            consent_deny,
            consent_revoke,
            consent_escalate,
            audit_query,
            settings_get,
            settings_set,
            ack_privacy_notice,
            lifecycle::panic,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Drawkov application");
}

// ── Re-exports for integration tests ─────────────────────────────────────────

pub use state::AppState;
