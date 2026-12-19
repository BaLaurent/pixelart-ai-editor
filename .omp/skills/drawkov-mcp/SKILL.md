---
name: drawkov-mcp
description: "Draw, paint, animate, and edit pixel art in drawkov through its MCP canvas tools. Use when any drawkov_* MCP tool or canvas:// resource is available, when asked to draw/paint/illustrate/sketch/animate something in drawkov, or when composing a scene, sprite, banner, character, or GIF on the drawkov canvas. Drive the editor's own tools directly — never compute a bitmap in code and paste it in."
---

# Driving the drawkov MCP

You are **a hand at the editor**, sharing one *live* canvas with a human who is watching. So: **draw, don't dump.**

- **Draw** = issue the editor's own drawing tools as direct MCP tool calls (`brush_stroke`, `draw_line`, `draw_ellipse`, `fill_bucket`, …). Each call is one editor action, recorded in history.
- **Dump** = compute a bitmap in code (an `eval` cell, a generated PNG, a hand-rolled pixel buffer) and shove it onto the canvas via `set_pixels` or `import_image`. **Never do this.** It defeats the entire point of a shared editor, produces a flat rasterized blob instead of pixel art, and the human can't follow what you did.

**The no-op test:** *did you compute pixels in code and push them?* Then you dumped. The fix is always to express the same intent with the editor's primitives.

Do **not** reach for an `eval` scripting bridge to batch calls — that is the gateway back to dumping. A good pixel scene is ~20-60 primitive calls (each `brush_stroke`/`draw_curve`/`fill_bucket` covers a lot of canvas); issue them as real tool calls. Make independent calls in parallel; sequence only when later pixels must cover earlier ones.

## Orient before you draw

Call **`get_canvas_info`** first — it returns `width`, `height`, `color_mode`, and the current `revision`. Start a fresh canvas with **`new_document`** `{width, height, color_mode}` (default is 256×256 RGBA). For complex art, draw **small and export big** (below).

- **Coordinates:** origin top-left, `x`→right, `y`→down. Valid range is `[0,width) × [0,height)`. Floats are accepted and **rounded to nearest** (3.7→4); negatives and out-of-range are rejected.
- **Color — match `color_mode`:**
  - RGBA mode → lowercase hex `"#rrggbbaa"`. Use the alpha channel for glows, shadows, haze.
  - Indexed mode → a decimal **string** index, e.g. `"3"`. Call `get_palette` first; an index outside the palette is rejected.

## The drawing vocabulary (your compositional primitives)

| Intent | Tool |
|---|---|
| Freehand / outlines / thick strokes — **the pencil** | `brush_stroke` (path of points + `size` + optional dither `pattern`; one undo step) |
| A single deliberate pixel | `draw_pixel` |
| Straight line | `draw_line` `{from_x,from_y,to_x,to_y,color}` |
| Rectangle / gradient band | `draw_rect` `{from_x,from_y,to_x,to_y,color,filled}` |
| Disc / blob / shadow | `draw_ellipse` `{center_x,center_y,rx,ry,color,filled}` |
| Smooth curve (foam, smoke, hair, cables) | `draw_curve` — **use this instead of hand-rolling a spline** |
| Flood fill a region | `fill_bucket` |
| Make pixels transparent | `erase`; wipe a whole layer with `clear_layer` |

**`set_pixels`** exists for *deliberate, sparse, hand-placed* detail — a constellation of stars, freckles, a few speckles — up to 100 000 entries, atomic, one undo step. It is **not** a bitmap channel: if you find yourself filling a rectangle or rendering a shape with it, use the primitive instead. It **clips** out-of-bounds pixels (it does not reject the batch) and the receipt reports `requested` vs `clipped` — check it.

**`import_image`** adds one new layer per call and is **only** for genuine external raster assets (a real PNG/JPEG the user gave you), never for a bitmap you generated.

`get_pixels` reads back a rect region (and any `frame`) without mutating anything — useful to confirm what actually landed. Pass `layer_id`/`layer_name` to read ONE isolated layer's pixels (diagnose "which layer is this pixel on?"); without a target it returns the composite.

## Compose like an editor

- **Resolution:** pick `canvas = target / scale` and export at integer `scale` with nearest-neighbour. 720p → canvas 320×180, `export_png` `scale:4`. Chunky, crisp pixels and tiny files.
- **Layers, bottom→top:** `new_layer` always inserts on **top**, so create back-to-front (sky, sea, beach, subject). `rename_layer` for clarity. **Target every edit by `layer_id` (the UUID from `get_layers`) or `layer_name`** — the z-index is never a target (it shifts on insert/reorder, so an index silently hits the wrong layer); it is readable only via `get_layers`. Other layer tools: `set_active_layer`, `reorder_layer`, `set_layer_opacity`, `set_blend_mode` (e.g. `"add"` for glow — the compositor honors it), `set_layer_visible`, `set_layer_locked`, `merge_layer` (merge down), `duplicate_layer`, `delete_layer`, `set_layer_group` — management ops REQUIRE an explicit `layer_id`/`layer_name` (they never default to the active layer). `get_layers` lists them. **`draw_text`** writes a string in a built-in 5×7 pixel font at `(x,y)` (optional `scale`) so you never hand-place glyphs.
- **Reuse regions instead of redrawing** (reflections, mirrors, tiling): `select_region` (or `select_mask`) → `copy` → `paste` (`at` point) → re-`select_region` the pasted bbox → `transform_selection` (flip/rotate) or `scale_selection`. `move_selection` slides the active selection. Pure-selection ops report `affected:0` — that's normal, not a failure. **`scale_selection` is destructive — it clears the selected pixels first**, so `copy` before scaling if you need the source.
- **Fix mistakes surgically:** every receipt carries a `history_id`. `undo_command(history_id)` removes that **one** past stroke and restores what was underneath — even if it isn't the most recent. Prefer it over erasing or redrawing over. `undo`/`redo` affect only *your* most recent action (human edits untouched); `get_history` lists what you can undo — pass `limit` and `offset` to page back to an older stroke beyond the newest window.

## Animate

Frames live on the document. `add_frame` makes a **blank** frame; **`duplicate_frame`** carries the current art forward (use it to keep static layers across frames — `link_cel` does not composite across frames for read/export, so shared art must exist in each frame). `set_active_frame`, `reorder_frame`, `delete_frame`. `set_frame_duration` per frame (per-frame duration wins over a global fps). `set_onion_skin` to see neighbours while drawing. **Author intentional poses** and cut between them like a sprite sheet — never fake a turn by squashing one sprite. `export_gif` loops forever.

## See your work, then iterate

**`render_preview`** is the primary way to see your work: it returns the composited canvas as an **inline PNG image block** you can view directly — no file, no `read` round-trip. Pass an optional `frame` and integer `scale` (nearest-neighbor upscale) for a chunky, legible preview. Iterate with it at scale 2–3 mid-way. Use **`export_png` `{path, scale}`** only for a real file on disk (final output) — it uses drawkov's compositor (honors blend modes) but does **not** create the parent dir, so ensure it exists. (`canvas://preview.png` is binary and won't inline-render through `read`; `canvas://grid` is a lossy 2:1 downsample text view.) `export_gif`/`export_spritesheet` likewise need an existing parent dir.

## Read the receipt

MCP results are **returned, not thrown**: a call resolves to an object with `affected`, `hasError`, `text`, and (for `set_pixels`) `requested`/`clipped`. A draw that "did nothing" shows up here — always check `affected`/`clipped` rather than assuming success. Error codes:

| Code | Meaning | What to do |
|---|---|---|
| -32602 | invalid_params | fix args (coords/color/mode) |
| -32001 | unauthorized | the operator hasn't granted consent yet — wait |
| -32002 | forbidden | you have read-only consent; a write was attempted |
| -32003 | rate_limited | back off and retry |
| -32004 | stale_revision | re-read `get_canvas_info`, then retry (pass `expected_revision` when you need atomicity) |
| -32005 | locked_layer | the layer is locked |
| -32006 | not_found | bad layer/frame/history id |

## Pixel-art craft notes

- **Outline first:** draw the silhouette one size larger in the outline color, then the fill on top. For many parts, do **all** outline passes first, then all fills, so adjacent fills cover internal seams and the outline survives only on true edges.
- Small cohesive palette; flat fill + one shadow + one highlight reads as 16-bit. Avoid heavy dithering.
- **Anti-potato:** convex-everywhere silhouettes read as blobs. Give bodies elongation, concave features (belly tuck, chest notch), and real limbs.

## Resources & extras

`canvas://layers`, `canvas://frames`, `canvas://palette` return JSON state (each embeds `revision` in `_meta`). Indexed-mode palette tools: `set_palette`, `set_color_index`, `remap_palette`. Repeatable sequences: `record_macro` / `play_macro` / `list_macros`. `export_spritesheet` packs frames into a sheet.
