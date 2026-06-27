# Agent: fe-layers

Owns the layers panel: CRUD, opacity slider, blend-mode select, visibility/lock toggles, groups (folders), and merge/flatten actions. Reflects `LayerInfo[]` state and emits layer `Command`s.

## Scope (exclusive)
- `src/lib/panels/layers/**`

Depends on `src/lib/contract`. Component takes `layers: LayerInfo[]` + `activeLayer` props and an `onCommand` callback; no `invoke`.

## Tasks

### Phase 2
- [ ] **TASK-261** — Layer list + CRUD (F-L1)
  - **Depends on:** contract (P1)
  - **Outputs:** `panels/layers/LayersPanel.svelte` + `LayerRow.svelte` — list ordered by z-order; create/delete/duplicate/rename/reorder (drag) → `NewLayer/DeleteLayer/.../ReorderLayer/SetActiveLayer`.
  - **Acceptance:** vitest: each action emits the right command; reorder emits the new z-order; selecting a row emits `SetActiveLayer`.
- [ ] **TASK-262** — Opacity / blend / visibility / lock (F-L2/F-L3)
  - **Depends on:** TASK-261
  - **Outputs:** opacity slider (0–100% → `SetLayerOpacity`), blend-mode `<select>` over the contract `BlendMode` set (→ `SetBlendMode`), visibility + lock toggles. A locked layer shows the locked state.
  - **Acceptance:** vitest: slider/select/toggles emit the right commands with correct values.
- [ ] **TASK-263** — Groups + merge (F-L4/F-L5)
  - **Depends on:** TASK-261
  - **Outputs:** group (folder) create/assign UI with nested display + group opacity/visibility controls; merge-down / flatten actions (→ `MergeLayer`).
  - **Acceptance:** vitest: grouping reflects nesting; group opacity/visibility emit the right commands; merge emits `MergeLayer`.

## Phase Gates
- **Before Phase 2:** contract frozen.
- **Exit Phase 2:** layers panel builds; vitest units authored. (No project-wide gates.)
