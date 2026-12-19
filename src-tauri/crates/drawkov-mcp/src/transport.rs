//! Streamable HTTP transport mount + §6.1 garde-fou tower guard layer.
//!
//! [`build_service`] returns an `axum::Router` with:
//! - `/mcp` — `StreamableHttpService` (rmcp Streamable HTTP protocol).
//! - A tower `Layer` wrapping every request in the §6.1 guard order:
//!   1. Host header (`host_ok`)             → 403
//!   2. Origin header (`origin_ok`)         → 403
//!   3. Bearer auth (`verify_bearer`)       → 401
//!   4. Consent (`ConsentStore::mode`)      → 401
//!   5. Capability (`check_capability`)     → 403
//!   6. Payload size (`check_payload_size`) → 413
//!   7. Rate limit (`RateLimiter::charge`)  → 429
//!
//! Denied events are audited as `AuditKind::Denied`.

use std::{
    convert::Infallible,
    future::Future,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
};

use axum::http::{Request, Response, StatusCode};
use axum::{body::Body, Router};
use parking_lot::RwLock;
use tower::{Layer, Service};

use drawkov_model::{AuditEntry, AuditKind, AuditSink};
use drawkov_security::{
    check_capability, check_payload_size, host_ok, origin_ok, verify_bearer, ConsentStore,
    RateLimiter, Token,
};
use rmcp::transport::streamable_http_server::{
    session::local::LocalSessionManager, StreamableHttpServerConfig, StreamableHttpService,
};

use crate::server::DrawkovMcp;

// ─── Public configuration ─────────────────────────────────────────────────────

/// Configuration for the MCP transport mount.
#[derive(Clone)]
pub struct McpConfig {
    /// Port the axum listener binds to (used for Host header validation).
    pub port: u16,
}

impl Default for McpConfig {
    fn default() -> Self {
        Self { port: 3000 }
    }
}

// ─── build_service ────────────────────────────────────────────────────────────

/// Build the axum `Router` for the Drawkov MCP server.
///
/// Mounts the Streamable HTTP transport at `/mcp` behind the §6.1 guard.
///
/// # Phase-4 wiring
/// ```ignore
/// let router = build_service(mcp_state, McpConfig { port: bound_port });
/// axum::serve(listener, router).await?;
/// ```
///
/// # Constructor signatures (for app-shell reference)
/// - `DrawkovMcp::new(sink, doc, history, selection, audit, consent, rate, token) -> DrawkovMcp`
/// - `build_service(state: DrawkovMcp, cfg: McpConfig) -> axum::Router`
pub fn build_service(state: DrawkovMcp, cfg: McpConfig) -> Router {
    let state = Arc::new(state);

    let session_manager = Arc::new(LocalSessionManager::default());

    // StreamableHttpServerConfig is #[non_exhaustive] in 1.8.0; use Default.
    // It already sets sse_keep_alive=15s, stateful_mode=true, loopback allowed_hosts.
    let http_config = StreamableHttpServerConfig::default();

    let state_for_factory = Arc::clone(&state);
    let mcp_service = StreamableHttpService::new(
        move || Ok::<_, std::io::Error>(Arc::clone(&state_for_factory)),
        session_manager,
        http_config,
    );

    let guard_state = Arc::new(GuardState {
        token: Arc::clone(&state.token),
        consent: Arc::clone(&state.consent),
        rate: Arc::clone(&state.rate),
        audit: Arc::clone(&state.audit),
        port: cfg.port,
    });

    // Apply the guard at the router level so axum handles body-type conversion
    // (StreamableHttpService returns BoxBody, not Body; wrapping it directly would
    // cause a type mismatch in GuardService<S>'s trait bounds).
    Router::new()
        .nest_service("/mcp", mcp_service)
        .layer(GuardLayer::new(guard_state))
}

// ─── Guard state ─────────────────────────────────────────────────────────────

/// Shared security state threaded through the guard layer.
#[derive(Clone)]
pub struct GuardState {
    pub token: Arc<RwLock<Token>>,
    pub consent: Arc<ConsentStore>,
    pub rate: Arc<RateLimiter>,
    pub audit: Arc<dyn AuditSink>,
    pub port: u16,
}

// ─── GuardLayer (tower::Layer) ────────────────────────────────────────────────

/// Tower [`Layer`] that enforces all §6.1 security checks.
#[derive(Clone)]
pub struct GuardLayer {
    state: Arc<GuardState>,
}

impl GuardLayer {
    pub fn new(state: Arc<GuardState>) -> Self {
        Self { state }
    }
}

impl<S> Layer<S> for GuardLayer {
    type Service = GuardService<S>;
    fn layer(&self, inner: S) -> GuardService<S> {
        GuardService {
            inner,
            state: Arc::clone(&self.state),
        }
    }
}

// ─── GuardService (tower::Service) ───────────────────────────────────────────

/// Inner tower Service that runs all guard checks and delegates to `S`.
#[derive(Clone)]
pub struct GuardService<S> {
    inner: S,
    pub state: Arc<GuardState>,
}

type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send + 'static>>;

impl<S> Service<Request<Body>> for GuardService<S>
where
    S: Service<Request<Body>, Response = Response<Body>, Error = Infallible>
        + Clone
        + Send
        + 'static,
    S::Future: Send + 'static,
{
    type Response = Response<Body>;
    type Error = Infallible;
    type Future = BoxFuture<Result<Response<Body>, Infallible>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Infallible>> {
        self.inner.poll_ready(cx).map(|r| r.map_err(|e| match e {}))
    }

    fn call(&mut self, req: Request<Body>) -> Self::Future {
        let state = Arc::clone(&self.state);
        let mut inner = self.inner.clone();
        Box::pin(async move { guard_and_forward(req, state, &mut inner).await })
    }
}

/// Core guard logic.
async fn guard_and_forward<S>(
    req: Request<Body>,
    state: Arc<GuardState>,
    inner: &mut S,
) -> Result<Response<Body>, Infallible>
where
    S: Service<Request<Body>, Response = Response<Body>, Error = Infallible>,
    S::Future: Send + 'static,
{
    let (parts, body) = req.into_parts();
    let headers = &parts.headers;

    // ── 1. Host ────────────────────────────────────────────────────────────────
    let host = headers.get("host").and_then(|v| v.to_str().ok());
    if !host_ok(host, state.port) {
        return Ok(deny(StatusCode::FORBIDDEN, -32002, "invalid Host header"));
    }

    // ── 2. Origin ──────────────────────────────────────────────────────────────
    let origin = headers.get("origin").and_then(|v| v.to_str().ok());
    if !origin_ok(origin) {
        return Ok(deny(
            StatusCode::FORBIDDEN,
            -32002,
            "browser Origin rejected",
        ));
    }

    // ── 3. Bearer (constant-time verify) ───────────────────────────────────────
    let bearer_ok = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(|tok| verify_bearer(tok, &state.token.read()))
        .unwrap_or(false);

    if !bearer_ok {
        state
            .audit
            .record(denied_entry("unknown", "bearer", serde_json::Value::Null));
        return Ok(deny(
            StatusCode::UNAUTHORIZED,
            -32001,
            "Bearer authentication failed",
        ));
    }

    // ── Buffer body (payload-size + tool-name extraction) ─────────────────────
    const MAX_BYTES: usize = 8 * 1024 * 1024;
    let body_bytes = match axum::body::to_bytes(body, MAX_BYTES + 1).await {
        Ok(b) => b,
        Err(_) => {
            return Ok(deny(
                StatusCode::PAYLOAD_TOO_LARGE,
                -32602,
                "body read error",
            ));
        }
    };

    // ── 6. Payload size ────────────────────────────────────────────────────────
    if check_payload_size(body_bytes.len()).is_err() {
        state.audit.record(denied_entry(
            "unknown",
            "payload_size",
            serde_json::json!({"size": body_bytes.len()}),
        ));
        return Ok(deny(
            StatusCode::PAYLOAD_TOO_LARGE,
            -32602,
            "payload exceeds 8 MiB",
        ));
    }

    // ── Session ID → client_id proxy ──────────────────────────────────────────
    let session_id = headers
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("anonymous")
        .to_owned();

    // ── Determine the JSON-RPC method to decide which checks apply ─────────────
    // Handshake/discovery (initialize, notifications/*, tools/list, resources/list,
    // prompts/list, ping) require only Host/Origin/Bearer/payload so the client can
    // connect and the UI can surface the consent request. Consent / capability /
    // rate-limit gate ACTIONS only (tools/call, resources/read, prompts/get).
    let method = extract_method(&body_bytes);
    let is_tool_call = method.as_deref() == Some("tools/call");
    let is_action = is_tool_call
        || matches!(
            method.as_deref(),
            Some("resources/read") | Some("prompts/get")
        );

    let (tool_name, px_cost) = extract_tool_info(&body_bytes);

    if is_action {
        // ── 4. Consent ─────────────────────────────────────────────────────────
        let consent_mode = match state.consent.mode(&session_id) {
            Some(m) => m,
            None => {
                state.audit.record(denied_entry(
                    &session_id,
                    "consent",
                    serde_json::Value::Null,
                ));
                return Ok(deny(StatusCode::UNAUTHORIZED, -32001, "no consent granted"));
            }
        };

        // ── 5. Capability (tool calls only) ────────────────────────────────────
        if let Some(tname) = &tool_name {
            if let Err(core_err) = check_capability(tname, consent_mode) {
                state
                    .audit
                    .record(denied_entry(&session_id, tname, serde_json::Value::Null));
                return Ok(deny(
                    StatusCode::FORBIDDEN,
                    core_err.jsonrpc_code(),
                    "capability check failed",
                ));
            }
        }

        // ── 7. Rate limit (tool calls only) ────────────────────────────────────
        if is_tool_call && state.rate.charge(&session_id, px_cost).is_err() {
            state.audit.record(denied_entry(
                &session_id,
                tool_name.as_deref().unwrap_or("unknown"),
                serde_json::json!({"px_ops": px_cost}),
            ));
            return Ok(deny(
                StatusCode::TOO_MANY_REQUESTS,
                -32003,
                "rate limit exceeded",
            ));
        }
    }

    // ── Pass through ───────────────────────────────────────────────────────────
    let new_req = Request::from_parts(parts, Body::from(body_bytes));
    match inner.call(new_req).await {
        Ok(resp) => Ok(resp),
        Err(e) => match e {},
    }
}

// ─── Helpers ──────────────────────────────────────────────────────────────────

/// Parse a `tools/call` JSON body and return (tool_name, px_ops_estimate).
///
/// Cost estimation order:
/// 1. `cost_px_ops_hint` at the top level — explicit cost declaration, useful for
///    pre-declaring cost before large batches and for deterministic tests.
/// 2. `set_pixels` tool — count of entries in `arguments.pixels`.
/// 3. All other tools — 1 px-op minimum.
///
/// Returns `(None, 1)` for non-tool-call bodies.
fn extract_tool_info(body: &[u8]) -> (Option<String>, u64) {
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(body) else {
        return (None, 1);
    };
    let Some(method) = v["method"].as_str() else {
        return (None, 1);
    };
    if method != "tools/call" {
        return (None, 1);
    }
    let tool = v["params"]["name"].as_str().map(|s| s.to_owned());
    // Explicit cost hint takes precedence.
    if let Some(hint) = v["cost_px_ops_hint"].as_u64() {
        return (tool, hint);
    }
    let px_cost = if tool.as_deref() == Some("set_pixels") {
        v["params"]["arguments"]["pixels"]
            .as_array()
            .map(|a| a.len() as u64)
            .unwrap_or(1)
    } else {
        1
    };
    (tool, px_cost)
}

/// Extract the JSON-RPC `method` from a request body, if present.
fn extract_method(body: &[u8]) -> Option<String> {
    serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v["method"].as_str().map(|s| s.to_owned()))
}

/// Build a guard-rejection HTTP response with a §6.8 JSON body.
fn deny(status: StatusCode, code: i32, msg: &str) -> Response<Body> {
    let body_bytes = crate::error::guard_error_body(code, msg);
    Response::builder()
        .status(status)
        .header("content-type", "application/json")
        .body(Body::from(body_bytes))
        .unwrap()
}

/// Build a `Denied` audit entry.
fn denied_entry(client_id: &str, tool: &str, params: serde_json::Value) -> AuditEntry {
    AuditEntry {
        client_id: client_id.to_owned(),
        kind: AuditKind::Denied,
        tool_name: Some(tool.to_owned()),
        params,
        ts: chrono::Utc::now(),
        reverted: false,
    }
}

// ─── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::{Request, StatusCode};
    use axum::{routing::post, Router};
    use drawkov_model::{AuditEntry, AuditSink};
    use drawkov_security::{generate_token, ConsentStore, Mode, RateLimiter};
    use tower::ServiceExt as _;

    // ── Test doubles ──────────────────────────────────────────────────────────

    struct NullAudit;
    impl AuditSink for NullAudit {
        fn record(&self, _: AuditEntry) {}
    }

    async fn ok_handler() -> &'static str {
        "ok"
    }

    /// Build a test router: POST /mcp → 200, guarded by GuardLayer.
    fn test_app(port: u16, consent: Arc<ConsentStore>) -> (Router, Arc<RwLock<Token>>) {
        let token = generate_token().expect("token");
        let token_arc = Arc::new(RwLock::new(token));
        let state = Arc::new(GuardState {
            token: Arc::clone(&token_arc),
            consent,
            rate: Arc::new(RateLimiter::new()),
            audit: Arc::new(NullAudit),
            port,
        });
        let app = Router::new()
            .route("/mcp", post(ok_handler))
            .layer(GuardLayer::new(state));
        (app, token_arc)
    }

    fn bearer(t: &Arc<RwLock<Token>>) -> String {
        format!("Bearer {}", t.read().encoded())
    }

    fn host_header(port: u16) -> String {
        format!("127.0.0.1:{port}")
    }

    // ── Individual guard-step tests ───────────────────────────────────────────

    #[tokio::test]
    async fn missing_host_gives_403() {
        let (app, _t) = test_app(4001, Arc::new(ConsentStore::new()));
        let req = Request::builder()
            .uri("/mcp")
            .method("POST")
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn localhost_host_gives_403() {
        let port = 4002u16;
        let (app, t) = test_app(port, Arc::new(ConsentStore::new()));
        let req = Request::builder()
            .uri("/mcp")
            .method("POST")
            .header("host", format!("localhost:{port}"))
            .header("authorization", bearer(&t))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn browser_origin_gives_403() {
        let port = 4003u16;
        let (app, t) = test_app(port, Arc::new(ConsentStore::new()));
        let req = Request::builder()
            .uri("/mcp")
            .method("POST")
            .header("host", host_header(port))
            .header("origin", "http://evil.example.com")
            .header("authorization", bearer(&t))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn bad_bearer_gives_401() {
        let port = 4004u16;
        let (app, _t) = test_app(port, Arc::new(ConsentStore::new()));
        let req = Request::builder()
            .uri("/mcp")
            .method("POST")
            .header("host", host_header(port))
            .header("authorization", "Bearer bogus-token-that-wont-verify")
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn missing_bearer_gives_401() {
        let port = 4005u16;
        let (app, _t) = test_app(port, Arc::new(ConsentStore::new()));
        let req = Request::builder()
            .uri("/mcp")
            .method("POST")
            .header("host", host_header(port))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn unconsented_client_allowed_by_default() {
        let port = 4006u16;
        let (app, t) = test_app(port, Arc::new(ConsentStore::new()));
        // Allow-by-default: an ACTION (tools/call) from a never-granted session passes.
        let body = serde_json::json!({
            "jsonrpc": "2.0", "id": 1,
            "method": "tools/call",
            "params": { "name": "draw_pixel", "arguments": {} }
        });
        let req = Request::builder()
            .uri("/mcp")
            .method("POST")
            .header("host", host_header(port))
            .header("authorization", bearer(&t))
            .header("mcp-session-id", "sess-x")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn blacklisted_client_gives_401() {
        let port = 4016u16;
        let consent = Arc::new(ConsentStore::new());
        consent.deny("sess-blocked");
        let (app, t) = test_app(port, Arc::clone(&consent));
        // A blacklisted session is blocked even for an otherwise-allowed action.
        let body = serde_json::json!({
            "jsonrpc": "2.0", "id": 1,
            "method": "tools/call",
            "params": { "name": "draw_pixel", "arguments": {} }
        });
        let req = Request::builder()
            .uri("/mcp")
            .method("POST")
            .header("host", host_header(port))
            .header("authorization", bearer(&t))
            .header("mcp-session-id", "sess-blocked")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn ro_client_calling_rw_tool_gives_403() {
        let port = 4007u16;
        let consent = Arc::new(ConsentStore::new());
        consent.grant("sess-ro", Mode::Ro);
        let (app, t) = test_app(port, Arc::clone(&consent));

        let body = serde_json::json!({
            "jsonrpc": "2.0", "id": 1,
            "method": "tools/call",
            "params": { "name": "draw_pixel", "arguments": {} }
        });
        let req = Request::builder()
            .uri("/mcp")
            .method("POST")
            .header("host", host_header(port))
            .header("authorization", bearer(&t))
            .header("mcp-session-id", "sess-ro")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn ro_client_can_call_read_tool() {
        let port = 4008u16;
        let consent = Arc::new(ConsentStore::new());
        consent.grant("sess-ro2", Mode::Ro);
        let (app, t) = test_app(port, Arc::clone(&consent));

        let body = serde_json::json!({
            "jsonrpc": "2.0", "id": 1,
            "method": "tools/call",
            "params": { "name": "get_canvas_info", "arguments": {} }
        });
        let req = Request::builder()
            .uri("/mcp")
            .method("POST")
            .header("host", host_header(port))
            .header("authorization", bearer(&t))
            .header("mcp-session-id", "sess-ro2")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn payload_over_8mib_gives_413() {
        let port = 4009u16;
        let consent = Arc::new(ConsentStore::new());
        consent.grant("sess-big", Mode::Rw);
        let (app, t) = test_app(port, Arc::clone(&consent));

        let big = vec![b'x'; 9 * 1024 * 1024];
        let req = Request::builder()
            .uri("/mcp")
            .method("POST")
            .header("host", host_header(port))
            .header("authorization", bearer(&t))
            .header("mcp-session-id", "sess-big")
            .body(Body::from(big))
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }

    #[tokio::test]
    async fn over_budget_gives_429() {
        let port = 4010u16;
        let consent = Arc::new(ConsentStore::new());
        consent.grant("sess-rl", Mode::Rw);
        let rate = Arc::new(RateLimiter::new());

        let token = generate_token().expect("token");
        let token_arc = Arc::new(RwLock::new(token));
        let state = Arc::new(GuardState {
            token: Arc::clone(&token_arc),
            consent: Arc::clone(&consent),
            rate: Arc::clone(&rate),
            audit: Arc::new(NullAudit),
            port,
        });

        // cost_px_ops_hint = 10M > MAX_TOKENS (2M) → the bucket can never satisfy
        // this charge no matter how full it is.  No timing race.
        let body = serde_json::json!({
            "jsonrpc": "2.0", "id": 1,
            "method": "tools/call",
            "params": { "name": "set_pixels", "arguments": {} },
            "cost_px_ops_hint": 10_000_000u64
        });

        let app = Router::new()
            .route("/mcp", post(ok_handler))
            .layer(GuardLayer::new(state));
        let req = Request::builder()
            .uri("/mcp")
            .method("POST")
            .header("host", host_header(port))
            .header(
                "authorization",
                format!("Bearer {}", token_arc.read().encoded()),
            )
            .header("mcp-session-id", "sess-rl")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();

        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    #[tokio::test]
    async fn valid_request_reaches_handler() {
        let port = 4011u16;
        let consent = Arc::new(ConsentStore::new());
        consent.grant("sess-ok", Mode::Rw);
        let (app, t) = test_app(port, Arc::clone(&consent));

        let req = Request::builder()
            .uri("/mcp")
            .method("POST")
            .header("host", host_header(port))
            .header("authorization", bearer(&t))
            .header("mcp-session-id", "sess-ok")
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[test]
    fn guard_error_body_is_valid_json() {
        let body = crate::error::guard_error_body(-32001, "unauthorized");
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["code"].as_i64(), Some(-32001));
        assert_eq!(v["error"].as_str(), Some("unauthorized"));
    }

    #[test]
    fn extract_tool_info_parse_draw_pixel() {
        let body = serde_json::json!({
            "jsonrpc": "2.0", "id": 1,
            "method": "tools/call",
            "params": { "name": "draw_pixel", "arguments": {} }
        });
        let (name, cost) = extract_tool_info(body.to_string().as_bytes());
        assert_eq!(name.as_deref(), Some("draw_pixel"));
        assert_eq!(cost, 1);
    }

    #[test]
    fn extract_tool_info_parse_set_pixels_with_cost() {
        let body = serde_json::json!({
            "jsonrpc": "2.0", "id": 1,
            "method": "tools/call",
            "params": {
                "name": "set_pixels",
                "arguments": {
                    "pixels": [{"x":0,"y":0,"color":"#ff0000ff"},{"x":1,"y":0,"color":"#00ff00ff"}]
                }
            }
        });
        let (name, cost) = extract_tool_info(body.to_string().as_bytes());
        assert_eq!(name.as_deref(), Some("set_pixels"));
        assert_eq!(cost, 2);
    }

    #[test]
    fn extract_tool_info_non_tool_call_returns_none() {
        let body = br#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#;
        let (name, cost) = extract_tool_info(body);
        assert!(name.is_none());
        assert_eq!(cost, 1);
    }
}
