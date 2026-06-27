# Agent: fe-shell

Owns the frontend application shell: the layout that composes every panel, the Svelte stores fed by backend events, the Tauri IPC wrappers (`invoke` + event listeners), and mounting the WebGL renderer. This is the **frontend integration point** — a tiny stub entry in Phase 1 (so the workspace builds), full wiring in Phase 4. Single owner of `src/main.ts` across both phases.

## Scope (exclusive)
- `src/main.ts`, `src/App.svelte`, `src/app.css`
- `src/lib/store/**`
- `src/lib/ipc/**`

Depends on `src/lib/contract` + all `src/lib/panels/**` + `src/lib/render/**` + `src/lib/tools/**` + `src/lib/color/**`. Owns `src/main.ts` from Phase 1 (foundation-frontend's `index.html` references it but never writes it).

## Tasks

### Phase 1 — Stub entry
- [ ] **TASK-433** — Stub app entry
  - **Depends on:** foundation-frontend TASK-110 (`index.html` + build config)
  - **Outputs:** a minimal `src/main.ts` (mounts an empty root element) and `src/app.css`, so `pnpm build` is green before the real UI exists. No contract import required.
  - **Acceptance:** `pnpm build` produces `dist/`; this is the entry `index.html` references.

### Phase 4 — Integration
- [ ] **TASK-430** — IPC layer
  - **Depends on:** app-shell IPC commands (TASK-421/424); contract
  - **Outputs:** `src/lib/ipc/commands.ts` — typed `invoke` wrappers for every `CMD_*` (submit `Command`, lifecycle, governance, settings); `src/lib/ipc/events.ts` — listeners for `doc-updated`/`timeline-updated`/`consent-request`/`audit-appended`.
  - **Acceptance:** vitest with `@tauri-apps/api` mocked at the module edge: each wrapper invokes the correct command name + payload; event listeners dispatch into the store.
- [ ] **TASK-431** — Stores
  - **Depends on:** TASK-430
  - **Outputs:** `src/lib/store/document.ts` (DocInfo/layers/frames/palette/revision), `selection.ts`, `view.ts` (zoom/pan/active tool/active color), `pixelCache.ts` (typed-array cels kept in sync from `doc-updated` dirty rects + initial fetch), `governance.ts` (server status/token/consent/audit/settings). Stores update from events; commands flow out via IPC.
  - **Acceptance:** vitest: a `doc-updated` event mutates the document + pixel-cache stores; emitting a command from a panel callback routes through IPC.
- [ ] **TASK-432** — Layout + panel composition
  - **Depends on:** TASK-431; all P2 FE panels + renderer
  - **Outputs:** `src/App.svelte` + `src/main.ts` — compose Toolbar/canvas/LayersPanel/Timeline/PalettePanel/ColorPicker/governance panels into the editor layout; mount `fe-render`'s `Renderer` on the canvas and drive it from the stores (view, cels, onion, playback); pass each panel its state props + an `onCommand` handler that calls the IPC layer; wire the renderer's pointer events to the active tool's interaction logic.
  - **Acceptance:** vitest/component: App mounts with all panels present; a tool drag → renderer pointer → tool logic → `onCommand` → IPC invoke (asserted end of chain at the IPC mock). Manual smoke (full app) is part of orchestrator P5.

## Phase Gates
- **Before Phase 1:** foundation-frontend TASK-110 done (build config + `index.html`).
- **Exit Phase 1:** stub `src/main.ts` lets `pnpm build` pass.
- **Before Phase 4:** all P2 FE modules + the app-shell IPC/governance commands (P4 TASK-421/424) exist.
- **Exit Phase 4:** `pnpm build` + `pnpm check` green; the app renders the full editor against the running backend (verified end-to-end by the orchestrator in P5).
