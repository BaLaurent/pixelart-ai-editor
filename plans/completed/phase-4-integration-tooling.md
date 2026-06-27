# Phase 4: Integration Wiring & Tooling — Completion Report

**Completed**: 2026-06-27
**Plan file**: plans/IMPLEMENTATION_PLAN.md

## Tasks Executed (3 parallel agents, all ✅)

### AppShell (wiring) — src-tauri/src/**
- `state.rs`: engine bootstrap via `start_engine`; **swappable engine** = `Arc<ArcSwap<EngineHandles>>` with `AppCommandSink`/`AppDocRead` wrappers so MCP + IPC transparently see the current document after open/new (no rewiring); persistence Db opened; Settings loaded.
- `ipc/*.rs`: **71 `#[tauri::command]` handlers == 71 CMD_* constants** (full coverage) — draw/edit/layer/palette/anim/selection/history/reads + document lifecycle (new/open/save/save-as/close/recent/import/export) via format crates + governance (consent/audit/settings/panic/privacy) + macros. fe-layers visibility/lock/group + frame-reorder callbacks mapped to the new commands.
- `mcp_server.rs`: on enable → generate token, build `DrawkovMcp` (injected sink/doc/audit/consent/rate/token/settings, NO FS arg), `build_service`, axum::serve on 127.0.0.1:port; disable drops the port.
- `lifecycle.rs`: atomic auto-save to recovery slot + crash-recovery detection; CMD_PANIC → security revoke (<1ms) + core rollback (Aggressive) + audit Panic.
- `event_watcher.rs`: drains the update channel (16ms), coalesces dirty rects, emits doc-updated/timeline-updated.
- **16 integration tests pass**; `cargo test --workspace` 406.

### FeShell (integration) — src/main.ts, App.svelte, lib/store/**, lib/ipc/**
- `lib/ipc/commands.ts` (typed invoke wrappers for every CMD_*), `events.ts` (EVT_* listeners → stores).
- Svelte-5-runes stores: document, selection, view, pixelCache (dirty-rect synced), governance.
- `App.svelte`: composes Toolbar/canvas/Layers/Timeline/Palette/ColorPicker/governance; mounts fe-render Renderer driven by stores; wires pointer→tool→onCommand→IPC; keyboard undo/redo; full panel→IPC mapping incl. layer visibility/lock/group, frame reorder, playback, onion.
- `pnpm check` 0 errors/0 warnings (277 files), `pnpm build` green (143KB), **`pnpm test` 540 passed** (74 new).
- Note: palette file-intent path uses `window.prompt` placeholder — Phase 5/polish: replace with `@tauri-apps/plugin-dialog` native dialog.

### Tooling — drawkov-testkit, fixtures, CI
- `drawkov-testkit`: Streamable-HTTP MCP client (Bearer + Mcp-Session-Id, JSON/SSE), reference scenario (16×16 char + 4-frame walk), perf harness with KPI probes (draw_pixel<5ms, set_pixels 1000<20ms, grid<10/100ms, preview<120ms) behind `#[ignore]`. **17 tests pass** (2 perf ignored).
- fixtures: empty doc, perf doc (256²×10×20), valid/invalid batches, reference macros (committed); golden PNG/grid + real .ora/.aseprite flagged as manual-capture TODO in fixtures/README.md.
- `.github/workflows/ci.yml`: 6 jobs (rust matrix build/test/clippy/fmt; frontend matrix; traceability warn-when-no-specs; fixtures; scripted-client + perf via workflow_dispatch). YAML validated.

## Gate (all green)
- `cargo build --workspace` → OK (all crates + the `drawkov` Tauri binary)
- `cargo test --workspace` → 406 passed (30 suites, 9 ignored = perf)
- `pnpm build` → green (183 modules)
- `pnpm check` → 277 files, 0 errors, 0 warnings
- `pnpm test` → 540 passed

## Notes for Phase 5
- Smoke check needs a way to drive the MCP scripted client against a running app: AppShell exposes MCP enable via IPC (UI), not a CLI flag — P5 can either drive via the UI/IPC or add a headless `--mcp-port/--mcp-token` entry (Tooling's scripted-client expects host+port+token).
- Real `cargo tauri build` / `tauri dev` smoke (window) is a manual/Wayland-dependent check; loopback `/mcp` reachability + scripted scenario is the automatable proof.
- Palette file dialogs use a `window.prompt` placeholder (functional but not native).
