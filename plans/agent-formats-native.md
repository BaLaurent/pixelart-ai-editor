# Agent: formats-native

Owns `drawkov-format-native` — the native `.drawkov` container plus the raster exports/imports that don't require third-party interop: PNG import/export, GIF export, spritesheet + JSON, and palette import/export (`.pal`/`.gpl`/`.ase`/PNG).

## Scope (exclusive)
- `src-tauri/crates/drawkov-format-native/**`

Depends on `drawkov-model` + `drawkov-render` (for composite/spritesheet) + `image` + `zip` + `serde_json` + `gif`. Operates on `model::Document` (reads via `&dyn DocRead` or `&Document`; constructs `Document` on import). This crate **does** perform FS writes (the trusted I/O carve-out, §6.1) — `drawkov-mcp` never imports it.

## Tasks

### Phase 3
- [ ] **TASK-320** — `.drawkov` container (F-X1)
  - **Depends on:** drawkov-model (P1)
  - **Outputs:** `Cargo.toml`, `lib.rs`, `drawkov.rs` — `write_drawkov(path, &Document)` = ZIP (one PNG per cel + `manifest.json` capturing layers/frames/tags/palette/metadata/linked-cels), written **atomically** (temp → `rename`). `read_drawkov(path) -> Document` restoring all of it.
  - **Acceptance:** golden round-trip test (TC-DOC-01): a built `Document` (incl. layers/frames/tags/linked cels/palette) → write → read is bit-identical; atomic write leaves no partial file on simulated interruption.
- [ ] **TASK-321** — PNG import/export (F-X4/F-X5)
  - **Depends on:** TASK-320; drawkov-render
  - **Outputs:** `png.rs` — `import_png(path)` → a layer/document sized to the image (pixel-exact); `export_png(path, &dyn DocRead, scale)` → composite (via `render::composite_frame`) at an integer scale, transparency preserved (pixel-exact at ×1).
  - **Acceptance:** tests: import is pixel-exact; export at ×1 equals the composite; ×N scales dimensions correctly.
- [ ] **TASK-322** — GIF + spritesheet (F-X6/F-X7)
  - **Depends on:** TASK-320; drawkov-render
  - **Outputs:** `gif.rs` — animated GIF honoring per-frame `duration_ms`; `sheet.rs` — spritesheet PNG (via `render::spritesheet_image`) + sidecar JSON (frames, tags, durations).
  - **Acceptance:** tests: GIF frame delays match durations; spritesheet JSON describes every frame + tag and matches the image layout.
- [ ] **TASK-323** — Palette import/export (F-C4)
  - **Depends on:** TASK-320
  - **Outputs:** `palette.rs` — read/write `.pal` (JASC/RIFF), `.gpl` (GIMP), `.ase` (Adobe Swatch palette-only), and PNG palette strips.
  - **Acceptance:** round-trip test per format: colors + order preserved without loss.

## Phase Gates
- **Before Phase 3:** drawkov-model frozen; drawkov-render Phase-2 gate met.
- **Exit Phase 3:** `cargo check -p drawkov-format-native` green; round-trip + export goldens authored. (No project-wide gates.)
