# Phase 3: MCP Server & File Formats — Completion Report

**Completed**: 2026-06-27
**Plan file**: plans/IMPLEMENTATION_PLAN.md

## Tasks Executed (4 parallel agents, all ✅)

### drawkov-core (slice B) — every remaining command implemented
- Replaced ALL `apply_unsupported` arms (0 remaining): draw shapes (line/rect/ellipse/curve), fill bucket, selection (select/move/copy/paste/delete), layers (CRUD/opacity/blend/visible/lock/duplicate/group/merge-down), palette (set/index/remap), animation (frame CRUD/duration/onion/tag/link-cel/reorder), incl. the 5 new commands.
- Rich history `Patch` enum (Pixel / Meta / Compound) with full metadata snapshots → undo/redo/rollback work for non-pixel ops.
- Linked-cel propagation (writes routed to source cel via `linked_cel_id`); group_id storage; `expected_revision` enforced on mutating submits (StaleRevision{expected,actual}).
- **97 tests pass** (was 31 in Phase 2; all Phase-2 tests still green).

### drawkov-mcp — rmcp 1.8.0 MCP server
- ServerHandler (`#[tool_handler]`/`#[tool_router]`/`#[prompt_router]`), all draw/read/structure/anim/palette/macro tools, resources (canvas://grid|preview.png|layers|frames|palette) with revision headers + SSE notify, prompt `pixel_art_assistant`.
- `build_service(state, McpConfig) -> axum::Router`: StreamableHttpService + nest_service("/mcp") + tower guard layer (Host→Origin→Bearer→consent→capability→payload-size→rate-limit, audited Denied).
- **Seam preserved**: deps = model/render/security/macros only — NO drawkov-core, NO format crates; `DrawkovMcp::new(...)` takes no FS/path arg.
- **40 tests pass**. Documented exact rmcp 1.8.0 API (non-exhaustive builders, Annotated::new 2-arg, prompt_router string name, etc.).

### drawkov-format-native — 30 tests pass
- `.drawkov` ZIP (PNG per cel + manifest.json, atomic temp→rename), PNG import/export (scaled composite), animated GIF (per-frame durations), spritesheet PNG + sidecar JSON, palette I/O (.pal JASC/RIFF, .gpl, .ase swatch, PNG strip).

### drawkov-format-interop — 5 tests pass
- `.ora` read/write (mimetype STORED first, stack.xml via quick-xml, layer PNGs, thumbnail) and `.aseprite` read (asefile) + hand-rolled chunk write (documented subset: layer 0x2004, cel 0x2005 type1/2, tags 0x2018, palette 0x2019).
- Documented limits: ORA exports frame 0 only; asefile(image 0.24) vs our image 0.25 bridged via raw bytes; opacity baked by asefile on read.

## Integration notes (orchestrator)
- One-writer collision: FormatsNative wrote a temporary stub into format-interop/lib.rs to unblock its check; FormatsInterop's real implementation overwrote it (verified: lib.rs declares the real modules).
- flate2 added as a direct dep of format-interop (for aseprite type-2 cel zlib).

## Gate (all green)
- `cargo check --workspace` → OK (all 10 crates + app)
- `cargo test --workspace` → 373 passed (22 suites, 7 ignored = perf benches)
- MCP no-core/no-FS seam confirmed by Cargo.toml inspection.

## Notes for Phase 4
- **AppShell wiring**: construct core via `start_engine`; inject into `DrawkovMcp::new(sink, doc:Arc<dyn DocRead>, audit, consent, rate, token, settings)`; `build_service(state, McpConfig{port})` → axum::serve on 127.0.0.1; generate token via security; consent via ConsentStore; open persistence Db; document lifecycle via format-native/-interop (read_drawkov/write_drawkov/import/export); panic → sink.rollback_actor.
- Core: SetOnionSkin + selection state live in the applier's EditorState (not in DocRead) — Phase 4 render wiring should pass onion settings separately or snapshot EditorState; add a GetSelection read-command if UI needs selection bounds.
- MCP: inject a RecentStore for open_recent; macro_store is in-memory (inject persistence-backed if needed); McpConfig.port must equal the actually-bound port.
