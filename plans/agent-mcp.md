# Agent: mcp

Owns `drawkov-mcp` — the MCP server: the `rmcp` `ServerHandler`, all tools/resources/prompts, the Streamable HTTP axum mount at `/mcp`, the garde-fou tower layer (assembling `drawkov-security` checks in the §6.1 order), and the JSON-RPC error mapping (§6.8). This crate is the **adaptation seam** isolating the Core from `rmcp` types.

## Scope (exclusive)
- `src-tauri/crates/drawkov-mcp/**`

Depends on `drawkov-model` + `drawkov-render` + `drawkov-security` + `rmcp` (1.8.0) + `axum` + `tokio` + `schemars`. **MUST NOT** depend on `drawkov-core`, `drawkov-format-*`, or any FS-writing crate. The `DrawkovMcp` state is constructed with injected trait objects only (no path/FS argument) — this compile-enforces the no-FS invariant (§6.1).

## Tasks

### Phase 3
- [ ] **TASK-310** — Crate, server handler, state injection
  - **Depends on:** drawkov-model (P1), drawkov-render (P2), drawkov-security (P2)
  - **Outputs:** `Cargo.toml`, `lib.rs`, `server.rs` — `DrawkovMcp { sink: Arc<dyn CommandSink>, doc: Arc<RwLock<Document>>, audit: Arc<dyn AuditSink>, consent: Arc<ConsentStore>, rate: Arc<RateLimiter>, token: Arc<RwLock<Token>>, settings, ... }`; `ServerHandler` impl with `get_info()` declaring tools/resources/prompts capabilities (incl. `ResourcesCapability{subscribe,list_changed}`). Pin `rmcp` features in `Cargo.toml`.
  - **Acceptance:** `cargo check -p drawkov-mcp`; constructor has no FS/path parameter (seam test compiles).
- [ ] **TASK-311** — Draw & read tools (M-00..M-07)
  - **Depends on:** TASK-310
  - **Outputs:** `tools/draw.rs` — `#[tool]` methods for `new_document`, `open_recent`, `get_canvas_info`, `draw_pixel`, `draw_line/rect/ellipse/curve`, `fill_bucket`, `erase`, `clear_layer`, `set_pixels` (atomic, `expected_revision`), `get_pixels`. Each parses params (schemars `Parameters<T>`), parses `color` per active `ColorMode`, builds a `Command`, calls `sink.submit(Actor::Ai(client_id), cmd, expected_revision)`, maps `CoreError` → JSON-RPC (`Err(McpError)` for malformed/forbidden/stale/locked; `Ok(CallToolResult::error)` for graceful tool-visible failures), and writes an audit `ToolCall` entry.
  - **Acceptance:** unit tests with an injected recording `CommandSink`: valid call → correct `Command`; out-of-bounds → `invalid_params` (-32602); stale revision → stale-revision error carrying expected/actual; **parity** harness (same op via tool == via human command) prepared for P5.
- [ ] **TASK-312** — Structure/animation/palette/macro tools (M-10..M-13, M-16, M-17)
  - **Depends on:** TASK-311
  - **Outputs:** `tools/structure.rs` (`undo`/`redo` scoped to `Actor::Ai(client_id)`, layer CRUD/opacity/blend/merge), `tools/anim.rs` (frame CRUD/duration/onion/tag/link_cel), `tools/palette.rs` (set_palette/set_color_index/remap), `tools/macro.rs` (`record_macro`/`play_macro`/`list_macros`). AI `undo` filters by `client_id` (M-10).
  - **Acceptance:** unit tests: AI undo only targets this client's entries; each tool builds the right `Command`; macro tools round-trip via injected sink/persistence doubles.
- [ ] **TASK-313** — Resources (M-08/M-09/M-14) with revision
  - **Depends on:** TASK-310
  - **Outputs:** `resources.rs` — `list_resources`/`read_resource` for `canvas://grid` (windowed default per `feedback_verbosity`, via `render::grid_text`), `canvas://preview.png` (via `render::preview_png`), `canvas://layers|frames|palette` (metadata from `DocRead`). Each response embeds the **revision** (content header / `_meta`). Reads are audited (`ResourceRead`). `notify_resource_updated` hook for SSE on mutation.
  - **Acceptance:** tests: grid default = windowed region; full grid capped + warned; each resource carries the current revision; every read produces one audit entry.
- [ ] **TASK-314** — Prompt + transport mount + guard layer
  - **Depends on:** TASK-311, TASK-312, TASK-313; drawkov-security
  - **Outputs:** `prompt.rs` (`#[prompt] pixel_art_assistant` describing the coordinate frame, color model, batch best-practices, M-15); `transport.rs` — `build_service(state, cfg) -> axum::Router` creating `StreamableHttpService` + `StreamableHttpServerConfig` (loopback `allowed_hosts`/`allowed_origins`), `nest_service("/mcp", ...)`, and a **tower guard layer** enforcing the §6.1 order: Host → Origin → Bearer (constant-time) → TTL → consent → capability (`requires_rw`) → input validation (payload ≤8 MB) → weighted rate-limit (else 429), auditing `denied` events, calling `drawkov-security` for each check.
  - **Acceptance:** tests with a test axum client: missing/!Host/!Origin → 403; bad/expired Bearer → 401; unconsented → blocked; RO calling RW tool → forbidden; payload >8 MB → 413; over-budget → 429; valid → reaches the handler. Error bodies follow the §6.8 contract (stable codes, no crash, no partial state).

## Phase Gates
- **Before Phase 3:** drawkov-model frozen; drawkov-render + drawkov-security Phase-2 gates met.
- **Exit Phase 3:** `cargo check -p drawkov-mcp` green; all tools/resources/prompt + guard implemented and unit-tested; no `core`/`io` dependency. (No project-wide gates — orchestrator runs the real 2-client interop + parity in P5.)
