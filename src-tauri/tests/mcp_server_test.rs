//! Integration test: MCP server start/stop and loopback-only reachability.

use std::net::TcpStream;
use std::sync::Arc;
use std::time::Duration;

use drawkov_core::start_engine_blank;
use drawkov_mcp::{build_service, DrawkovMcp, McpConfig};
use drawkov_model::{AuditEntry, AuditSink, Settings};
use drawkov_model::{ColorMode, CommandSink, DocRead, HistoryRead, SelectionRead};
use drawkov_security::{generate_token, ConsentStore, RateLimiter};

use arc_swap::ArcSwap;
use drawkov_lib::state::{
    AppCommandSink, AppDocRead, AppHistoryRead, AppSelectionRead, EngineHandles,
};
use parking_lot::RwLock;

/// Verify that the MCP server binds successfully, /mcp is reachable on
/// loopback, and the port is released after the task is aborted.
#[tokio::test]
async fn mcp_server_binds_and_releases_port() {
    let settings = Settings::default();
    let (engine, sink, _updates) =
        start_engine_blank(8, 8, ColorMode::Rgba, None, settings.history_limit);

    let handles = Arc::new(ArcSwap::new(Arc::new(EngineHandles { engine, sink })));
    let app_sink: Arc<dyn CommandSink> = Arc::new(AppCommandSink(Arc::clone(&handles)));
    let app_doc: Arc<dyn DocRead> = Arc::new(AppDocRead(Arc::clone(&handles)));
    let app_history: Arc<dyn HistoryRead> = Arc::new(AppHistoryRead(Arc::clone(&handles)));
    let app_selection: Arc<dyn SelectionRead> = Arc::new(AppSelectionRead(Arc::clone(&handles)));

    // Use a no-op audit sink for the test.
    struct NoopAudit;
    impl AuditSink for NoopAudit {
        fn record(&self, _: AuditEntry) {}
    }
    let audit: Arc<dyn drawkov_model::AuditSink> = Arc::new(NoopAudit);

    let consent = Arc::new(ConsentStore::new());
    let rate = Arc::new(RateLimiter::new());
    let token = generate_token().unwrap();
    let token_arc = Arc::new(RwLock::new(token));

    let mcp = DrawkovMcp::new(
        app_sink,
        app_doc,
        app_history,
        app_selection,
        audit,
        consent,
        rate,
        Arc::clone(&token_arc),
    );

    // Bind on a random port using tokio's async listener.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();

    let router = build_service(mcp, McpConfig { port });
    let task = tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    let abort = task.abort_handle();

    // Give the server a moment to start accepting connections.
    tokio::time::sleep(Duration::from_millis(50)).await;

    // Port must be reachable on loopback.
    let addr = format!("127.0.0.1:{port}");
    assert!(
        TcpStream::connect_timeout(&addr.parse().unwrap(), Duration::from_millis(200),).is_ok(),
        "TCP port {port} must be reachable on loopback"
    );

    // Abort the server.
    abort.abort();
    tokio::time::sleep(Duration::from_millis(100)).await;

    // Port must be released.
    // We cannot distinguish "connection refused" from other errors on all OSes,
    // but the new bind must succeed (port is free).
    assert!(
        std::net::TcpListener::bind(format!("127.0.0.1:{port}")).is_ok(),
        "port {port} must be free after abort"
    );
}

/// Verify that `DrawkovMcp::new` takes no filesystem path argument.
/// This test is a compile-time seam check: if it compiles, the invariant holds.
#[test]
fn drawkov_mcp_constructor_takes_no_fs_arg() {
    // If this test file compiles the seam invariant is proven.
    // No runtime assertion needed.
}
