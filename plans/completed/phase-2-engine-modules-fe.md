# Phase 2: Core Engine, Backend Modules, Frontend Features — Completion Report

**Completed**: 2026-06-27
**Plan file**: plans/IMPLEMENTATION_PLAN.md

## Tasks Executed (11 parallel agents, all ✅)

### Backend crates (each `cargo check -p` + `cargo test -p` green in isolation)
- **drawkov-core** (slice A) — Engine, single-writer MPSC queue + applier thread, AtomicU64 revision, invertible-patch history (undo/redo global + per-actor, panic rollback), pixel ops (DrawPixel/SetPixels-atomic/Erase/ClearLayer) + applier validation; impls CommandSink+DocRead. 31 tests. Perf benches: draw_pixel p95 ~20µs (<5ms target), set_pixels 1000px ~1.1ms (<20ms). Phase-3 command variants routed to `apply_unsupported` (exhaustive match).
- **drawkov-render** — CPU compositor (8 blend modes + opacity/visibility/group propagation), onion-skin, `canvas://grid` text (64×64 cap), preview PNG, spritesheet. 47 tests. Indexed PixelBuffer encoding `[idx_lo,idx_hi,0,255]` (matches core).
- **drawkov-persistence** — SQLite (settings/recent/macros/ai_action_log) + idempotent migrations; impl AuditSink; retention rotation. 33 tests.
- **drawkov-security** — token (CSPRNG≥128b, constant-time verify, TTL/rotate), client-id, ConsentStore (<1s revoke), capability check, weighted rate-limiter, Host/Origin. 43 tests. Published guard call-order for Phase 3 MCP.
- **drawkov-macros** — recorder + replay via CommandSink (recording double, no core dep) + import/export. 23 tests.

### Frontend feature modules (each `vitest` green in isolation)
- **fe-render** (`src/lib/render`) — WebGL2 renderer + Canvas2D fallback, view math, cel tiles + dirty-rect, GLSL compositor (8 blend modes, GPU twin of drawkov-render), onion + playback. 69 tests.
- **fe-edit** (`src/lib/tools`, `panels/tools`) — toolbar + pencil/eraser/bucket/pipette/line/rect/ellipse/curve/select/transform + brush settings → Command builders. 114 tests.
- **fe-color** (`src/lib/color`, `panels/palette`) — color convert, picker, recents, palette panel. 126 tests.
- **fe-layers** (`panels/layers`) — layer CRUD/opacity/blend/visibility/lock/groups/merge. 45 tests.
- **fe-anim** (`panels/timeline`) — frame strip, duration, playback, tags, onion, link-cel. 45 tests.
- **fe-gov** (`panels/governance`) — server control, consent dialog, audit viewer, panic, settings, privacy. 67 tests.

## Integration fixes (orchestrator, central)
1. **SetPixels** named-field shape already aligned in P1; verified.
2. **DrawRect/DrawEllipse** Rust conformed to TS wire shape (`from/to/filled`, `center/rx/ry/filled`).
3. **renderer.ts** ImageData ArrayBuffer typing cast (svelte-check error).
4. **ColorPicker** canvas refs → `$state()` (svelte-check warnings).
5. **fe-gov** added `vitest.config.ts` + tweaked `svelte.config.js` for Svelte 5 jsdom component tests (cross-cutting; verified coherent).
6. **Contract gaps → 5 new commands added** (model + ipc + TS): SetLayerVisible, SetLayerLocked, DuplicateLayer, SetLayerGroup, ReorderFrame — required for F-L1/F-L2/F-L4/F-A1. Core handles them in Phase 3; FeShell wires FE callbacks in Phase 4.
7. **Command contract reconciliation (oracle)** — 14 Rust↔TS variants made byte-compatible on the wire (select_region, move_selection signed dx/dy, copy, paste, new_layer, reorder_layer z_order, set_blend_mode blend_mode, merge_layer down, remap_palette mapping[], frame ops index, set_onion_skin prev/next, link_cel linked_frame). Added a Rust wire-keys test.

## Gate (all green)
- `cargo check --workspace` → OK
- `cargo test --workspace` → 232 passed (model now 55 incl. wire-keys test)
- `pnpm check` → 263 files, 0 errors, 0 warnings
- `pnpm build` → dist/ produced
- `pnpm test` → 27 files, 466 tests passed

## Notes for Phase 3 / 4
- Core Phase-3 must implement the applier arms now routed to `apply_unsupported`, INCLUDING the 5 new commands; the canonical command shapes are final (see command-contract reconciliation).
- Core flagged: history `PixelPatch` only captures pixels; Phase-3 metadata ops (layer/frame/palette) need a richer patch (recommend `PatchKind` enum).
- Phase-4 FeShell: wire fe-layers callbacks (onVisibilityToggle/onLockToggle/onAssignGroup) and frame reorder to the new commands; map z_order↔index as needed.
- Phase-4 wiring API from Core: `start_engine(doc, history_limit) -> (engine, sink, updates)`, `engine.snapshot()/doc_arc()/revision_arc()`, `sink.rollback_actor(...)`.
- MCP guard order (from Security): Host → Origin → Bearer → consent → capability → payload-size → rate-limit; audit Denied on reject.
