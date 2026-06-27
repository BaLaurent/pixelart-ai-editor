# Agent: fe-render

Owns the WebGL2 canvas renderer (primary) with a Canvas2D fallback: the pixel grid, zoom/pan, layer compositing on the GPU, onion-skin, and animation playback. This is the perf-critical front-end module (≥60 FPS on 1024² with onion, F-01/F-A2/§5.2). It is a **library module** mounted by FeShell, not a panel.

## Scope (exclusive)
- `src/lib/render/**`

Depends only on `src/lib/contract` (types) + `gl-matrix`. **No `invoke` calls, no store imports** — the renderer is driven entirely by method calls + data buffers passed in by FeShell.

## Tasks

### Phase 2
- [ ] **TASK-250** — Renderer surface + view
  - **Depends on:** contract (P1)
  - **Outputs:** `Renderer` (`src/lib/render/renderer.ts`): `mount(canvas, opts)`, `setView({zoom, panX, panY})` (1×→32×), grid lines toggle, magnetism helper, device-pixel-ratio aware. WebGL2 context with a Canvas2D fallback path selected at init.
  - **Acceptance:** vitest (jsdom + a WebGL stub or headless-gl where available) for view-matrix math (screen↔pixel mapping exact at integer zooms); fallback path selected when WebGL2 absent.
- [ ] **TASK-251** — Cel textures + dirty-rect upload
  - **Depends on:** TASK-250
  - **Outputs:** `textures.ts` — upload per-cel pixel buffers (RGBA8 / indexed-resolved) as GL textures; `uploadDirtyRect(layerId, rect, data)` for incremental updates fed by FeShell from `doc-updated` events; sparse/large-canvas tiling.
  - **Acceptance:** vitest: dirty-rect upload updates only the targeted sub-texture region (logic-level test on the tile index math).
- [ ] **TASK-252** — Compositing shaders (mirror backend blend math)
  - **Depends on:** TASK-251
  - **Outputs:** `shaders/` + `composite.ts` — GLSL implementing the **same** `BlendMode` set, per-layer opacity, visibility, and group propagation as `drawkov-render` (F-L3). A documented mapping table ties each GLSL branch to the Rust compositor.
  - **Acceptance:** the blend math is documented as the GPU twin of `drawkov-render`; visual parity is verified against that crate's per-mode goldens in Phase 5 (note the cross-platform duplication is intentional).
- [ ] **TASK-253** — Onion-skin + animation playback
  - **Depends on:** TASK-252
  - **Outputs:** `onion.ts` (N prev/next frames, distinct tints, configurable count/opacity, F-A3) and `playback.ts` (play/pause/loop/speed honoring per-frame `duration_ms`, tag direction forward/reverse/ping-pong, F-A2/F-A4), driven by a single rAF loop with coalesced repaint (§4.8 non-blocking).
  - **Acceptance:** vitest: playback advances frames at the right cumulative durations; tag direction sequencing correct; onion overlay parameters applied. A manual ≥60 FPS check (1024²+onion) is part of Phase 5 perf.

## Phase Gates
- **Before Phase 2:** contract frozen (P1 exit).
- **Exit Phase 2:** renderer module builds + unit tests authored; public API (`mount/setView/uploadCels/uploadDirtyRect/setOnion/play/...`) stable for FeShell to drive in P4. (No project-wide gates.)
