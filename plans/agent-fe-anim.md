# Agent: fe-anim

Owns the animation timeline panel: frame strip (add/delete/duplicate/reorder), per-frame duration, playback controls, frame tags, onion-skin controls, and linked-cel affordances. Reflects `FrameInfo[]`/tag state and emits animation `Command`s; playback rendering itself is done by `fe-render` (this panel drives the controls + state).

## Scope (exclusive)
- `src/lib/panels/timeline/**`

Depends on `src/lib/contract`. Takes `frames`, `tags`, `activeFrame`, `onionSettings` props + `onCommand`/`onPlayback` callbacks; no `invoke`.

## Tasks

### Phase 2
- [ ] **TASK-264** — Frame strip + CRUD (F-A1)
  - **Depends on:** contract (P1)
  - **Outputs:** `panels/timeline/Timeline.svelte` + `FrameCell.svelte` — ordered frames; add/delete/duplicate/reorder → `AddFrame/DeleteFrame/DuplicateFrame/SetActiveFrame` (+ reorder); frame-to-frame navigation.
  - **Acceptance:** vitest: actions emit the right commands; selecting a cell emits `SetActiveFrame`.
- [ ] **TASK-265** — Duration + playback controls (F-A2)
  - **Depends on:** TASK-264
  - **Outputs:** per-frame duration input (ms → `SetFrameDuration`); play/pause/loop/speed controls emitting `onPlayback` intents consumed by `fe-render`'s playback engine.
  - **Acceptance:** vitest: duration edit emits `SetFrameDuration`; transport buttons emit the expected playback intents.
- [ ] **TASK-266** — Tags + onion + linked cels (F-A3/F-A4/F-A5)
  - **Depends on:** TASK-264
  - **Outputs:** tag editor (named ranges + direction forward/reverse/ping-pong + loop → `AddFrameTag`); onion-skin controls (count + opacity + on/off → `SetOnionSkin`, also fed to `fe-render`); link-cel affordance (→ `LinkCel`) with a visual indicator on linked frames.
  - **Acceptance:** vitest: tag create emits correct from/to/direction; onion controls emit `SetOnionSkin` and update the onion settings prop; link action emits `LinkCel`.

## Phase Gates
- **Before Phase 2:** contract frozen.
- **Exit Phase 2:** timeline panel builds; vitest units authored. (No project-wide gates.)
