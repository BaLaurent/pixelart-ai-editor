//! Phase-5 end-to-end smoke test.
//!
//! A real Streamable-HTTP MCP client drives the REAL `drawkov-core` engine
//! through the axum garde-fou, then reads results back from the live document.
//! This exercises the full chain in one process:
//!
//!   HTTP client -> guard layer -> rmcp tools -> drawkov-core applier
//!   -> live Document -> resource read-back
//!
//! plus the consent gate (blocked before grant, allowed after, blocked after
//! revoke) and audit recording.

use std::sync::Arc;
use std::time::Duration;

use arc_swap::ArcSwap;
use parking_lot::{Mutex, RwLock};

use drawkov_core::start_engine_blank;
use drawkov_lib::state::{
    AppCommandSink, AppDocRead, AppHistoryRead, AppSelectionRead, EngineHandles,
};
use drawkov_mcp::{build_service, DrawkovMcp, McpConfig};
use drawkov_model::{
    AuditEntry, AuditKind, AuditSink, ColorMode, CommandSink, DocRead, HistoryRead, SelectionRead,
    Settings,
};
use drawkov_security::{generate_token, ConsentStore, RateLimiter};
use drawkov_testkit::client::{McpClientConfig, McpTestClient};
use serde_json::json;

#[derive(Default)]
struct RecordingAudit(Mutex<Vec<AuditEntry>>);
impl AuditSink for RecordingAudit {
    fn record(&self, e: AuditEntry) {
        self.0.lock().push(e);
    }
}

struct Harness {
    port: u16,
    token: String,
    consent: Arc<ConsentStore>,
    audit: Arc<RecordingAudit>,
    _abort: tokio::task::AbortHandle,
}

/// Stand up the real MCP stack (engine + guard + axum) on a random loopback port.
async fn spawn_server() -> Harness {
    let settings = Settings::default();
    let (engine, sink, _updates) =
        start_engine_blank(8, 8, ColorMode::Rgba, None, settings.history_limit);

    let handles = Arc::new(ArcSwap::new(Arc::new(EngineHandles { engine, sink })));
    let app_sink: Arc<dyn CommandSink> = Arc::new(AppCommandSink(Arc::clone(&handles)));
    let app_doc: Arc<dyn DocRead> = Arc::new(AppDocRead(Arc::clone(&handles)));
    let app_history: Arc<dyn HistoryRead> = Arc::new(AppHistoryRead(Arc::clone(&handles)));
    let app_selection: Arc<dyn SelectionRead> = Arc::new(AppSelectionRead(Arc::clone(&handles)));

    let audit = Arc::new(RecordingAudit::default());
    let audit_dyn: Arc<dyn AuditSink> = audit.clone();
    let consent = Arc::new(ConsentStore::new());
    let rate = Arc::new(RateLimiter::new());
    let token = generate_token().unwrap();
    let token_str = token.encoded().to_string();
    let token_arc = Arc::new(RwLock::new(token));

    let mcp = DrawkovMcp::new(
        app_sink,
        app_doc,
        app_history,
        app_selection,
        audit_dyn,
        Arc::clone(&consent),
        rate,
        Arc::clone(&token_arc),
    );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let router = build_service(mcp, McpConfig { port });
    let task = tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    let abort = task.abort_handle();
    tokio::time::sleep(Duration::from_millis(100)).await;

    Harness {
        port,
        token: token_str,
        consent,
        audit,
        _abort: abort,
    }
}

#[tokio::test]
async fn e2e_full_mcp_draw_scenario() {
    let h = spawn_server().await;
    let mut client = McpTestClient::new(McpClientConfig::localhost(h.port, h.token.clone()));

    // 1. initialize — bypasses consent so the handshake can complete.
    let info = client.initialize().await.expect("initialize must succeed");
    assert!(!info.server_info.name.is_empty(), "server name present");
    let session = client
        .session_id()
        .expect("session id assigned at initialize")
        .to_string();

    // 2. discovery — bypasses consent.
    let tools = client.list_tools().await.expect("list_tools");
    assert!(
        tools.iter().any(|t| t.name == "draw_pixel"),
        "draw_pixel tool advertised"
    );
    for t in ["export_png", "export_gif", "export_spritesheet"] {
        assert!(
            tools.iter().any(|x| x.name == t),
            "{t} export tool must be advertised"
        );
    }
    client.list_resources().await.expect("list_resources");

    // 3. a blacklisted session is blocked by the consent guard.
    h.consent.deny(&session);
    let denied = client
        .call_tool(
            "new_document",
            json!({"width":16,"height":16,"color_mode":"rgba"}),
        )
        .await;
    assert!(denied.is_err(), "blacklisted action must be blocked");

    // 4. lift the blacklist — the default-allow policy now permits actions.
    h.consent.revoke(&session);

    // 5. draw a 16x16 doc + 4-frame animation through the real engine.
    let r = client
        .call_tool(
            "new_document",
            json!({"width":16,"height":16,"color_mode":"rgba"}),
        )
        .await
        .expect("new_document");
    let mut rev = McpTestClient::assert_revision(&r, 1).expect("revision advances");

    let r = client
        .call_tool("new_layer", json!({"name":"body","above":null}))
        .await
        .expect("new_layer");
    rev = McpTestClient::assert_revision(&r, rev).unwrap();

    let pix = json!({"pixels":[
        {"x":1,"y":1,"color":"#ff0000ff"},
        {"x":2,"y":2,"color":"#00ff00ff"},
        {"x":3,"y":3,"color":"#0000ffff"}
    ]});
    let r = client
        .call_tool("set_pixels", pix.clone())
        .await
        .expect("set_pixels f0");
    rev = McpTestClient::assert_revision(&r, rev).unwrap();

    for _ in 0..3 {
        let r = client
            .call_tool("add_frame", json!({"after":null}))
            .await
            .expect("add_frame");
        rev = McpTestClient::assert_revision(&r, rev).unwrap();
    }
    for frame in 1u32..=3 {
        let r = client
            .call_tool("set_active_frame", json!({"index":frame}))
            .await
            .expect("set_active_frame");
        rev = McpTestClient::assert_revision(&r, rev).unwrap();
        let r = client
            .call_tool("set_pixels", pix.clone())
            .await
            .expect("set_pixels");
        rev = McpTestClient::assert_revision(&r, rev).unwrap();
    }
    let r = client
        .call_tool(
            "add_frame_tag",
            json!({"name":"walk","from_frame":0,"to_frame":3,"direction":"forward"}),
        )
        .await
        .expect("add_frame_tag");
    let _ = McpTestClient::assert_revision(&r, rev).unwrap();

    // 6. read the live document back via MCP resources.
    let frames = client
        .read_resource("canvas://frames")
        .await
        .expect("frames");
    let frames_text = frames["contents"][0]["text"].as_str().expect("frames text");
    let frames_json: serde_json::Value = serde_json::from_str(frames_text).expect("frames json");
    assert_eq!(
        frames_json["frames"].as_array().map(|a| a.len()),
        Some(4),
        "document must have 4 frames after the walk animation"
    );
    // Bug fix: frame tags are now readable via the canvas://frames resource.
    let tags = frames_json["tags"]
        .as_array()
        .expect("canvas://frames must expose a tags array");
    assert_eq!(
        tags.len(),
        1,
        "the 'walk' tag must be readable via canvas://frames"
    );
    assert_eq!(
        tags[0]["name"].as_str(),
        Some("walk"),
        "tag name round-trips"
    );
    assert_eq!(tags[0]["from_frame"].as_u64(), Some(0));
    assert_eq!(tags[0]["to_frame"].as_u64(), Some(3));

    let grid = client.read_resource("canvas://grid").await.expect("grid");
    let grid_text = grid["contents"][0]["text"].as_str().expect("grid text");
    assert!(grid_text.contains("rev="), "grid embeds the revision");

    let layers = client
        .read_resource("canvas://layers")
        .await
        .expect("layers");
    let layers_text = layers["contents"][0]["text"].as_str().expect("layers text");
    let layers_json: serde_json::Value = serde_json::from_str(layers_text).expect("layers json");
    assert!(
        layers_json["layers"]
            .as_array()
            .map(|a| !a.is_empty())
            .unwrap_or(false),
        "document must have at least one layer"
    );

    // ── Frame-targeted draw + read (no set_active_frame round-trip needed). ──
    // The active frame is 3 here; draw on frame 0 directly via the `frame` param.
    let r = client
        .call_tool(
            "draw_pixel",
            json!({"layer":null,"frame":0,"x":7,"y":7,"color":"#abcdefff"}),
        )
        .await
        .expect("frame-targeted draw_pixel");
    let _ = McpTestClient::assert_revision(&r, rev).unwrap();

    let read_px = |c: &serde_json::Value| -> Option<String> {
        let text = c["content"][0]["text"].as_str()?;
        let v: serde_json::Value = serde_json::from_str(text).ok()?;
        v["pixels"][0].as_str().map(|s| s.to_ascii_lowercase())
    };
    let r0 = client
        .call_tool("get_pixels", json!({"frame":0,"x":7,"y":7,"w":1,"h":1}))
        .await
        .expect("get_pixels frame 0");
    assert_eq!(
        read_px(&r0).as_deref(),
        Some("#abcdefff"),
        "frame-targeted draw must land on frame 0"
    );
    let r3 = client
        .call_tool("get_pixels", json!({"frame":3,"x":7,"y":7,"w":1,"h":1}))
        .await
        .expect("get_pixels frame 3");
    assert_ne!(
        read_px(&r3).as_deref(),
        Some("#abcdefff"),
        "frame 3 must be untouched by a frame-0-targeted draw"
    );

    // Reading other frames must not move the active frame.
    let info = client
        .call_tool("get_canvas_info", serde_json::json!({}))
        .await
        .expect("get_canvas_info");
    let info_json: serde_json::Value =
        serde_json::from_str(info["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(
        info_json["active_frame"].as_u64(),
        Some(3),
        "active_frame must be unchanged by frame-targeted draw/read"
    );

    // ── Export the animation to disk (bug: agents had no usable file export). ──
    let dir = std::env::temp_dir();
    let png_path = dir.join(format!("drawkov_e2e_{}.png", std::process::id()));
    let gif_path = dir.join(format!("drawkov_e2e_{}.gif", std::process::id()));
    client
        .call_tool(
            "export_png",
            json!({"path": png_path.to_str().unwrap(), "scale": 4}),
        )
        .await
        .expect("export_png");
    client
        .call_tool(
            "export_gif",
            json!({"path": gif_path.to_str().unwrap(), "fps": 12}),
        )
        .await
        .expect("export_gif");
    let png = std::fs::read(&png_path).expect("export_png wrote a file");
    assert_eq!(
        &png[..8],
        b"\x89PNG\r\n\x1a\n",
        "exported file is a real PNG"
    );
    let gif = std::fs::read(&gif_path).expect("export_gif wrote a file");
    assert!(
        gif.starts_with(b"GIF89a") || gif.starts_with(b"GIF87a"),
        "exported file is a real GIF"
    );
    let _ = std::fs::remove_file(&png_path);
    let _ = std::fs::remove_file(&gif_path);

    // 7. audit recorded tool calls + resource reads.
    {
        let entries = h.audit.0.lock();
        let tool_calls = entries
            .iter()
            .filter(|e| e.kind == AuditKind::ToolCall)
            .count();
        let reads = entries
            .iter()
            .filter(|e| e.kind == AuditKind::ResourceRead)
            .count();
        assert!(
            tool_calls >= 10,
            "expected many ToolCall audit entries, got {tool_calls}"
        );
        assert!(
            reads >= 3,
            "expected ResourceRead audit entries, got {reads}"
        );
    }

    // 8. blacklist the session -> a subsequent action is blocked.
    h.consent.deny(&session);
    let after_deny = client
        .call_tool(
            "draw_pixel",
            json!({"layer":null,"at":{"x":0,"y":0},"color":"#ffffffff"}),
        )
        .await;
    assert!(
        after_deny.is_err(),
        "action after blacklist must be blocked"
    );
}

/// End-to-end proof of the surgical-undo feature over the REAL MCP HTTP stack:
/// `get_history` lists the AI's strokes, `undo_command` removes a specific
/// non-top stroke by id (restoring what was underneath), and plain `undo` is
/// actor-scoped.
#[tokio::test]
async fn e2e_surgical_undo_via_mcp() {
    let h = spawn_server().await;
    let mut client = McpTestClient::new(McpClientConfig::localhost(h.port, h.token.clone()));
    client.initialize().await.expect("initialize");
    let session = client.session_id().expect("session id").to_string();

    // The new tools are advertised over the wire.
    let tools = client.list_tools().await.expect("list_tools");
    for t in ["undo_command", "get_history"] {
        assert!(tools.iter().any(|x| x.name == t), "{t} must be advertised");
    }

    // Default-allow once any deny is cleared.
    h.consent.revoke(&session);
    client
        .call_tool(
            "new_document",
            json!({"width":16,"height":16,"color_mode":"rgba"}),
        )
        .await
        .expect("new_document");

    // Pull a field out of a tool-call receipt / read the first returned pixel.
    let receipt_str = |r: &serde_json::Value, key: &str| -> String {
        let text = r["content"][0]["text"].as_str().expect("receipt text");
        let v: serde_json::Value = serde_json::from_str(text).expect("receipt json");
        v[key].as_str().expect("string field").to_string()
    };
    let read_px = |r: &serde_json::Value| -> Option<String> {
        let text = r["content"][0]["text"].as_str()?;
        let v: serde_json::Value = serde_json::from_str(text).ok()?;
        v["pixels"][0].as_str().map(|s| s.to_ascii_lowercase())
    };

    // Two strokes; capture each history_id from its receipt.
    let ra = client
        .call_tool("draw_pixel", json!({"x":2,"y":2,"color":"#0000ffff"}))
        .await
        .expect("draw A");
    let id_a = receipt_str(&ra, "history_id");
    let rb = client
        .call_tool("draw_pixel", json!({"x":7,"y":7,"color":"#00ff00ff"}))
        .await
        .expect("draw B");
    let id_b = receipt_str(&rb, "history_id");
    assert_ne!(id_a, id_b, "each stroke gets its own history id");

    // get_history lists both, newest-first, labeled.
    let hist = client
        .call_tool("get_history", json!({}))
        .await
        .expect("get_history");
    let entries: serde_json::Value =
        serde_json::from_str(hist["content"][0]["text"].as_str().expect("history text"))
            .expect("history json");
    let arr = entries.as_array().expect("history is an array");
    assert_eq!(arr.len(), 2, "both strokes in history");
    assert_eq!(arr[0]["id"].as_str(), Some(id_b.as_str()), "newest first");
    assert_eq!(arr[0]["label"].as_str(), Some("draw_pixel"));
    assert_eq!(
        arr[0]["actor"].as_str().map(|s| s.starts_with("ai:")),
        Some(true)
    );
    assert_eq!(arr[1]["id"].as_str(), Some(id_a.as_str()));

    // Surgically undo the FIRST (now non-top) stroke by id.
    client
        .call_tool("undo_command", json!({"history_id": id_a}))
        .await
        .expect("undo_command must succeed");

    // (2,2) restored to transparent; (7,7) still green — no redraw needed.
    let p_a = client
        .call_tool("get_pixels", json!({"x":2,"y":2,"w":1,"h":1}))
        .await
        .expect("get A");
    let p_b = client
        .call_tool("get_pixels", json!({"x":7,"y":7,"w":1,"h":1}))
        .await
        .expect("get B");
    assert_eq!(
        read_px(&p_a).as_deref(),
        Some("#00000000"),
        "stroke A surgically removed (underlying transparent restored)"
    );
    assert_eq!(
        read_px(&p_b).as_deref(),
        Some("#00ff00ff"),
        "later stroke B preserved"
    );

    // History now shows only B.
    let hist2 = client
        .call_tool("get_history", json!({}))
        .await
        .expect("get_history 2");
    let arr2: serde_json::Value =
        serde_json::from_str(hist2["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(arr2.as_array().map(|a| a.len()), Some(1));
    assert_eq!(arr2[0]["id"].as_str(), Some(id_b.as_str()));

    // Plain `undo` is actor-scoped: removes the AI's now-most-recent stroke (B).
    client.call_tool("undo", json!({})).await.expect("undo");
    let p_b2 = client
        .call_tool("get_pixels", json!({"x":7,"y":7,"w":1,"h":1}))
        .await
        .expect("get B2");
    assert_eq!(
        read_px(&p_b2).as_deref(),
        Some("#00000000"),
        "actor-scoped undo removed B"
    );

    // A well-formed but unknown history_id is rejected.
    let bogus = client
        .call_tool(
            "undo_command",
            json!({"history_id":"00000000-0000-0000-0000-000000000000"}),
        )
        .await;
    assert!(bogus.is_err(), "unknown history_id must be rejected");
}

/// End-to-end proof of the selection-feedback fix over the REAL MCP HTTP stack.
///
/// `get_selection` reflects the active selection; a pixel draw clipped by it
/// reports `affected:0` together with a `selection` block, so the masking is
/// self-explaining instead of a silent no-op. Clearing the selection makes
/// `get_selection` return null and draws apply again.
#[tokio::test]
async fn e2e_selection_feedback_via_mcp() {
    let h = spawn_server().await;
    let mut client = McpTestClient::new(McpClientConfig::localhost(h.port, h.token.clone()));
    client.initialize().await.expect("initialize");
    let session = client.session_id().expect("session id").to_string();

    // get_selection is advertised over the wire.
    let tools = client.list_tools().await.expect("list_tools");
    assert!(
        tools.iter().any(|t| t.name == "get_selection"),
        "get_selection tool must be advertised"
    );

    // Default-allow once any deny is cleared.
    h.consent.revoke(&session);

    // Parse a tool result's JSON text payload.
    let body = |r: &serde_json::Value| -> serde_json::Value {
        let text = r["content"][0]["text"].as_str().expect("tool result text");
        serde_json::from_str(text).expect("tool result text is JSON")
    };

    client
        .call_tool(
            "new_document",
            json!({"width":8,"height":8,"color_mode":"rgba"}),
        )
        .await
        .expect("new_document");

    // No selection yet.
    let sel = client
        .call_tool("get_selection", json!({}))
        .await
        .expect("get_selection");
    assert!(body(&sel).is_null(), "no selection on a fresh document");

    // Select a 2x2 region (0,0)..=(1,1).
    client
        .call_tool(
            "select_region",
            json!({"layer":null,"from_x":0,"from_y":0,"to_x":1,"to_y":1}),
        )
        .await
        .expect("select_region");
    let sel = body(
        &client
            .call_tool("get_selection", json!({}))
            .await
            .expect("get_selection"),
    );
    assert_eq!(sel["pixel_count"].as_u64(), Some(4), "2x2 selection = 4 px");
    assert_eq!(sel["bounds"], json!([0, 0, 1, 1]), "selection bbox");

    // Draw OUTSIDE the selection -> masked to nothing, but the response carries
    // the active selection that clipped it (the core friction this fix removes).
    let out = body(
        &client
            .call_tool("draw_pixel", json!({"x":5,"y":5,"color":"#ff0000ff"}))
            .await
            .expect("draw_pixel outside"),
    );
    assert_eq!(
        out["affected"].as_u64(),
        Some(0),
        "a draw outside the selection is masked"
    );
    assert_eq!(
        out["selection"]["pixel_count"].as_u64(),
        Some(4),
        "a masked draw must report the selection that clipped it"
    );

    // Draw INSIDE the selection -> applied, selection still reported.
    let inside = body(
        &client
            .call_tool("draw_pixel", json!({"x":0,"y":0,"color":"#00ff00ff"}))
            .await
            .expect("draw_pixel inside"),
    );
    assert_eq!(
        inside["affected"].as_u64(),
        Some(1),
        "a draw inside the selection applies"
    );
    assert!(
        inside.get("selection").is_some(),
        "the active selection is still reported"
    );

    // set_pixels carries the selection block too (alongside requested/clipped).
    let sp = body(
        &client
            .call_tool(
                "set_pixels",
                json!({"pixels":[{"x":7,"y":7,"color":"#0000ffff"}]}),
            )
            .await
            .expect("set_pixels"),
    );
    assert_eq!(
        sp["affected"].as_u64(),
        Some(0),
        "set_pixels outside the selection is masked"
    );
    assert_eq!(sp["clipped"].as_u64(), Some(1), "one pixel clipped");
    assert!(
        sp.get("selection").is_some(),
        "set_pixels reports the active selection"
    );

    // Clear the selection -> get_selection null, draws apply again with no block.
    client
        .call_tool("clear_selection", json!({}))
        .await
        .expect("clear_selection");
    let sel = client
        .call_tool("get_selection", json!({}))
        .await
        .expect("get_selection");
    assert!(body(&sel).is_null(), "selection cleared reads as null");

    let free = body(
        &client
            .call_tool("draw_pixel", json!({"x":5,"y":5,"color":"#ffffffff"}))
            .await
            .expect("draw_pixel after clear"),
    );
    assert_eq!(
        free["affected"].as_u64(),
        Some(1),
        "a draw applies once the selection is cleared"
    );
    assert!(
        free.get("selection").is_none(),
        "no selection block once nothing is selected"
    );
}
