//! MCP server task: enable / disable the local HTTP MCP endpoint.
//!
//! On `CMD_MCP_SET_ENABLED` with `enabled = true`:
//! 1. Reuse the stable, persisted bearer token shared via `AppState`.
//! 2. Bind `127.0.0.1:<port>` (random or fixed per settings).
//! 3. Construct `DrawkovMcp` with injected shared state (no FS dependency).
//! 4. Build the axum `Router` via `build_service`.
//! 5. Spawn `axum::serve` on the Tauri tokio runtime.
//!
//! On `CMD_MCP_SET_ENABLED` with `enabled = false`:
//! 1. Abort the running task → port is released.
//! 2. Clear the `McpServerHandle` from `AppState`.
//!
//! `CMD_GET_SERVER_STATUS` and `get_mcp_token` expose the stable bearer token so
//! the frontend can display and copy the client connection info at any time.

use std::net::TcpListener;
use std::sync::Arc;

use tauri::State;

use drawkov_mcp::{build_service, DrawkovMcp, McpConfig};
use drawkov_model::settings::PortMode;
use drawkov_security::{generate_token, is_valid_token, Token};

use crate::error::IpcError;
use crate::state::{AppState, McpServerHandle};

// ─── Payload types ────────────────────────────────────────────────────────────

#[derive(Debug, serde::Serialize)]
pub struct ServerStatus {
    pub enabled: bool,
    pub port: Option<u16>,
    pub url: Option<String>,
    /// Bearer token; populated whenever the server is running (stable across launches).
    pub token: Option<String>,
}

// ─── Commands ─────────────────────────────────────────────────────────────────

/// Enable or disable the local MCP HTTP server.
///
/// Enabling when already enabled is a no-op (returns the current status).
/// Disabling when already disabled is a no-op.
#[tauri::command]
pub fn mcp_set_enabled(state: State<AppState>, enabled: bool) -> Result<ServerStatus, IpcError> {
    let status = if enabled {
        start_mcp_server(&state)?
    } else {
        stop_mcp_server(&state);
        ServerStatus {
            enabled: false,
            port: None,
            url: None,
            token: None,
        }
    };
    // Remember the operator's choice so the server is restored (or stays off)
    // on the next launch instead of resetting to off every restart. Persisted
    // only after a successful start: a failed bind (`?` above) leaves the stored
    // flag untouched so the next launch does not retry a broken configuration.
    crate::state::store_mcp_enabled(&state.db, enabled);
    Ok(status)
}

/// Return the current MCP server status (port, URL, and the stable bearer token).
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
            token: Some(h.token_encoded.clone()),
        }),
    }
}

/// Return the active MCP bearer token.
///
/// The token is stable and persisted, so it is always available — even when the
/// server is stopped — letting the UI display and pre-fill it for client config.
#[tauri::command]
pub fn get_mcp_token(state: State<AppState>) -> Result<String, IpcError> {
    Ok(state.token.read().encoded().to_owned())
}

/// Set a user-defined bearer token.
///
/// The value is validated, persisted, and applied immediately: a running server
/// shares the same token handle, so the new token takes effect at once (and the
/// previous one stops verifying).
#[tauri::command]
pub fn set_mcp_token(state: State<AppState>, token: String) -> Result<(), IpcError> {
    let token = token.trim().to_owned();
    if !is_valid_token(&token) {
        return Err(IpcError::from(
            "invalid token: use 16–256 visible ASCII characters with no spaces".to_owned(),
        ));
    }
    state
        .db
        .settings_set(crate::state::MCP_TOKEN_KEY, &token)
        .map_err(|e| IpcError::from(format!("token persist: {e}")))?;
    *state.token.write() = Token::from_string(token);
    Ok(())
}

/// Regenerate a fresh random bearer token, persist it, and return the new value.
///
/// Applies immediately to a running server.
#[tauri::command]
pub fn regenerate_mcp_token(state: State<AppState>) -> Result<String, IpcError> {
    let token = generate_token().map_err(|e| IpcError::from(format!("token gen: {e}")))?;
    let encoded = token.encoded().to_owned();
    state
        .db
        .settings_set(crate::state::MCP_TOKEN_KEY, &encoded)
        .map_err(|e| IpcError::from(format!("token persist: {e}")))?;
    *state.token.write() = token;
    Ok(encoded)
}

/// Re-enable the MCP server at startup when the operator left it running.
///
/// The desired state is persisted on every [`mcp_set_enabled`] toggle; this
/// restores it so the server survives an app restart instead of resetting to
/// off. Gated on the privacy acknowledgement (mirroring the manual enable path)
/// and best-effort: a bind failure is logged, never fatal to startup.
pub fn restore_mcp_server(state: &AppState) {
    if !crate::state::load_mcp_enabled(&state.db) {
        return;
    }
    if !state.settings.read().privacy_acked {
        return;
    }
    if let Err(e) = start_mcp_server(state) {
        eprintln!("mcp: failed to auto-start persisted server: {}", e.message);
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
            token: Some(h.token_encoded.clone()),
        });
    }

    // Determine port.
    let settings = state.settings.read().clone();
    let bind_addr = match settings.port_mode {
        PortMode::Fixed(p) => format!("127.0.0.1:{p}"),
        PortMode::Random => "127.0.0.1:0".to_owned(),
    };

    // Bind a non-blocking listener now to learn the OS-assigned port.
    let (listener, port) = bind_listener(&bind_addr)?;

    // Stable, persistent bearer token shared with the guard. Reusing the app-wide
    // token (instead of minting a fresh one per enable) keeps the operator's saved
    // client configuration valid across enable/disable cycles and app restarts.
    let token_encoded = state.token.read().encoded().to_owned();
    let token_arc = Arc::clone(&state.token);

    // Build the MCP state with injected shared handles (no FS dependency).
    let mcp = DrawkovMcp::new(
        Arc::clone(&state.app_sink) as Arc<dyn drawkov_model::CommandSink>,
        Arc::clone(&state.app_doc) as Arc<dyn drawkov_model::DocRead>,
        Arc::clone(&state.app_history) as Arc<dyn drawkov_model::HistoryRead>,
        Arc::clone(&state.app_selection) as Arc<dyn drawkov_model::SelectionRead>,
        Arc::clone(&state.db) as Arc<dyn drawkov_model::AuditSink>,
        Arc::clone(&state.consent),
        Arc::clone(&state.rate),
        Arc::clone(&token_arc),
    );

    let router = build_service(mcp, McpConfig { port });

    // Adopt the listener into Tauri's managed tokio runtime and serve there.
    // `mcp_set_enabled` is a synchronous command running on the GTK main thread
    // (no tokio runtime), so the std→tokio conversion (`from_std`, which
    // registers the fd with the reactor) and the serve loop MUST run via
    // `tauri::async_runtime::spawn`, never inline — calling them inline panics
    // "no reactor running" and, from the non-unwinding webkit callback, aborts.
    let task = tauri::async_runtime::spawn(async move {
        match tokio::net::TcpListener::from_std(listener) {
            Ok(listener) => {
                let _ = axum::serve(listener, router).await;
            }
            Err(e) => eprintln!("mcp: failed to adopt listener into runtime: {e}"),
        }
    });

    *guard = Some(McpServerHandle {
        port,
        token_encoded: token_encoded.clone(),
        abort: task,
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

/// Bind `bind_addr` and return the **std** listener (set non-blocking) plus the
/// OS-assigned port.
///
/// The std→tokio conversion is intentionally *not* done here: `from_std`
/// registers the fd with the tokio reactor and panics ("no reactor running")
/// when called outside a runtime — and the caller (`start_mcp_server`) runs on
/// the GTK main thread. The conversion is deferred onto the async runtime in
/// `start_mcp_server`. We still flip the socket to non-blocking, because
/// `from_std` requires a non-blocking fd (tokio#7172).
fn bind_listener(bind_addr: &str) -> Result<(TcpListener, u16), IpcError> {
    let listener =
        TcpListener::bind(bind_addr).map_err(|e| IpcError::from(format!("bind failed: {e}")))?;
    let port = listener
        .local_addr()
        .map_err(|e| IpcError::from(format!("local_addr: {e}")))?
        .port();
    listener
        .set_nonblocking(true)
        .map_err(|e| IpcError::from(format!("set_nonblocking: {e}")))?;
    Ok((listener, port))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The production abort: `mcp_set_enabled` is a *synchronous* Tauri command,
    /// so `start_mcp_server` runs on the GTK main thread with no tokio runtime.
    /// `bind_listener` must therefore do only std work — never touch the reactor.
    #[test]
    fn bind_listener_needs_no_runtime() {
        let (listener, port) =
            bind_listener("127.0.0.1:0").expect("bind must not require a runtime");
        assert_ne!(port, 0, "OS should assign a concrete port");
        assert_eq!(listener.local_addr().unwrap().port(), port);
    }

    /// The deferred std→tokio adoption (`from_std`, tokio#7172) must succeed when
    /// run on the async runtime, even though the listener was bound from a thread
    /// with no runtime — exactly the `start_mcp_server` flow.
    #[test]
    fn bound_listener_adopts_into_runtime_without_panicking() {
        let (listener, port) = bind_listener("127.0.0.1:0").expect("bind");
        let adopted = tauri::async_runtime::block_on(async move {
            let listener = tokio::net::TcpListener::from_std(listener)
                .expect("adopt std listener into the runtime");
            listener.local_addr().unwrap().port()
        });
        assert_eq!(adopted, port, "adopted listener keeps the bound port");
    }

    /// Restore must respect the persisted "disabled" state: a stored `false`
    /// (the default) leaves the server off on launch.
    #[test]
    fn restore_is_noop_when_disabled() {
        let state = test_state(false, true);
        restore_mcp_server(&state);
        assert!(
            state.mcp_state.lock().is_none(),
            "a disabled persisted flag must not start the server"
        );
    }

    /// Even with the flag enabled, restore refuses to auto-start without the
    /// privacy acknowledgement — mirroring the manual enable gate.
    #[test]
    fn restore_skips_without_privacy_ack() {
        let state = test_state(true, false);
        restore_mcp_server(&state);
        assert!(
            state.mcp_state.lock().is_none(),
            "must not auto-start without a privacy acknowledgement"
        );
    }

    /// The whole point: an enabled+acked persisted state brings the server back
    /// up at startup instead of resetting to off.
    #[test]
    fn restore_starts_server_when_enabled_and_acked() {
        let state = test_state(true, true);
        restore_mcp_server(&state);
        assert!(
            state.mcp_state.lock().is_some(),
            "a persisted-enabled server must be restored on launch"
        );
        // Release the bound port / spawned task.
        stop_mcp_server(&state);
    }

    fn test_state(enabled: bool, privacy_acked: bool) -> AppState {
        use crate::state::{init_app_state, store_mcp_enabled};
        use drawkov_persistence::Db;

        let db = Arc::new(Db::open(":memory:").expect("in-memory db"));
        store_mcp_enabled(&db, enabled);
        // Random port so parallel tests never collide on the fixed default.
        let settings = drawkov_model::Settings {
            privacy_acked,
            port_mode: PortMode::Random,
            ..Default::default()
        };
        let recovery = std::env::temp_dir().join("drawkov-restore-test-recovery.drawkov");
        let (state, _updates) = init_app_state(db, settings, recovery);
        state
    }
}
