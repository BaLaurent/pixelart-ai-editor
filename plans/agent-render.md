# Agent: render

Owns `drawkov-render` — the CPU-side rendering helpers shared by the MCP resources (`canvas://grid`, `canvas://preview.png`) and the file exporters: layer compositing (blend modes/opacity/visibility/groups), onion-skin overlay, windowed grid text, preview PNG bytes, spritesheet composite. This is the **single source of CPU compositing knowledge** (the WebGL renderer mirrors the same blend math on the GPU; goldens keep them consistent — see acceptance).

## Scope (exclusive)
- `src-tauri/crates/drawkov-render/**`

Depends on `drawkov-model` + `image`. Reads documents through `&dyn DocRead` / `&Document` (never mutates). Non-goals: no FS writes (exporters in `drawkov-format-*` call these helpers and do the file write), no rmcp.

## Tasks

### Phase 2
- [ ] **TASK-210** — Crate + compositor core
  - **Depends on:** drawkov-model (P1)
  - **Outputs:** `Cargo.toml`, `lib.rs`, `composite.rs` — `composite_frame(doc:&dyn DocRead, frame:usize, onion:Option<OnionOpts>) -> image::RgbaImage`. Implements every `BlendMode` in the model (normal/multiply/screen/overlay/add/…), per-layer opacity, visibility, and **group** opacity/visibility propagation (per core's group rules). Indexed-mode resolved via palette.
  - **Acceptance:** per-mode unit tests against small hand-computed expected buffers (these become the F-L3 goldens); group propagation test.
- [ ] **TASK-211** — Onion-skin overlay
  - **Depends on:** TASK-210
  - **Outputs:** `onion.rs` — overlay N previous/next frames with distinct tints + configurable count/opacity (F-A3), composited under/over the active frame per spec.
  - **Acceptance:** test: neighbor frames rendered with the configured tint/opacity; disabled → identical to `composite_frame` with no onion.
- [ ] **TASK-212** — `canvas://grid` text generator (§3.9, §4.5)
  - **Depends on:** TASK-210
  - **Outputs:** `grid.rs` — `grid_text(doc:&dyn DocRead, win:GridWindow) -> String`. Windowed (default 32×32; **hard cap 64×64**). Header: window dims, offset (x,y), revision number, token legend. Indexed mode → index or `.` for transparent; RGBA mode → short derived-palette token with a legend table. Deterministic.
  - **Acceptance:** golden test (TC-RES-GRID): fixed document → byte-identical grid text; window > cap → error/clamp-to-cap per spec; legend correct.
- [ ] **TASK-213** — Preview PNG + spritesheet composite
  - **Depends on:** TASK-210, TASK-211
  - **Outputs:** `preview.rs` — `preview_png(doc:&dyn DocRead, frame:usize) -> Vec<u8>` (composite → PNG bytes, with a revision header line/`_meta` hook for the resource); `sheet.rs` — `spritesheet_image(doc:&dyn DocRead) -> (image::RgbaImage, SheetMeta)` laying frames into a sheet + metadata (frames/tags/durations) for the exporter.
  - **Acceptance:** preview PNG decodes to the composite; spritesheet layout + `SheetMeta` describe each frame/tag (consumed by `drawkov-format-native`).

## Phase Gates
- **Before Phase 2:** drawkov-model frozen.
- **Exit Phase 2:** `cargo check -p drawkov-render` green; compositor goldens authored; grid/preview/sheet helpers complete and consumed by Phase 3 crates. (No project-wide gates.)
