# Repository Guidelines

## Project Overview

**Drawkov** (`com.drawkov.app`) is a desktop pixel-art editor built with **Tauri 2** that doubles as a **local MCP server**: AI agents can drive the canvas through MCP tool calls while a human edits in the same window. The frontend is **Svelte 5 + TypeScript + Vite**; the backend is a **Rust workspace** of 10 domain crates plus the Tauri app crate.

The defining architectural seams are:
- **Single source of truth** — `drawkov-model` defines every shared type, the `Command` enum, and the `CommandSink`/`DocRead` traits; mirrored byte-for-byte in TypeScript (`src/lib/contract/`).
- **Single writer** — one applier thread in `drawkov-core` owns the live `Document`; all mutations flow through an MPSC queue, every other crate reads via trait objects.
- **No filesystem in MCP** — `drawkov-mcp` depends only on trait objects (never on `drawkov-core` or `drawkov-format-*`), enforced at compile time.

These seams let the model crates build and test independently and are the reason the codebase parallelizes cleanly. Do not violate them.

## Architecture & Data Flow

### Mutation path (UI or MCP → screen)
1. A user gesture (canvas pointer, keyboard, panel click) or an MCP tool call produces a `Command`.
2. The UI submits via `invoke(CMD_SUBMIT_COMMAND, …)` → `src-tauri/src/ipc/dispatch.rs::submit_command` (`Actor::Human`). MCP clients submit as `Actor::MCP(client_id)`.
3. The applier thread in `drawkov-core` applies the command exclusively, records an invertible history patch, and bumps a monotonic `Revision`.
4. The backend emits `EVT_DOC_UPDATED` / `EVT_TIMELINE_UPDATED` (incremental dirty-rect cel patches or full reload).
5. Frontend event listeners (`src/lib/ipc/events.ts`) mutate Svelte 5 `$state` stores.
6. `$effect`s in `App.svelte` push changes into the WebGL2 renderer + overlay canvas, repainting.

Clipboard, undo/redo, selection truth, and history all live in the backend; the frontend only mirrors selection + in-flight gesture state for previews.

### Backend layering
```
drawkov-model  (contracts: types, Command, traits, errors, DTOs — no runtime deps)
   │
   ├─ drawkov-core        (single-writer applier, engine, history, ops, validate)
   ├─ drawkov-render      (CPU compositor, PNG/GIF/spritesheet, grid text, onion)
   ├─ drawkov-persistence (SQLite: settings, recents, macros, audit — WAL mode)
   ├─ drawkov-security    (tokens, consent RO/RW, capability matrix, rate limit, host/origin)
   └─ drawkov-macros      (record + deterministic replay via CommandSink only)
        │
   render + security ──► drawkov-mcp            (rmcp server, 30+ tools, axum + tower guard)
   model ─────────────► drawkov-format-native  (.drawkov zip, PNG/GIF, palettes)
   model ─────────────► drawkov-format-interop (.ora, .aseprite)
        │
   all ──────────────► drawkov (Tauri app: IPC, MCP lifecycle, autosave, crash recovery)
```
`drawkov-testkit` sits beside these as a dev-dependency (fixtures, scenario harness, perf KPI probes, scripted MCP client). No dependency cycles exist.

## Key Directories

| Path | Purpose |
|------|---------|
| `src/` | Svelte frontend. `App.svelte` (~1800 lines) is the root + pointer/keyboard router. |
| `src/lib/store/*.svelte.ts` | Five Svelte 5 `$state` stores: `document`, `view`, `selection`, `pixelCache`, `governance`. |
| `src/lib/contract/` | TS mirror of `drawkov-model`: `ipc.ts` (CMD_*/EVT_* constants), `model.ts` (DTOs/enums). |
| `src/lib/ipc/` | Tauri bridge: `commands.ts` (typed `invoke` wrappers), `events.ts` (listeners), `dialogs.ts`. |
| `src/lib/tools/` | Class-based tool handlers (pencil, eraser, bucket, line, rect, ellipse, curve, select, move, transform) + geometry helpers (`bresenham.ts`, `rasterizeShape.ts`, `selectionMask.ts`, `deform.ts`). |
| `src/lib/render/` | `Renderer` (WebGL2 + Canvas2D fallback), `overlay.ts`, compositor, textures, playback, onion, shaders. |
| `src/lib/panels/` | PascalCase Svelte components by area: `tools/`, `layers/`, `timeline/`, `palette/`, `governance/`, `shell/`, `shortcuts/`. |
| `src/lib/shortcuts/` | `actions.ts` (action registry + `buildKeyMap`), `keys.ts` (`eventToKey`). |
| `src-tauri/src/` | Tauri app: `lib.rs` (builder/setup), `state.rs` (`AppState`), `ipc/` (command handlers), `mcp_server.rs`. |
| `src-tauri/crates/` | The 10 Rust workspace crates (`drawkov-*`). |
| `src-tauri/tests/` | Backend integration tests (IPC, governance, lifecycle, e2e MCP). |
| `fixtures/` | Versioned test data for integration/perf/golden tests (see `fixtures/README.md`). |
| `scripts/traceability.py` | Requirements traceability gate (F-/M-/G- refs). |
| `plans/` | Implementation plan + per-agent task specs + completion reports. |

## Development Commands

**Package manager is `pnpm`. CI uses Node 20.** Do not introduce `npm`/`yarn` lockfiles.

### Frontend (`package.json`)
```bash
pnpm install            # install deps (CI uses --frozen-lockfile)
pnpm dev                # Vite dev server on http://localhost:1420 (frontend only)
pnpm build              # vite build → dist/
pnpm preview            # preview built frontend
pnpm check              # svelte-check --tsconfig ./tsconfig.json (type validation)
pnpm test               # vitest run (single-pass)
```

### Full desktop app (Tauri)
```bash
cargo tauri dev         # runs beforeDevCommand=pnpm dev, then the Tauri shell
cargo tauri build       # runs beforeBuildCommand=pnpm build, produces installers
```

### Backend (Rust workspace, run from repo root)
```bash
cargo build --workspace
cargo test  --workspace                 # or: cargo test -p <crate-name>
cargo clippy --workspace -- -D warnings  # CI treats warnings as errors
cargo fmt --all --check                  # CI enforces formatting
```

### Fixtures, traceability, perf
```bash
cargo run -p drawkov-testkit --bin gen-fixtures -- --out fixtures/   # regenerate JSON fixtures
python3 scripts/traceability.py --specs specs.md                     # warns (no-op) if specs.md absent
cargo test -p drawkov-testkit kpi_gate    -- --ignored --test-threads=1  # perf KPI gate (manual)
cargo test -p drawkov-testkit throughput  -- --ignored --test-threads=1
```

## Code Conventions & Common Patterns

### Rust
- **Crate naming:** `drawkov-*`, kebab-case. Edition 2021. Types `PascalCase`; modules grouped by concern (`ops/pixels.rs`, `tools/draw.rs`).
- **Command names** are `snake_case` in JSON and match the Tauri handler function names (`draw_pixel`, `set_layer_opacity`).
- **Errors:** `CoreError` (7 variants: `InvalidParams`, `Unauthorized`, `Forbidden`, `RateLimited`, `StaleRevision`, `LockedLayer`, `NotFound`) maps to stable JSON-RPC codes (-32602…-32006). The app wraps with `IpcError` (`From<CoreError>` preserves the code). Use `thiserror`; reserve `-32603` for internal errors.
- **Concurrency:** mutations only via the MPSC queue + single applier thread; reads via `DocRead` snapshots (never hold a lock past the call). The active engine is swapped atomically with `ArcSwap` on new/open document — keep long-lived handles (`AppCommandSink`, `AppDocRead`) stable and forwarding.
- **Cross-crate boundaries are trait objects** (`CommandSink`, `DocRead`, `AuditSink`). New backend capability that MCP must reach → expose it through a trait, never by importing `drawkov-core` into `drawkov-mcp`.
- **Pixel storage:** `PixelBuffer` is sparse 16×16 tiles in a `HashMap`, copy-on-write via `Arc`. Empty regions allocate nothing — preserve this; never densify a full canvas.
- **Validation rejects, never clamps** (out-of-bounds coords, mismatched color mode, locked layers, oversized batches are errors).

### TypeScript / Svelte
- **Svelte 5 runes only:** `$state`, `$derived`, `$effect`, `$props`. State lives in `.svelte.ts` store modules, not in `.svelte` component locals. No SvelteKit — plain Vite client mount in `src/main.ts`.
- **Components are PascalCase** `.svelte` files under `src/lib/panels/<area>/`; pure logic helpers are sibling `.ts` files (e.g. `layers.ts`, `palette-ops.ts`, `timeline.ts`).
- **Never call `invoke` ad hoc.** Go through the typed wrappers in `src/lib/ipc/commands.ts`, and always reference command/event names via the `CMD_*`/`EVT_*` constants in `src/lib/contract/ipc.ts`.
- **The TS contract mirrors `drawkov-model` exactly.** When you add or change a `Command` variant, DTO, enum, or IPC name in Rust, update `src/lib/contract/` in the same change — divergence here is the canonical source of integration bugs.
- **Tools** implement the `ToolHandler` interface (`onPointerDown/Move/Up` returning `Command[]`, plus optional `getPreview`/`getStrokePreview`/`getSelectionPreview`/`cancel`/`takeSelectionResult`). Register metadata in `src/lib/tools/registry.ts`. `move`, `transform`, and `pan` are shell-handled in `App.svelte` (their tool classes are no-ops).
- **Keyboard shortcuts** are data-driven: add a `ShortcutAction` (id like `tool.pencil`, `option.filled`, `transform.flip_h`) to `src/lib/shortcuts/actions.ts`; resolution is `eventToKey()` → `buildKeyMap(overrides)` → action id. User overrides persist in `governance.settings.keybindings`.
- **Rendering:** the `Renderer` (`src/lib/render/renderer.ts`) is Tauri-free and driven entirely by method calls + data buffers; previews (brush cursor, live stroke, selection marquee, move ghost, transform handles) are drawn on a transparent overlay canvas via `renderOverlay`. TS strict mode is on (ES2022, `moduleResolution: Bundler`, `$lib` alias → `src/lib`).

## Important Files

- `src-tauri/src/main.rs` → `drawkov_lib::run()`; `src-tauri/src/lib.rs` is the real entry (Tauri builder, `generate_handler!`, DB open, `init_app_state` blank engine, autosave + crash-recovery tasks).
- `src-tauri/src/state.rs` — `AppState` (ArcSwap engine, sinks, DB, consent store, rate limiter, MCP handle, token persistence).
- `src-tauri/src/ipc/dispatch.rs` — the single `submit_command` mutation entry point.
- `src-tauri/crates/drawkov-model/src/{command.rs,model.rs,api.rs,error.rs}` — the contract canon.
- `src-tauri/crates/drawkov-core/src/{engine.rs,applier,history,ops/}` — the single-writer engine.
- `src-tauri/crates/drawkov-mcp/src/{server.rs,transport.rs,resources.rs}` — MCP tools, tower guard, `canvas://*` resources.
- `src/App.svelte` — root layout, pointer/keyboard routing, store↔renderer effects.
- `src/lib/contract/`, `src/lib/ipc/`, `src/lib/store/` — the FE contract + bridge + state spine.
- Config: `Cargo.toml` (workspace), `src-tauri/Cargo.toml` (app crate + features), `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json`, `vite.config.ts`, `vitest.config.ts`, `tsconfig.json`, `.omp/mcp.json`.

## Runtime / Tooling Preferences

- **Frontend runtime:** Node 20 + **pnpm** (single-root `pnpm-workspace.yaml`). Vite 6, Svelte 5, TypeScript 5, vitest 2.
- **Backend:** Rust stable, edition 2021, workspace `resolver = "2"`, release profile `lto = true`. Key deps: `tauri@2`, `rmcp@1.8.0` (MCP), `axum@0.8` + `tower`/`tower-http` (HTTP), `tokio@1` (full), `serde`/`serde_json`/`schemars`, `rusqlite@0.40` (bundled SQLite), `thiserror@2`, `arc-swap`, `parking_lot`, format crates (`image`, `gif`, `zip`, `quick-xml`, `asefile`), crypto (`sha2`, `base64`, `subtle`).
- **Tauri config:** `beforeDevCommand=pnpm dev`, `beforeBuildCommand=pnpm build`, `devUrl=http://localhost:1420`, `frontendDist=../dist`; frameless 1400×900 main window. Capabilities (`capabilities/default.json`) grant core window controls + `dialog:allow-open`/`allow-save`.
- **MCP:** local Streamable-HTTP server with Bearer auth (`.omp/mcp.json` points at `http://127.0.0.1:33135/mcp`). The guard layer checks host → origin → bearer → consent → capability → payload size → rate limit, in that order.

## Testing & QA

- **Backend:** Rust built-in `#[test]` — inline `#[cfg(test)]` modules per crate (~407 unit tests) plus integration tests in `src-tauri/tests/` (`ipc_integration.rs`, `governance_test.rs`, `lifecycle_test.rs`, `mcp_server_test.rs`, `e2e_mcp_scenario.rs`). Run `cargo test --workspace` or scope with `-p <crate>`.
- **Frontend:** **vitest** in **jsdom** (`vitest.config.ts` sets `resolve.conditions: ['browser']` for client-side Svelte 5). ~540 tests across `src/App.test.ts` and `src/lib/**/*.test.ts`. Tauri IPC is mocked via `vi.hoisted` (`@tauri-apps/api/core` `invoke`, `@tauri-apps/api/event` `listen`, `@tauri-apps/plugin-dialog`) returning safe empty responses. Run `pnpm test`; type-check with `pnpm check`.
- **Test behavior, not plumbing.** Existing tests assert logic (Bresenham gap-filling, batch atomicity, OOB rejection, revision monotonicity, consent escalation, panic→rollback determinism), not default config values. Match that style; never weaken a test to make code pass.
- **Fixtures** (`fixtures/`) are consumed by the scripted MCP client and perf harness. JSON fixtures are regenerable (`gen-fixtures`); binary goldens (`.ora`, `.aseprite`, PNG) require manual capture (tracked separately).
- **Performance KPIs (p95 contract):** `draw_pixel` < 5 ms, `set_pixels(1000px)` < 20 ms, `grid(32²)` < 10 ms, `grid(256²)` < 100 ms, `preview(256²)` < 120 ms, animation ≥ 60 FPS, cold start < 2 s, idle RAM < 200 MB. Verified by the manual `kpi_gate`/`throughput` testkit jobs.
- **CI** (`.github/workflows/ci.yml`, matrix ubuntu/windows/macos) is the canonical gate and runs on push/PR: Rust `build`/`test`/`clippy -D warnings`/`fmt --check`, frontend `install --frozen-lockfile`/`build`/`check`/`test`, plus the traceability check. The `scripted-client` (MCP integration, headless via Xvfb) and `perf-runner` jobs are manual `workflow_dispatch` only. Before declaring work done, run the matching local commands above for the areas you touched.
