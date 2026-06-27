# Agent: formats-interop

Owns `drawkov-format-interop` — the third-party interchange formats: OpenRaster `.ora` and Aseprite `.aseprite` (read + write), with layers/frames/tags/palette preserved (F-X2/F-X3).

## Scope (exclusive)
- `src-tauri/crates/drawkov-format-interop/**`

Depends on `drawkov-model` + `drawkov-render` + `image` + `zip` + `quick-xml` + `asefile`. Operates on `model::Document`. Performs FS writes (trusted I/O carve-out); `drawkov-mcp` never imports it.

## Tasks

### Phase 3
- [ ] **TASK-324** — `.ora` read/write (F-X2)
  - **Depends on:** drawkov-model (P1)
  - **Outputs:** `Cargo.toml`, `lib.rs`, `ora.rs` — write a ZIP with `mimetype` (first entry, **STORED**, `image/openraster`), `stack.xml` (layer stack: offsets, opacity, blend, visibility via `quick-xml`), `data/layerN.png` (each layer composited per frame as needed), `Thumbnails/thumbnail.png`. Read parses `stack.xml` + layer PNGs back into a `Document`.
  - **Acceptance:** round-trip test (TC-FMT): layers/opacity/blend/offsets preserved; reference `.ora` files (committed by the tooling agent, produced by a third-party editor) open correctly; our output opens in the reference editor (verified in P5).
- [ ] **TASK-325** — `.aseprite` read (F-X3)
  - **Depends on:** TASK-324
  - **Outputs:** `aseprite/read.rs` — decode via `asefile` (or a direct chunk parser) into a `Document`: layers (`0x2004`), cels + linked cels (`0x2005`), frame durations, tags (`0x2018`), palette (`0x2019`/old). Map color mode appropriately.
  - **Acceptance:** test: reference `.aseprite` fixtures decode to the expected layers/frames/tags/palette/linked-cels.
- [ ] **TASK-326** — `.aseprite` write (F-X3, hand-rolled encoder)
  - **Depends on:** TASK-325
  - **Outputs:** `aseprite/write.rs` — hand-rolled binary encoder for the **documented chunk subset** (128-byte header, frames, layer/cel/linked-cel/tags/palette chunks) per `aseprite/docs/ase-file-specs.md`. Document exactly which chunks are supported.
  - **Acceptance:** round-trip test: `Document` → write → read (TASK-325) is equivalent on the supported chunk set; output opens in Aseprite (verified in P5 with the real app via the tooling agent).

## Phase Gates
- **Before Phase 3:** drawkov-model frozen; drawkov-render Phase-2 gate met.
- **Exit Phase 3:** `cargo check -p drawkov-format-interop` green; `.ora` + `.aseprite` read/write round-trips authored against committed reference fixtures. (No project-wide gates; real third-party-tool round-trip is a P5 interop check.)
