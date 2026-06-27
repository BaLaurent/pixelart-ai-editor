# Agent: fe-edit

Owns the editing tools UI + interaction logic: toolbar, core tools (pencil/eraser/bucket/pipette), shape tools (line/rect/ellipse/curve), selection (rect/lasso/magic wand), transforms (mirror/rotate/symmetry), and brush settings. Tools translate pointer input into `model::Command` payloads emitted to the host (FeShell wires them to IPC).

## Scope (exclusive)
- `src/lib/panels/tools/**`
- `src/lib/tools/**` (pointer→command interaction logic)

Depends on `src/lib/contract`. **Pattern:** components take state props (view, active color, active layer) and an `onCommand(cmd)` callback; they never call `invoke` directly. This keeps them unit-testable and decoupled.

## Tasks

### Phase 2
- [ ] **TASK-254** — Toolbar + tool registry
  - **Depends on:** contract (P1)
  - **Outputs:** `Toolbar.svelte`, a tool registry (`tools/registry.ts`) with active-tool state and props/callbacks contract.
  - **Acceptance:** vitest: selecting a tool updates active-tool state; toolbar renders all tools.
- [ ] **TASK-255** — Core tools (F-02)
  - **Depends on:** TASK-254
  - **Outputs:** `tools/pencil.ts`, `eraser.ts`, `bucket.ts`, `pipette.ts` — convert pointer events (with current view→pixel mapping) into `DrawPixel`/`SetPixels` (stroke batching), `Erase`, `FillBucket` (4-connectivity intent), and pipette read (emits a "pick color" UI intent). Drag strokes coalesce into one `SetPixels` batch where appropriate.
  - **Acceptance:** vitest: a drag from (a)→(b) emits the expected pixel set; eraser emits `Erase`; bucket emits `FillBucket(x,y,color)`; out-of-canvas pointer emits nothing.
- [ ] **TASK-256** — Shape tools (F-03)
  - **Depends on:** TASK-254
  - **Outputs:** `tools/line.ts`, `rect.ts`, `ellipse.ts`, `curve.ts` — emit `DrawLine/DrawRect/DrawEllipse/DrawCurve` (fill/outline) from endpoints; live preview overlay during drag (preview is local; commit on release).
  - **Acceptance:** vitest: given endpoints, the emitted command carries identical endpoints to the backend tool (determinism contract with M-03); fill/outline flag honored.
- [ ] **TASK-257** — Selection + transforms + brushes (F-04/F-05/F-06)
  - **Depends on:** TASK-254
  - **Outputs:** `tools/select.ts` (rect/lasso/magic-wand → `SelectRegion`, then `MoveSelection/Copy/Paste/DeleteSelection`), `tools/transform.ts` (symmetry X/Y, mirror, rotate 90°, real-time mirror drawing), `panels/tools/BrushSettings.svelte` (size, pattern/tile, dithering).
  - **Acceptance:** vitest: selection ops emit the right commands; empty selection emits a UI error (no command); transform emits the corresponding command; brush settings flow into emitted draw commands.

## Phase Gates
- **Before Phase 2:** contract frozen.
- **Exit Phase 2:** tool components + interaction logic build; vitest units authored asserting emitted commands match the backend tool contracts. (No project-wide gates.)
