//! Governance IPC commands: consent, audit, settings, privacy.
//!
//! These commands form the human-operator control plane over the MCP layer.

use tauri::{AppHandle, Emitter, State};

use drawkov_model::{ipc::EVT_CONSENT_REQUEST, AuditEntry, AuditKind, Settings};
use drawkov_persistence::AuditFilter;
use drawkov_security::Mode;

use crate::error::IpcError;
use crate::state::AppState;

// ─── Consent ─────────────────────────────────────────────────────────────────

/// Grant RO or RW consent to `client_id`.
///
/// Calling with `mode = "rw"` also covers the RO→RW escalation path.
#[tauri::command]
pub fn consent_grant(
    state: State<AppState>,
    client_id: String,
    mode: Mode,
) -> Result<(), IpcError> {
    state.consent.grant(&client_id, mode);

    // Record consent decision in the audit log.
    state
        .db
        .audit_insert(
            &AuditEntry {
                client_id: client_id.clone(),
                kind: AuditKind::Consent,
                tool_name: Some("grant".into()),
                params: serde_json::json!({ "mode": mode }),
                ts: chrono::Utc::now(),
                reverted: false,
            },
            None,
        )
        .map_err(|e| IpcError::from(format!("audit: {e}")))
}

/// Blacklist `client_id`: block all access (overrides the default-allow policy).
#[tauri::command]
pub fn consent_deny(state: State<AppState>, client_id: String) -> Result<(), IpcError> {
    state.consent.deny(&client_id);

    state
        .db
        .audit_insert(
            &AuditEntry {
                client_id: client_id.clone(),
                kind: AuditKind::Consent,
                tool_name: Some("deny".into()),
                params: serde_json::json!({}),
                ts: chrono::Utc::now(),
                reverted: false,
            },
            None,
        )
        .map_err(|e| IpcError::from(format!("audit: {e}")))
}

/// Reset `client_id` to the default-allow policy (lifts a blacklist / RO override).
#[tauri::command]
pub fn consent_revoke(state: State<AppState>, client_id: String) -> Result<(), IpcError> {
    state.consent.revoke(&client_id);

    state
        .db
        .audit_insert(
            &AuditEntry {
                client_id: client_id.clone(),
                kind: AuditKind::Consent,
                tool_name: Some("revoke".into()),
                params: serde_json::json!({}),
                ts: chrono::Utc::now(),
                reverted: false,
            },
            None,
        )
        .map_err(|e| IpcError::from(format!("audit: {e}")))
}

/// Escalate an existing RO consent to RW.
#[tauri::command]
pub fn consent_escalate(state: State<AppState>, client_id: String) -> Result<(), IpcError> {
    state.consent.grant(&client_id, Mode::Rw);

    state
        .db
        .audit_insert(
            &AuditEntry {
                client_id: client_id.clone(),
                kind: AuditKind::Consent,
                tool_name: Some("escalate_rw".into()),
                params: serde_json::json!({}),
                ts: chrono::Utc::now(),
                reverted: false,
            },
            None,
        )
        .map_err(|e| IpcError::from(format!("audit: {e}")))
}

// ─── Audit ────────────────────────────────────────────────────────────────────

/// Query the audit log.
///
/// All filter fields are optional; omit to return the most recent 500 entries.
#[tauri::command]
pub fn audit_query(
    state: State<AppState>,
    client_id: Option<String>,
    kind: Option<AuditKind>,
    since: Option<chrono::DateTime<chrono::Utc>>,
    until: Option<chrono::DateTime<chrono::Utc>>,
    limit: Option<usize>,
) -> Result<Vec<serde_json::Value>, IpcError> {
    let filter = AuditFilter {
        client_id,
        kind,
        since,
        until,
        limit: Some(limit.unwrap_or(500)),
    };

    let records = state
        .db
        .audit_query(filter)
        .map_err(|e| IpcError::from(format!("audit_query: {e}")))?;

    Ok(records
        .into_iter()
        .map(|r| {
            serde_json::json!({
                "id": r.id,
                "document_ref": r.document_ref,
                "client_id": r.entry.client_id,
                "kind": r.entry.kind,
                "tool_name": r.entry.tool_name,
                "params": r.entry.params,
                "ts": r.entry.ts.to_rfc3339(),
                "reverted": r.entry.reverted,
            })
        })
        .collect())
}

// ─── Settings ────────────────────────────────────────────────────────────────

/// Return the current application settings.
#[tauri::command]
pub fn settings_get(state: State<AppState>) -> Result<Settings, IpcError> {
    Ok(state.settings.read().clone())
}

/// Persist new settings to the database and update the in-memory copy.
///
/// Changes that require a restart (e.g. port_mode) take effect on the next launch.
#[tauri::command]
pub fn settings_set(state: State<AppState>, settings: Settings) -> Result<(), IpcError> {
    state
        .db
        .settings_store(&settings)
        .map_err(|e| IpcError::from(format!("settings_store: {e}")))?;
    *state.settings.write() = settings;
    Ok(())
}

// ─── Privacy notice ───────────────────────────────────────────────────────────

/// Acknowledge the privacy notice.  Must be called before enabling the MCP server.
#[tauri::command]
pub fn ack_privacy_notice(state: State<AppState>) -> Result<(), IpcError> {
    let mut settings = state.settings.write();
    settings.privacy_acked = true;
    state
        .db
        .settings_store(&*settings)
        .map_err(|e| IpcError::from(format!("ack_privacy: {e}")))
}

// ─── Consent-request emitter ─────────────────────────────────────────────────

/// Emit `EVT_CONSENT_REQUEST` to the frontend so the user can grant/deny access
/// to an unconsented MCP client.
///
/// Called by the MCP server initialization path when a new client connects
/// without prior consent.
pub fn emit_consent_request(app: &AppHandle, client_id: &str, client_name: &str) {
    let _ = app.emit(
        EVT_CONSENT_REQUEST,
        serde_json::json!({
            "client_id": client_id,
            "client_name": client_name,
        }),
    );
}
