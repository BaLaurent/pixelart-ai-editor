# Agent: app-shell

Owns the Tauri application crate (`src-tauri/`). This is the **backend integration point**: it is the only crate that imports `drawkov-core`, instantiates the engine, registers IPC commands, and starts the MCP server. Works in **two slices**: a compiling skeleton in Phase 1, full wiring in Phase 4. (One owner across both phases — no other agent writes `src-tauri/src/**`.)

## Scope (exclusive)
- `src-tauri/Cargo.toml`
- `src-tauri/build.rs`, `src-tauri/tauri.conf.json`
- `src-tauri/capabilities/**`, `src-tauri/icons/**`
- `src-tauri/src/**`

Non-goals: no library logic (lives in the `drawkov-*` crates); no frontend. The Cross-Phase Integration Review (Phase 5) is **orchestrator-owned**, not this agent.

## Tasks

### Phase 1 — Skeleton
- [ ] **TASK-120** — Tauri app crate skeleton
  - **Depends on:** TASK-101 (workspace manifest)
  - **Outputs:** `src-tauri/Cargo.toml` (package `drawkov`, deps: `tauri` 2 + `tauri-build`, `drawkov-model` (path), `tokio`; other `drawkov-*` deps added in Phase 4), `build.rs`, `tauri.conf.json` (productName Drawkov, `build.devUrl = "http://localhost:1420"`, `build.frontendDist = "../dist"`, window config), `capabilities/default.json`, placeholder `icons/`, `src/main.rs` + `src/lib.rs` with a minimal `run()` launching an empty Tauri window.
  - **Acceptance:** `cargo check -p drawkov` green; `cargo tauri dev` opens an empty window (manual, optional at this gate).

### Phase 4 — Wiring
- [ ] **TASK-420** — Engine bootstrap & shared state
  - **Depends on:** drawkov-core, drawkov-persistence complete (Phase 2)
  - **Outputs:** `src/state.rs` — construct `Arc<RwLock<Document>>`, revision `AtomicU64`, the MPSC command channel, spawn the **single applier thread** (from `drawkov-core`), build the concrete `CommandSink`, open `drawkov-persistence::Db`, load `Settings`. Hold all in Tauri `State`.
  - **Acceptance:** app boots with a default document; applier thread alive; settings loaded.
- [ ] **TASK-421** — Human IPC commands
  - **Depends on:** TASK-420; IPC names from `drawkov-model::ipc`
  - **Outputs:** `src/ipc/*.rs` — a `#[tauri::command]` per `CMD_*`: deserialize payload → `CommandSink::submit(Actor::Human, cmd, None)` → return `Receipt`/`CoreError`. Document lifecycle commands (new/open/save/save-as/close, recent list) calling `drawkov-format-native`/`-interop`. Emit `doc-updated`/`timeline-updated` events on the applier's update channel (coalesced per frame).
  - **Acceptance:** authored integration test (Rust) drives a few commands through the real sink and asserts buffer/revision changes; events emitted.
- [ ] **TASK-422** — MCP server task (no FS handle)
  - **Depends on:** drawkov-mcp, drawkov-security complete (Phase 3/2); TASK-420
  - **Outputs:** `src/mcp_server.rs` — on UI enable (G-01): generate token (`drawkov-security`), build `DrawkovMcp` state injecting `CommandSink` + `Arc<RwLock<Document>>` + `AuditSink` + `ConsentStore` (**explicitly no `io` dependency / no FS handle**), call `drawkov_mcp::build_service(...)`, bind an axum server on `127.0.0.1:<port>` (random/fixed per settings), spawn on the Tauri tokio runtime. Disable → drop the server (port closed). Expose token + `/mcp` URL + config block to the UI once.
  - **Acceptance:** authored test: server starts, `/mcp` reachable on loopback only; disabling closes the port; the `DrawkovMcp` constructor takes no FS/path argument (compile-enforced seam).
- [ ] **TASK-423** — Auto-save, crash recovery, panic
  - **Depends on:** TASK-420; drawkov-format-native, drawkov-security
  - **Outputs:** `src/lifecycle.rs` — periodic auto-save (interval from settings) via atomic temp→rename to a recovery slot; on startup detect an unclean recovery slot and offer restore (F-D4); `CMD_PANIC` handler → `drawkov-security` revoke client (<1 s) + `drawkov-core` rollback of that client's patches + audit `panic` entry.
  - **Acceptance:** authored test: simulated kill leaves a restorable recovery file (loss ≤ interval); panic command reverts AI patches deterministically and writes an audit entry.
- [ ] **TASK-424** — Consent bridge & settings commands
  - **Depends on:** TASK-420, TASK-422; drawkov-security, drawkov-persistence
  - **Outputs:** `src/ipc/governance.rs` — commands for consent grant/deny/revoke, RO↔RW escalation, audit query (from persistence), settings get/set (persisted, applied on restart), privacy-notice acknowledgement. Emit `consent-request` to the UI on first `initialize` of an unconsented client.
  - **Acceptance:** authored test: unconsented client blocked; grant enables tools; revoke cuts in <1 s; settings persist across a simulated restart.
- [ ] **TASK-425** — Final dependency wiring in `Cargo.toml`/`lib.rs`
  - **Depends on:** all backend crates complete
  - **Outputs:** add path deps for `drawkov-core`, `-render`, `-mcp`, `-format-native`, `-format-interop`, `-persistence`, `-security`, `-macros`; register all commands in `tauri::Builder::invoke_handler`; wire managed state.
  - **Acceptance:** `cargo build -p drawkov` green; all IPC commands registered (no name typos vs `ipc.rs`).

## Phase Gates
- **Before Phase 1:** TASK-101 done (workspace exists).
- **Before Phase 4:** all Phase 2 + Phase 3 backend crates compile in isolation (their gates met).
- **Exit Phase 4:** `cargo build -p drawkov` green; app boots, MCP toggle works, IPC + lifecycle wired. (End-to-end verification is the orchestrator's Phase 5.)
