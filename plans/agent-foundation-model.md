# Agent: foundation-model

Owns the foundation Rust crate `drawkov-model` (data model + all cross-module contracts) and the Cargo workspace manifest. Everything else in the backend depends on this crate, so it MUST be correct and complete before Phase 2.

## Scope (exclusive)
- `/Cargo.toml` (virtual workspace manifest)
- `src-tauri/crates/drawkov-model/**`

Non-goals: no engine logic (queue/applier/history live in `drawkov-core`); no I/O; no rmcp types. This crate is plain data + trait definitions + (de)serialization only.

## Tasks

### Phase 1
- [ ] **TASK-101** — Workspace manifest `/Cargo.toml`
  - **Depends on:** (none)
  - **Outputs:** virtual `[workspace]` with `members = ["src-tauri", "src-tauri/crates/*"]`, `resolver = "2"`, and `[workspace.dependencies]` pinning: `rmcp = { version = "1.8.0" }`, `tauri = "2"`, `tokio = { version="1", features=["full"] }`, `axum` (version matching rmcp 1.8's http stack), `serde`/`serde_json`, `schemars` (match rmcp), `thiserror`, `uuid = { version="1", features=["v4","serde"] }`, `image = "0.25"`, `rusqlite = { version="0.32", features=["bundled"] }`, `zip = "2"`, `quick-xml`, `asefile`, `getrandom`, `subtle`, `sha2`, `base64`, `arc-swap`, `chrono`, `gif`.
  - **Acceptance:** `cargo metadata` resolves; glob member list does not error with no crates yet present.
- [ ] **TASK-102** — `drawkov-model` crate skeleton
  - **Depends on:** TASK-101
  - **Outputs:** `src-tauri/crates/drawkov-model/Cargo.toml` (deps: serde, serde_json, schemars, thiserror, uuid, chrono), `src/lib.rs` declaring modules `ids, model, command, api, error, capability, audit, settings, macro_def, ipc`.
  - **Acceptance:** `cargo check -p drawkov-model` green.
- [ ] **TASK-103** — Core scalar/id types (`ids.rs`)
  - **Depends on:** TASK-102
  - **Outputs:** `Revision=u64`, `Coord{x:u32,y:u32}`, `ColorMode{Rgba,Indexed}`, `Color{Rgba(u8,u8,u8,u8),Index(u16)}` with `parse(s:&str, mode:ColorMode)->Result<Color,CoreError>` (hex `#RRGGBB[AA]` case-insensitive default alpha FF; or int index), `BlendMode` enum (normal/multiply/screen/overlay/add + the set named in F-L3), `Actor{Human, Ai(String)}`, `TagDirection{Forward,Reverse,PingPong}`.
  - **Acceptance:** unit tests authored: hex parse round-trips, bad format → `InvalidParams`, index parse honors mode, out-of-mode color rejected. (§3.9)
- [ ] **TASK-104** — Plain data model (`model.rs`)
  - **Depends on:** TASK-103
  - **Outputs:** `Document, Layer, Frame, FrameTag, Cel, Palette, PixelBuffer` exactly as in the master plan Interface Contracts. `PixelBuffer` is **sparse / copy-on-write tile storage** with `get/set/dims/iter_nonempty/clone_region` and `serde`. All structs `serde`-(de)serializable. Provide read accessors; mutation methods exist but the doc-comment states the live instance is owned solely by the core applier.
  - **Acceptance:** unit tests: empty buffer is memory-cheap (sparse), set/get round-trips, `clone_region` correctness; serde round-trip of a small `Document`.
- [ ] **TASK-105** — Command contract (`command.rs`)
  - **Depends on:** TASK-103
  - **Outputs:** the full `Command` enum (every variant listed in the master plan, covering F-02..F-06, F-L1..F-L5, F-C1..F-C5, F-A1..F-A6, M-02..M-13, M-16, plus `Undo`/`Redo`). `#[derive(Serialize, Deserialize, Clone)]`. Document that batch `SetPixels` caps at 100 000 entries (validated downstream).
  - **Acceptance:** serde round-trip for each variant; a `cost_px_ops()->u64` helper returns the weighted cost (1/pixel, surface for fill/shape) for the rate-limiter.
- [ ] **TASK-106** — Core seam traits + DTOs (`api.rs`)
  - **Depends on:** TASK-104, TASK-105
  - **Outputs:** `Receipt`, `CommandSink` trait, `DocRead` trait, and read DTOs `DocInfo, LayerInfo, FrameInfo, PaletteInfo` (plain data) exactly as in the master plan.
  - **Acceptance:** `cargo check -p drawkov-model`; trait objects (`dyn CommandSink`, `dyn DocRead`) are object-safe (compile a `fn _f(_:&dyn DocRead, _:&dyn CommandSink){}`).
- [ ] **TASK-107** — Error contract (`error.rs`)
  - **Depends on:** TASK-102
  - **Outputs:** `CoreError` enum (InvalidParams/Forbidden/Unauthorized/RateLimited/StaleRevision/LockedLayer/NotFound) with `thiserror` `Display`, and `jsonrpc_code()->i32` returning the stable codes (§6.8: -32602 etc.) plus a `kind_str()` for audit/logging.
  - **Acceptance:** unit test maps each variant to its documented code/string.
- [ ] **TASK-108** — Capability card (`capability.rs`)
  - **Depends on:** TASK-105
  - **Outputs:** `pub fn requires_rw(tool:&str)->bool` — the single centralized RO/RW table covering every MCP tool name (M-00..M-17). Read tools (`get_canvas_info`, `get_pixels`, resources, `list_macros`) → false; all mutating tools → true.
  - **Acceptance:** unit test asserts RO for the read set and RW for the write set; an unknown tool defaults to RW (deny-by-default).
- [ ] **TASK-109** — Audit, settings, macro, IPC contracts
  - **Depends on:** TASK-105, TASK-107
  - **Outputs:** `audit.rs` (`AuditEntry`, `AuditKind{ToolCall,ResourceRead,Consent,Panic,Denied}`, `AuditSink` trait); `settings.rs` (`Settings` DTO: port mode, autosave interval, feedback verbosity `region|full|diff`, default onion-skin, history limit); `macro_def.rs` (`MacroDef{name, commands:Vec<Command>}`); `ipc.rs` (all `pub const CMD_*: &str` IPC command names + event-name consts).
  - **Acceptance:** serde round-trips; `cargo check -p drawkov-model` green; doc-comment lists each IPC const so FoundationFrontend mirrors them exactly.

## Phase Gates
- **Before Phase 1:** none (first mover).
- **Exit Phase 1:** `cargo check -p drawkov-model` green; all contract types/traits present and documented; this crate is **frozen** for Phase 2 (a later contract gap is escalated to the orchestrator, not patched ad hoc by consumers).
