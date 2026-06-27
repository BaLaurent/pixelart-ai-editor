# Agent: fe-color

Owns the color + palette UI: color picker (wheel/HSV/RGB/hex), recent colors, and palette management (create/edit/reorder/remap, import/export entry points). Emits palette `Command`s and a "current color" UI state.

## Scope (exclusive)
- `src/lib/panels/palette/**`
- `src/lib/color/**` (color conversion helpers)

Depends on `src/lib/contract`. Components take state props + `onCommand`/`onColorPick` callbacks; no `invoke`. File import/export is triggered by emitting a UI intent that FeShell turns into an IPC call (formats live in `drawkov-format-native`).

## Tasks

### Phase 2
- [ ] **TASK-258** — Color conversions
  - **Depends on:** contract (P1)
  - **Outputs:** `color/convert.ts` — HSV↔RGB↔hex, parse/format `#RRGGBB[AA]`, indexed-mode helpers. Single source of color math for the FE.
  - **Acceptance:** vitest: round-trip HSV↔RGB↔hex within tolerance; hex parse/format matches the model's rule (`#RRGGBB[AA]`, default alpha FF, case-insensitive).
- [ ] **TASK-259** — Color picker + recents (F-C2)
  - **Depends on:** TASK-258
  - **Outputs:** `panels/palette/ColorPicker.svelte` (wheel/HSV/RGB/hex inputs) + `RecentColors.svelte` (last 16). Emits `onColorPick(color)`.
  - **Acceptance:** vitest: editing any input updates the others consistently; picking pushes to recents (cap 16, dedup).
- [ ] **TASK-260** — Palette management (F-C1/F-C3/F-C4/F-C5)
  - **Depends on:** TASK-259
  - **Outputs:** `panels/palette/PalettePanel.svelte` — create/edit/reorder swatches, index remap UI (→ `SetPalette/SetColorIndex/RemapPalette`), import/export buttons (emit intents for `.pal`/`.gpl`/`.ase`/PNG), gradient/dither entry points. Indexed vs RGBA mode aware.
  - **Acceptance:** vitest: reorder/remap emit the right commands; in indexed mode a remap UI shows index mapping; import/export emit the correct file-intent payloads.

## Phase Gates
- **Before Phase 2:** contract frozen.
- **Exit Phase 2:** color/palette UI builds; vitest units authored. (No project-wide gates.)
