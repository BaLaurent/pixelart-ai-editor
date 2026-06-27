# Implementation Plan: Drawkov

> Desktop pixel-art editor (Tauri 2 + Rust + Svelte/TS) that is **also a local MCP server**: any MCP-compatible AI draws on the canvas via tool calls. Target product is the **complete** workshop from `specs.md` v2.0 — no MVP/phasing of scope. The phases below are a **build order**, not a reduction of scope.

## Overview

- **Goals**
  - A professional, complete pixel-art editor: tools, layers, animation (timeline/onion/tags/linked cels), color/palettes, pro formats (`.drawkov`/`.ora`/`.aseprite`/PNG/GIF/spritesheet), macros.
  - First-class MCP integration: a Streamable-HTTP MCP server exposing draw/structure/animation **tools**, hybrid windowed **resources** (`canvas://grid`, `canvas://preview.png`, metadata), a **prompt**, and macro tools.
  - A hardened security guard (token, consent, capability RO/RW, weighted rate-limit, audit, panic/rollback) — `127.0.0.1` is **not** a trust boundary.
  - Single source of truth for pixels (Document Core) with a single-writer command queue shared by human + AI; deterministic undo/redo/rollback.
- **Constraints**
  - MCP spec **2025-03-26**, JSON-RPC 2.0, transport **Streamable HTTP**, single endpoint `/mcp`. `rmcp` **pinned** behind an adaptation seam.
  - **One writer**: UI (Tauri IPC) and MCP both push plain-DTO commands into one MPSC queue consumed by one applier thread (§4.8). Monotonic revision per applied command.
  - **MCP module instantiated with NO FS handle** (structural invariant §6.1). All disk I/O via the I/O modules, triggered by human action or trusted auto-save.
  - Two exclusive document color modes (RGBA hex `#RRGGBB[AA]` | indexed int `0..N-1`), fixed at creation. Origin top-left, integer coords, **reject** out-of-bounds (no clamp) (§3.9).
  - Contractual p95 KPIs (§5.2): `draw_pixel` <5 ms, `set_pixels` 1000 px <20 ms, grid 32² <10 ms, grid 256² <100 ms, preview 256² <120 ms, animation ≥60 FPS, cold start <2 s, RAM idle <200 MB.
- **Tech stack**: Tauri 2.x · Rust (Cargo workspace) · TypeScript + Svelte 5 · WebGL2 (primary) / Canvas2D (fallback) · `rmcp` 1.8.0 (Streamable HTTP) · `rusqlite` (SQLite) · `image`/`zip`/`quick-xml`/`asefile` for formats.

---

## Research Summary

### Project state
- **Greenfield.** Repo contains only `specs.md`; no git, no scaffolding, no prior patterns. Toolchain present: `cargo`/`rustc`, `node 25`, `pnpm`, `bun`.

### rmcp (the architecture linchpin — source-verified)
- Pin `rmcp = "1.8.0"`, features `["server","transport-streamable-http-server","macros"]`.
- Streamable HTTP server: `rmcp::transport::streamable_http_server::tower::StreamableHttpService<S,M>` + `StreamableHttpServerConfig`, mounted on **axum** (`Router::new().nest_service("/mcp", svc)`). Single endpoint, JSON-or-SSE on the same endpoint, `Mcp-Session-Id` header.
- Server authoring: `ServerHandler` trait; `#[tool]`/`#[tool_router]`/`#[tool_handler]`/`#[prompt]` macros; tool input schemas via `schemars` + `Parameters<T>`.
- Guard inputs: request `http::request::Parts` (Host/Origin/Authorization) are accessible (extractor / extensions). Built-in `allowed_hosts`/`allowed_origins` give DNS-rebinding/Origin protection; the custom token/consent/capability/rate-limit guard is a **tower layer** in front of the service calling pure security functions.
- Error contract: `Err(McpError)` → JSON-RPC codes (`invalid_params`→-32602, `internal_error`→-32603, `method_not_found`→-32601, resource-not-found); `Ok(CallToolResult::error(...))` = graceful LLM-visible tool failure. **No native etag** → encode revision in resource content header / `_meta`.
- tokio-based; co-runs with the Tauri runtime.

### Formats (source-verified)
- `.aseprite`/.ase: binary, 128-byte header → frames → chunks (layer `0x2004`, cel `0x2005`/linked, tags `0x2018`, palette `0x2019`). Authoritative: `aseprite/aseprite docs/ase-file-specs.md`. Crate `asefile` reads; **writing is a hand-rolled chunk encoder**.
- `.ora` (OpenRaster v0.0.6): ZIP with `mimetype` (first, STORED, `image/openraster`), `stack.xml`, `data/layerN.png`, `Thumbnails/thumbnail.png`. Build with `zip`+`quick-xml`+`image`.
- `.drawkov` (native): ZIP (PNG per cel + `manifest.json`), atomic temp→rename.

### Crate choices (low-risk, pinned)
`image` 0.25 · `rusqlite` (bundled) · `getrandom`+`subtle`+`sha2`+`base64` · `zip` 2 · `quick-xml` · `schemars` (match rmcp) · `thiserror` · `uuid` · `arc-swap`/`parking_lot` · `gif`. Frontend: `svelte` 5 · `vite` 6 · `@tauri-apps/api` 2 · `vitest` 2 · WebGL2.

### Architecture seam (enables wide parallelism)
- A single foundation crate **`drawkov-model`** holds the **full plain data model** AND all cross-module contracts:
  data (`Document`, `Layer`, `Frame`, `FrameTag`, `Cel`, `Palette`, `PixelBuffer` [sparse/CoW], `Color`, `Coord`, `Revision`, `ColorMode`, `BlendMode`), the `Command` enum, the `CommandSink` write trait, the `DocRead` read trait, `CoreError` + stable JSON-RPC error codes, the per-tool `CapabilityCard`, `AuditSink`+`AuditEntry`, and `Settings`/`MacroDef`/`AuditEntry` DTOs, plus shared **IPC command-name constants**.
- **Consequence:** only the Tauri **app** crate imports `drawkov-core`. Every other backend crate (`render`/`io`/`mcp`/`macros`/`persistence`/`security`) compiles against `drawkov-model` traits and is handed concrete impls at app wiring time (this is the spec's "seam isolant le Core des types `rmcp`" / additive-modules principle, §4.2/§5.1).
- **Live state** = `Arc<RwLock<Document>>` + `AtomicU64` revision + an MPSC command channel. The core **applier thread is the sole writer**; readers take the read-lock. Other crates never receive `&mut Document` to the live instance (io constructs its own `Document` on import).
- **Validation split:** payload-size (≤8 MB), weighted rate-limit (2 000 000 px-op/s/client), and capability (RO/RW) are enforced **pre-queue** in mcp/security; bounds/color/lock/atomicity are enforced in the **core applier** and returned as structured `CoreError`, mapped to JSON-RPC by mcp.

---

## Dependency Graph

```mermaid
flowchart TB
    MODEL["drawkov-model<br/>(data + contracts) — P1"]

    CORE["drawkov-core<br/>(engine, queue, applier, history) — P2/P3"]
    RENDER["drawkov-render<br/>(CPU composite, grid, preview) — P2"]
    PERS["drawkov-persistence<br/>(SQLite) — P2"]
    SEC["drawkov-security<br/>(token, consent, guard) — P2"]
    MAC["drawkov-macros<br/>(record/replay) — P2"]

    MCP["drawkov-mcp<br/>(rmcp tools/resources/prompt) — P3"]
    FNAT["drawkov-format-native<br/>(.drawkov/PNG/GIF/sheet/palette) — P3"]
    FINT["drawkov-format-interop<br/>(.ora/.aseprite) — P3"]

    APP["src-tauri app<br/>(wiring, IPC, MCP task) — P1 skel / P4 wiring"]

    subgraph FE["Frontend (src/) — TS contract from P1"]
        FECON["lib/contract — P1"]
        FEREND["lib/render (WebGL2) — P2"]
        FEEDIT["panels/tools — P2"]
        FECOL["panels/palette — P2"]
        FELAY["panels/layers — P2"]
        FEANIM["panels/timeline — P2"]
        FEGOV["panels/governance — P2"]
        FESHELL["App/store/ipc — P4"]
    end

    TOOL["testkit/fixtures/CI — P4"]

    MODEL --> CORE & RENDER & PERS & SEC & MAC
    MODEL --> MCP & FNAT & FINT
    RENDER --> MCP & FNAT & FINT
    SEC --> MCP
    CORE --> APP
    MCP --> APP
    RENDER --> APP
    PERS --> APP
    SEC --> APP
    MAC --> APP
    FNAT --> APP
    FINT --> APP
    FECON --> FEREND & FEEDIT & FECOL & FELAY & FEANIM & FEGOV & FESHELL
    FEREND & FEEDIT & FECOL & FELAY & FEANIM & FEGOV --> FESHELL
    APP -.runtime.-> TOOL
    MCP -.runtime.-> TOOL

    classDef p1 fill:#1d3557,color:#fff
    classDef core fill:#2d6a4f,color:#fff
    class MODEL,FECON p1
    class CORE,MCP,APP core
```

**No cycles.** Every backend crate except `app` depends only on `drawkov-model` (+ `render` for the three P3 crates, + `security` for `mcp`). `app` is the only importer of `core`.

---

## Phases

Phases are **synchronization barriers**: all tasks in phase N complete before any task in phase N+1 starts. Tasks **within** a phase run in parallel (one writer per file).

### Phase 1 — Shared Contracts & Scaffolding ✅ COMPLETED
Produces every contract and a compiling empty workspace, so all later crates build in isolation.
- ~~**FoundationModel** → `drawkov-model` crate (full data model + all contracts) + workspace `/Cargo.toml`.~~ ✅
- ~~**FoundationFrontend** → frontend build config (`package.json`, Vite/Svelte/TS), `index.html`, `src/lib/contract/**` (TS DTOs mirroring the model + IPC command-name constants + error codes).~~ ✅
- ~~**AppShell (skeleton slice)** → `src-tauri/**` skeleton (compiling empty Tauri app, `tauri.conf.json`, `build.rs`).~~ ✅
- ~~**FeShell (stub slice)** → minimal `src/main.ts` + `src/app.css` so `pnpm build` passes (full wiring in Phase 4).~~ ✅

**Gate:** `cargo check --workspace` green (model + empty app); `pnpm install && pnpm build` (or `vite build`) green; `pnpm check`/`tsc --noEmit` green for the contract.

### Phase 2 — Core Engine, Backend Modules, Frontend Features (wide parallel) ✅ COMPLETED
All compile against `drawkov-model` (backend) or `src/lib/contract` (frontend).
- **Core (slice A)** → `drawkov-core`: buffers/document instance, MPSC queue + single applier thread, `AtomicU64` revision, history (invertible patches, undo/redo global + per-actor, panic rollback), pixel ops (`draw_pixel`, `set_pixels` atomic, `erase`, `clear_layer`), `get_pixels`, color-mode handling, applier-side validation (bounds/color/batch/lock), impl `CommandSink`+`DocRead`.
- **Render** → `drawkov-render`: CPU compositor (blend modes/opacity/visibility/groups), onion-skin overlay, `canvas://grid` text generator (windowed, header w/ revision+legend), `preview.png` bytes, spritesheet composite helper.
- **Persistence** → `drawkov-persistence`: SQLite schema + DAO (settings, recent projects, macros, `AI_ACTION_LOG`), audit append/query/rotation (30 d / 100 k).
- **Security** → `drawkov-security`: token (CSPRNG ≥128-bit, base64url, constant-time verify, TTL/rotation), `client_id` derivation, consent store (RO/RW, in-flight revoke), capability enforcement, weighted rate-limiter, Host/Origin checks, panic/revoke signaling.
- **Macros** → `drawkov-macros`: recorder (capture `Command` stream), replay via `CommandSink`, list/save/import/export via persistence DTOs.
- **FeRender** → `src/lib/render/**`: WebGL2 renderer (grid, zoom/pan, layer compositing, onion-skin, animation playback), Canvas2D fallback.
- **FeEdit** → `src/lib/panels/tools/**` + `src/lib/tools/**`: toolbar + tool interactions (pencil/eraser/bucket/pipette, line/rect/ellipse/curve, selection, transforms, brush settings) → emit Commands.
- **FeColor** → `src/lib/panels/palette/**` + `src/lib/color/**`: color picker (HSV/RGB/hex), recent colors, palette management UI.
- **FeLayers** → `src/lib/panels/layers/**`: layer panel (CRUD, opacity, blend, visibility, lock, groups, merge).
- **FeAnim** → `src/lib/panels/timeline/**`: timeline (frames, durations, tags, onion controls, playback).
- **FeGov** → `src/lib/panels/governance/**`: MCP toggle, consent dialog, RO/RW + escalation, audit viewer, panic button, settings, privacy notice.

**Gate:** each crate `cargo check -p <crate>` green in isolation; each FE slice builds + its `vitest` units authored; `cargo check --workspace` green.

### Phase 3 — MCP Server & File Formats (parallel; depend on `render`) ✅ COMPLETED
- **Mcp** → `drawkov-mcp`: `ServerHandler`, all draw/read tools (M-00..M-07), structure/animation/palette/macro tools (M-10..M-17), resources (M-08/M-09/M-14) with revision headers + `expected_revision`, prompt (M-15), axum `/mcp` mount + Streamable HTTP, **guard tower layer** calling `security`, JSON-RPC error mapping (§6.8). No FS handle, no `io`/`core` import.
- **FormatsNative** → `drawkov-format-native`: `.drawkov` (ZIP, atomic temp→rename), PNG import/export, GIF export, spritesheet + JSON, palette import/export (`.pal`/`.gpl`/`.ase`/PNG).
- **FormatsInterop** → `drawkov-format-interop`: `.ora` read/write, `.aseprite` read (`asefile`) + hand-rolled chunk write (documented subset).
- **Core (slice B)** → `drawkov-core` (same owner): layers (CRUD/opacity/blend/visible/lock/groups/merge), palette ops (set/index/remap), frames/tags/cels/linked-cels mutation, selection ops (select/move/copy/paste/delete), `expected_revision` enforcement on mutating commands.

**Gate:** `cargo check -p drawkov-mcp -p drawkov-format-native -p drawkov-format-interop` green; core feature-complete (`cargo check -p drawkov-core`).

### Phase 4 — Integration Wiring & Tooling (parallel; disjoint trees) ✅ COMPLETED
- **AppShell (wiring slice)** → `src-tauri/src/**`: instantiate core engine + applier thread; build `Arc<RwLock<Document>>` + revision + `CommandSink`; register Tauri IPC commands (human tools → queue) and update events; start the MCP server task (mcp + axum + security guard, **no FS handle**); auto-save loop + crash recovery (atomic write); document lifecycle (new/open/save/close); panic command → rollback; settings load via persistence; consent bridge UI↔security; privacy notice.
- **FeShell** → `src/main.ts`, `src/App.svelte`, `src/lib/store/**`, `src/lib/ipc/**`: app layout composing all panels; Svelte stores fed by backend update events; `invoke` wrappers + event listeners; mount the renderer.
- **Tooling** → `src-tauri/crates/drawkov-testkit/**`, `fixtures/**`, `.github/workflows/**`, `tests/**`: deterministic scripted MCP client (Streamable HTTP, no LLM), perf harness (≥100 ops/s ≥60 s; p95 probes), versioned fixtures (empty doc, 256²×10×20 perf doc, PNG/grid goldens, `.ora`/`.aseprite` reference files, valid/invalid batches, reference macros), multi-OS CI (build+test+perf gate), traceability-matrix check.

**Gate:** `cargo build --workspace` and `pnpm build` green; `cargo test --workspace` authored tests compile.

### Phase 5 (Final) — Cross-Phase Integration Review — ORCHESTRATOR-OWNED (no subagents) ✅ COMPLETED
The orchestrating agent runs this sequentially, holistically:
1. **Contract compliance** — for every type/trait/const in `drawkov-model` and `src/lib/contract`, verify each consuming crate/module imports and uses it correctly: `Command` variants all handled by the core applier; `DocRead`/`CommandSink` impls match; capability card covers every tool; IPC command names match between Rust handlers and TS wrappers; no unused or duplicated contracts.
2. **Export/import resolution** — `cargo check --workspace` and `tsc --noEmit` resolve with zero errors; confirm only `app` imports `drawkov-core`; confirm `drawkov-mcp` imports neither `drawkov-core` nor any `format-*` crate (no-FS seam).
3. **Dependency wiring** — applier thread started; MCP service mounted at `/mcp` with the guard layer; Tauri IPC commands registered; auto-save loop running; panic command wired to rollback; persistence opened; consent bridge connected; renderer mounted; every panel imported by `App.svelte`.
4. **Build verification** — clean `cargo build --release --workspace` + `pnpm build` + `cargo tauri build` (debug at minimum) with zero errors.
5. **Full test suite** — `cargo test --workspace` (unit + property + golden) and `vitest run`; the deterministic scripted-MCP-client integration scenarios (§10.5 automated gate) pass.
6. **Lint & type-check** — `cargo clippy --workspace -- -D warnings`, `cargo fmt --check`, `pnpm check`/`tsc --noEmit`, `pnpm lint` zero errors.
7. **Smoke check** — `cargo tauri dev` (or built binary) starts without crashing; enable MCP, run the scripted client end-to-end (draw + 4-frame walk anim), confirm live render, audit entries, panic rollback, and GIF/spritesheet export; verify no-FS invariant (no write syscalls from a tool path).

---

## Interface Contracts

All paths are repo-relative. Signatures are **intent examples** (exact field names may be refined by FoundationModel, but the shapes and names below are the contract every other agent codes against).

### `drawkov-model` (Phase 1 — FoundationModel) — `src-tauri/crates/drawkov-model/src/`

```rust
// ids.rs
pub type Revision = u64;
pub struct Coord { pub x: u32, pub y: u32 }          // top-left origin; integer; no clamp
pub enum ColorMode { Rgba, Indexed }
pub enum Color { Rgba(u8,u8,u8,u8), Index(u16) }     // parsed per active mode
pub enum BlendMode { Normal, Multiply, Screen, Overlay, Add, /* … */ }
pub enum Actor { Human, Ai(String) }                 // Ai(client_id)

// model.rs  — PLAIN DATA, serde. Live instance owned solely by core's applier.
pub struct Document { pub id: Uuid, pub name: String, pub width: u32, pub height: u32,
    pub color_mode: ColorMode, pub active_frame: usize, pub active_layer: usize,
    pub layers: Vec<Layer>, pub frames: Vec<Frame>, pub tags: Vec<FrameTag>,
    pub cels: Vec<Cel>, pub palette: Palette }
pub struct Layer { pub id: Uuid, pub z_order: i32, pub name: String, pub opacity: f32,
    pub blend_mode: BlendMode, pub visible: bool, pub locked: bool, pub group_id: Option<Uuid> }
pub struct Frame { pub id: Uuid, pub index: usize, pub duration_ms: u32 }
pub struct FrameTag { pub id: Uuid, pub name: String, pub from_frame: usize, pub to_frame: usize, pub direction: TagDirection }
pub struct Cel { pub id: Uuid, pub frame_id: Uuid, pub layer_id: Uuid,
    pub linked_cel_id: Option<Uuid>, pub buffer: PixelBuffer }
pub struct Palette { pub id: Uuid, pub name: String, pub indexed: bool, pub colors: Vec<[u8;4]> }
pub struct PixelBuffer { /* sparse / copy-on-write tiles */ }
impl PixelBuffer { pub fn get(&self, x:u32,y:u32)->Option<[u8;4]>; pub fn dims(&self)->(u32,u32); /* … */ }

// command.rs — THE write contract (UI, MCP, macros all build these)
pub enum Command {
    NewDocument { width:u32, height:u32, mode:ColorMode, palette:Option<Palette> },
    DrawPixel { layer:Option<usize>, at:Coord, color:Color },
    SetPixels { layer:Option<usize>, pixels:Vec<(Coord,Color)> },   // atomic, ≤100_000
    Erase { layer:Option<usize>, at:Coord },
    ClearLayer { layer:usize },
    DrawLine{..}, DrawRect{..}, DrawEllipse{..}, DrawCurve{..},
    FillBucket { layer:Option<usize>, at:Coord, color:Color },
    SelectRegion{..}, MoveSelection{..}, Copy{..}, Paste{..}, DeleteSelection{..},
    NewLayer{..}, DeleteLayer{..}, RenameLayer{..}, ReorderLayer{..}, SetActiveLayer{..},
    SetLayerOpacity{..}, SetBlendMode{..}, MergeLayer{..},
    SetPalette{..}, SetColorIndex{..}, RemapPalette{..},
    AddFrame{..}, DeleteFrame{..}, DuplicateFrame{..}, SetActiveFrame{..},
    SetFrameDuration{..}, SetOnionSkin{..}, AddFrameTag{..}, LinkCel{..},
    Undo, Redo,                                                    // actor-scoped at apply
}

// api.rs — the Core seam (core implements; render/mcp/macros/app consume)
pub struct Receipt { pub revision: Revision, pub affected: u64, pub history_id: Uuid }
pub trait CommandSink: Send + Sync {
    fn submit(&self, actor: Actor, cmd: Command, expected_revision: Option<Revision>)
        -> Result<Receipt, CoreError>;
}
pub trait DocRead {                                               // read-only view of live doc
    fn info(&self) -> DocInfo;                                    // dims, mode, counts, revision
    fn revision(&self) -> Revision;
    fn layers(&self) -> Vec<LayerInfo>;
    fn frames(&self) -> Vec<FrameInfo>;
    fn palette(&self) -> PaletteInfo;
    fn get_pixels(&self, x:u32,y:u32,w:u32,h:u32) -> Result<Vec<Color>, CoreError>;
    fn document(&self) -> &Document;                              // for compositor/exporter
}

// error.rs — stable JSON-RPC contract (§6.8)
pub enum CoreError { InvalidParams(String), Forbidden, Unauthorized, RateLimited,
    StaleRevision{ expected:Revision, actual:Revision }, LockedLayer, NotFound(String) }
impl CoreError { pub fn jsonrpc_code(&self) -> i32; }             // -32602, etc.

// capability.rs
pub fn requires_rw(tool: &str) -> bool;                           // single source of the RO/RW card

// audit.rs
pub struct AuditEntry { pub client_id:String, pub kind:AuditKind, pub tool_name:Option<String>,
    pub params:serde_json::Value, pub ts:DateTime<Utc>, pub reverted:bool }
pub trait AuditSink: Send + Sync { fn record(&self, e: AuditEntry); }

// settings.rs, macro.rs — DTOs (Settings, MacroDef{ name, commands:Vec<Command> })
// ipc.rs — pub const CMD_DRAW_PIXEL: &str = "draw_pixel"; … (shared with TS contract)
```

### `drawkov-render` (Phase 2 — Render) — `src-tauri/crates/drawkov-render/src/`
```rust
pub struct GridWindow { pub x:u32, pub y:u32, pub w:u32, pub h:u32 }   // w,h ≤ 64 (hard cap)
pub fn composite_frame(doc:&dyn DocRead, frame:usize, onion:Option<OnionOpts>) -> image::RgbaImage;
pub fn grid_text(doc:&dyn DocRead, win:GridWindow) -> String;          // header: dims, offset, revision, legend
pub fn preview_png(doc:&dyn DocRead, frame:usize) -> Vec<u8>;          // composite → PNG bytes (+revision header line)
pub fn spritesheet_image(doc:&dyn DocRead) -> (image::RgbaImage, SheetMeta);
```

### `drawkov-security` (Phase 2 — Security) — `src-tauri/crates/drawkov-security/src/`
```rust
pub struct Token(/* zeroizing bytes */);
pub fn generate_token() -> Token;                                     // CSPRNG ≥128-bit, base64url
pub fn verify_bearer(presented:&str, token:&Token) -> bool;          // constant-time (subtle)
pub fn derive_client_id(client_info:&ClientInfo) -> String;          // sha2
pub struct ConsentStore; // grant(client_id, Mode), revoke(client_id) [<1s], mode(client_id)
pub fn host_ok(host:Option<&str>, port:u16) -> bool;                 // 127.0.0.1:port exact
pub fn origin_ok(origin:Option<&str>) -> bool;                       // reject non-allowlisted browser origins
pub struct RateLimiter; // charge(client_id, px_ops:u64) -> Result<(), CoreError> (2_000_000/s)
pub enum Mode { Ro, Rw }
```

### `drawkov-persistence` (Phase 2 — Persistence) — `src-tauri/crates/drawkov-persistence/src/`
```rust
pub struct Db; // open(path)
impl Db {
  pub fn settings_get(&self,k:&str)->Option<String>; pub fn settings_set(&self,k:&str,v:&str);
  pub fn recent_list(&self)->Vec<RecentProject>; pub fn recent_push(&self,p:&RecentProject);
  pub fn macro_list(&self)->Vec<MacroDef>; pub fn macro_save(&self,m:&MacroDef); pub fn macro_delete(&self,name:&str);
  pub fn audit_query(&self, filter:AuditFilter)->Vec<AuditEntry>; pub fn audit_rotate(&self);
}
impl AuditSink for Db { fn record(&self, e:AuditEntry); }            // implements model::AuditSink
```

### `drawkov-macros` (Phase 2 — Macros) — `src-tauri/crates/drawkov-macros/src/`
```rust
pub struct Recorder; // start/stop, push(Command), into_macro(name)->MacroDef
pub fn play(sink:&dyn CommandSink, m:&MacroDef, actor:Actor) -> Result<(), CoreError>;
```

### `drawkov-format-native` / `drawkov-format-interop` (Phase 3) — both operate on `model::Document`
```rust
// native
pub fn write_drawkov(path:&Path, doc:&Document) -> io::Result<()>;   // atomic temp→rename
pub fn read_drawkov(path:&Path) -> io::Result<Document>;
pub fn import_png(path:&Path) -> io::Result<Layer/*+buffer*/>;
pub fn export_png(path:&Path, doc:&dyn DocRead, scale:u32) -> io::Result<()>;
pub fn export_gif(path:&Path, doc:&dyn DocRead) -> io::Result<()>;
pub fn export_spritesheet(path:&Path, doc:&dyn DocRead) -> io::Result<()>;   // + sidecar JSON
pub fn read_palette/write_palette(...) // .pal/.gpl/.ase/PNG
// interop
pub fn read_ora/write_ora(...); pub fn read_aseprite/write_aseprite(...);
```

### `drawkov-mcp` (Phase 3 — Mcp) — `src-tauri/crates/drawkov-mcp/src/`
```rust
pub struct DrawkovMcp { sink: Arc<dyn CommandSink>, doc: Arc<RwLock<Document>>,
    audit: Arc<dyn AuditSink>, consent: Arc<ConsentStore>, /* … */ }   // injected by app
pub fn build_service(state: DrawkovMcp, cfg: GuardConfig)
    -> axum::Router;                                                    // nest_service("/mcp", …) + guard layer
// tools return Result<CallToolResult, rmcp::ErrorData>; map CoreError::jsonrpc_code().
```

### Tauri IPC (Phase 1 names in `drawkov-model::ipc` + `src/lib/contract`; handlers Phase 4 AppShell; wrappers Phase 4 FeShell)
- Command names are shared constants. Human tool calls → `invoke(CMD_*, payload)` → app handler → `CommandSink::submit(Actor::Human, …)`.
- Backend → frontend events: `doc-updated` (revision + dirty rect), `timeline-updated`, `consent-request`, `audit-appended`.

### Frontend contract (Phase 1 — FoundationFrontend) — `src/lib/contract/`
- TS mirrors of `DocInfo`/`LayerInfo`/`FrameInfo`/`PaletteInfo`/`Color`/`Command` payloads, IPC command-name constants, JSON-RPC error codes, event-name constants. **Single source** the FE store + all panels import.

---

## Critical Path

`drawkov-model` (P1) → `drawkov-core` engine+history (P2) → `drawkov-core` layers/anim/palette (P3) → `src-tauri` app wiring (P4) → integration review (P5).

Parallel long pole: `drawkov-model` (P1) → `drawkov-render` (P2) → `drawkov-mcp` (P3) → app wiring (P4) → review (P5).

`drawkov-core` is the heaviest single crate and the central long pole; it is intentionally a **single owner** spanning P2–P3 for invariant coherence. Because only `app` (P4) imports it, its P3 work never blocks P3 peers (`mcp`/`format-*` compile against `drawkov-model`). Frontend feature work (6 agents) runs fully in parallel during P2 against the TS contract and is integrated by FeShell in P4.
