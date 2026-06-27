# Drawkov Test Fixtures

All fixture files live here.  They are consumed by:
- The scripted MCP client (`drawkov-testkit/src/scenario.rs`)
- The performance harness (`drawkov-testkit/src/perf.rs`)
- Round-trip and golden tests in the format/render crates.

## Generating JSON fixtures

Committable JSON fixtures are generated programmatically:

```sh
cargo run -p drawkov-testkit --bin gen-fixtures
```

This (re)writes all `*.json` files in this directory.  Running it again is
idempotent as long as the model types have not changed.

---

## Fixture inventory

### `empty_doc.json`
MCP `new_document` call arguments for a blank 16×16 RGBA document.
Used as the canonical "new project" starting point in integration tests.

### `set_pixels/`

| File | Description | Valid? |
|---|---|---|
| `valid_batch_100px.json` | 100 red pixels in a 10×10 square | ✓ |
| `valid_batch_1000px.json` | 1 000 green pixels in a 40×25 block | ✓ |
| `invalid_bad_color.json` | Malformed color strings (`not-a-color`, `#ff00gg00`) | ✗ |
| `invalid_out_of_bounds.json` | Coordinates exceeding any practical canvas size | ✗ |

### `macros/`

| File | Description |
|---|---|
| `draw_red_cross.json` | 5 `draw_pixel` commands forming a red cross |
| `walk_anim_4frame.json` | Full 4-frame walk animation setup macro |

### `perf_doc/`

| File | Description |
|---|---|
| `setup.json` | Command sequence to build a 256×256 × 10-layer × 20-frame doc at test time |

The perf document itself is **not committed** as pixel data (too large).  The
harness calls `build_perf_doc_commands` to reconstruct it from scratch.

---

## TODO — Manual capture required

The following fixtures **cannot be generated programmatically** because they
require running a third-party tool (Aseprite, Krita, GIMP) or a live Drawkov
instance to capture the correct binary output.

### `png/golden_16x16_walk_frame0.png`
**Source**: Export frame 0 of the reference scenario from a running Drawkov
app (File → Export → PNG).  
**Provenance**: Must be captured from `drawkov-render::preview_png` compositing
the exact 16×16 walk character created by `scenario::run_reference_scenario`.

### `canvas_grid_golden.txt`
**Source**: `resources/read canvas://grid` response on the same known document.  
**Steps**:
1. Run the scripted client against a live app.
2. Capture the `text` field from the `canvas://grid` result.
3. Commit as `fixtures/canvas_grid_golden.txt`.

### `interop/reference.ora`
**Source**: Create in Krita or GIMP (OpenRaster-capable editor), open a 16×16
canvas, draw something with 2+ layers, export as `.ora`.  
**Purpose**: Round-trip test for `drawkov-format-interop::read_ora`.

### `interop/reference.aseprite`
**Source**: Create in Aseprite, export as `.aseprite` with at least 2 layers
and 2 frames.  
**Purpose**: Round-trip test for `drawkov-format-interop::read_aseprite`.

> All TODO-manual fixtures are tracked as GitHub issues. Mark them done once
> the binary has been committed and the corresponding round-trip test passes.
