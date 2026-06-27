//! Auto-save, crash recovery, and panic rollback.
//!
//! # Auto-save
//! A periodic tokio task writes the document to a well-known recovery slot
//! (`<app_data>/recovery.drawkov`) using an atomic temp→rename pattern.
//!
//! # Crash recovery
//! On startup the app checks for the recovery slot; if it exists a
//! `recovery-available` event is emitted to the frontend.
//!
//! # Panic rollback (CMD_PANIC)
//! Revokes the offending MCP client's consent (synchronous, <1 ms),
//! rolls back all of that client's patches via `CoreSink::rollback_actor`
//! (deterministic, synchronous), and writes an `AuditKind::Panic` entry.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tauri::State;

use arc_swap::ArcSwap;
use drawkov_core::RollbackMode;
use drawkov_format_native::write_drawkov;
use drawkov_model::{Actor, AuditEntry, AuditKind, AuditSink, DocRead};

use crate::error::IpcError;
use crate::state::{AppState, EngineHandles};

// ─── Auto-save ────────────────────────────────────────────────────────────────

/// Spawn the periodic auto-save task.
///
/// Takes only the engine handle and recovery path — no circular Arc<AppState>
/// dependency.  Returns an `AbortHandle`; the caller may discard it if it does
/// not need to stop the task (the tokio runtime cleans up on exit).
pub fn spawn_autosave(
    engine_handles: Arc<ArcSwap<EngineHandles>>,
    recovery_path: PathBuf,
    interval_secs: u32,
) -> tokio::task::AbortHandle {
    let task = tokio::spawn(async move {
        if interval_secs == 0 {
            return;
        }
        let interval = Duration::from_secs(interval_secs as u64);
        loop {
            tokio::time::sleep(interval).await;
            write_recovery(&engine_handles, &recovery_path);
        }
    });
    task.abort_handle()
}

/// Write one recovery snapshot (atomic temp→rename).
pub fn write_recovery(handles: &ArcSwap<EngineHandles>, path: &Path) {
    let snap = handles.load().engine.snapshot();
    let tmp = path.with_extension("drawkov.tmp");
    if let Err(e) = write_drawkov(&tmp, snap.document()) {
        eprintln!("[autosave] write failed: {e}");
        return;
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        eprintln!("[autosave] rename failed: {e}");
    }
}

/// Return `true` if an unclean recovery slot exists.
pub fn has_recovery_slot(path: &Path) -> bool {
    path.exists()
}

/// Delete the recovery slot on clean exit / explicit save.
pub fn clear_recovery_slot(path: &Path) {
    let _ = std::fs::remove_file(path);
}

// ─── Panic rollback ───────────────────────────────────────────────────────────

/// `CMD_PANIC` handler: revoke client, roll back patches, audit.
///
/// Steps (all synchronous, total latency <1 s):
/// 1. Revoke MCP client consent (immediate).
/// 2. Roll back all of the client's patches (`RollbackMode::Aggressive`).
/// 3. Append an `AuditKind::Panic` entry.
#[tauri::command]
pub fn panic(state: State<AppState>, client_id: String) -> Result<(), IpcError> {
    // 1. Revoke consent — any concurrent MCP request that checks consent after
    //    this returns will be denied, meeting the <1 s requirement.
    state.consent.revoke(&client_id);

    // 2. Rollback — synchronous; blocks until the applier thread confirms.
    state
        .engine_handles
        .load()
        .sink
        .rollback_actor(Actor::Ai(client_id.clone()), RollbackMode::Aggressive);

    // 3. Audit.
    state.db.record(AuditEntry {
        client_id: client_id.clone(),
        kind: AuditKind::Panic,
        tool_name: Some("panic_rollback".into()),
        params: serde_json::json!({ "mode": "aggressive" }),
        ts: chrono::Utc::now(),
        reverted: true,
    });

    Ok(())
}
