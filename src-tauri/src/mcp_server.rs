//! MCP server task: enable / disable the local HTTP MCP endpoint.
//!
//! On `CMD_MCP_SET_ENABLED` with `enabled = true`:
//! 1. Generate a fresh bearer token.
//! 2. Bind `127.0.0.1:<port>` (random or fixed per settings).
//! 3. Construct `DrawkovMcp` with injected shared state (no FS dependency).
//! 4. Build the axum `Router` via `build_service`.
//! 5. Spawn `axum::serve` on the Tauri tokio runtime.
//!
//! On `CMD_MCP_SET_ENABLED` with `enabled = false`:
//! 1. Abort the running task → port is released.
//! 2. Clear the `McpServerHandle` from `AppState`.
//!
//! `CMD_GET_SERVER_STATUS` returns port + token so the frontend can display the
//! connection info once.

use std::net::TcpListener;
use std::sync::Arc;

use tauri::State;

use drawkov_mcp::{build_service, DrawkovMcp, McpConfig};
use drawkov_model::settings::PortMode;
use drawkov_security::generate_token;

use crate::error::IpcError;
use crate::state::{AppState, McpServerHandle};

// ─── Payload types ────────────────────────────────────────────────────────────

#[derive(Debug, serde::Serialize)]
pub struct ServerStatus {
    pub enabled: bool,
    pub port: Option<u16>,
    pub url: Option<String>,
    /// Bearer token; only present when the server just started (nil thereafter).
    pub token: Option<String>,
}

// ─── Commands ─────────────────────────────────────────────────────────────────

/// Enable or disable the local MCP HTTP server.
///
/// Enabling when already enabled is a no-op (returns the current status).
/// Disabling when already disabled is a no-op.
#[tauri::command]
pub fn mcp_set_enabled(state: State<AppState>, enabled: bool) -> Result<ServerStatus, IpcError> {
    if enabled {
        start_mcp_server(&state)
    } else {
        stop_mcp_server(&state);
        Ok(ServerStatus {
            enabled: false,
            port: None,
            url: None,
            token: None,
        })
    }
}

/// Return the current MCP server status (port, URL; token always None after startup).
#[tauri::command]
pub fn get_server_status(state: State<AppState>) -> Result<ServerStatus, IpcError> {
    let guard = state.mcp_state.lock();
    match guard.as_ref() {
        None => Ok(ServerStatus {
            enabled: false,
            port: None,
            url: None,
            token: None,
        }),
        Some(h) => Ok(ServerStatus {
            enabled: true,
            port: Some(h.port),
            url: Some(format!("http://127.0.0.1:{}/mcp", h.port)),
            token: None, // not re-exposed after the initial enable
        }),
    }
}

// ─── Internals ────────────────────────────────────────────────────────────────

fn start_mcp_server(state: &AppState) -> Result<ServerStatus, IpcError> {
    let mut guard = state.mcp_state.lock();

    // Already running?  Return current status.
    if let Some(h) = guard.as_ref() {
        return Ok(ServerStatus {
            enabled: true,
            port: Some(h.port),
            url: Some(format!("http://127.0.0.1:{}/mcp", h.port)),
            token: None,
        });
    }

    // Determine port.
    let settings = state.settings.read().clone();
    let bind_addr = match settings.port_mode {
        PortMode::Fixed(p) => format!("127.0.0.1:{p}"),
        PortMode::Random => "127.0.0.1:0".to_owned(),
    };

    // Bind listener now to get the OS-assigned port.
    let listener =
        TcpListener::bind(&bind_addr).map_err(|e| IpcError::from(format!("bind failed: {e}")))?;
    let port = listener
        .local_addr()
        .map_err(|e| IpcError::from(format!("local_addr: {e}")))?
        .port();
    let listener = tokio::net::TcpListener::from_std(listener)
        .map_err(|e| IpcError::from(format!("tokio listener: {e}")))?;

    // Fresh token for this server session.
    let token = generate_token().map_err(|e| IpcError::from(format!("token gen: {e}")))?;
    let token_encoded = token.encoded().to_owned();
    let token_arc = Arc::new(parking_lot::RwLock::new(token));

    // Build the MCP state with injected shared handles (no FS dependency).
    let mcp = DrawkovMcp::new(
        Arc::clone(&state.app_sink) as Arc<dyn drawkov_model::CommandSink>,
        Arc::clone(&state.app_doc) as Arc<dyn drawkov_model::DocRead>,
        Arc::clone(&state.db) as Arc<dyn drawkov_model::AuditSink>,
        Arc::clone(&state.consent),
        Arc::clone(&state.rate),
        Arc::clone(&token_arc),
        settings,
    );

    let router = build_service(mcp, McpConfig { port });

    // Spawn on the Tauri tokio runtime; abort handle lets us close the port.
    let task = tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    let abort = task.abort_handle();

    *guard = Some(McpServerHandle {
        port,
        token_encoded: token_encoded.clone(),
        abort,
    });

    Ok(ServerStatus {
        enabled: true,
        port: Some(port),
        url: Some(format!("http://127.0.0.1:{port}/mcp")),
        token: Some(token_encoded),
    })
}

fn stop_mcp_server(state: &AppState) {
    let mut guard = state.mcp_state.lock();
    if let Some(h) = guard.take() {
        h.abort.abort();
    }
}
