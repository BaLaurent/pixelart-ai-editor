# Agent: foundation-frontend

Owns the frontend build configuration and the TypeScript contract layer that every Svelte panel and the FE store import. Must be complete before Phase 2 frontend work.

## Scope (exclusive)
- `/package.json`, `/pnpm-lock.yaml`, `/vite.config.ts`, `/svelte.config.js`, `/tsconfig.json`, `/tsconfig.node.json`, `/index.html`, `/.gitignore`
- `src/vite-env.d.ts`
- `src/lib/contract/**`

Non-goals: no panels, no store, no renderer, no `App.svelte` (owned by feature agents / FeShell). Do not touch `src-tauri/`.

## Tasks

### Phase 1
- [ ] **TASK-110** — Frontend toolchain
  - **Depends on:** (none)
  - **Outputs:** `package.json` (deps: `svelte@5`, `@tauri-apps/api@2`; devDeps: `vite@6`, `@sveltejs/vite-plugin-svelte`, `typescript@5`, `svelte-check`, `vitest@2`, `@tsconfig/svelte`, `gl-matrix`); scripts `dev`/`build`/`preview`/`check`/`test`. `vite.config.ts` with **dev server port 1420** and build `outDir: "dist"` (must match `src-tauri/tauri.conf.json`). `svelte.config.js`, `tsconfig*.json`, `index.html` referencing `/src/main.ts` as its module entry, `.gitignore` (node_modules, dist, target).
  - **Acceptance:** `pnpm install` succeeds. `index.html` points at `/src/main.ts` (created as a stub by **fe-shell** in Phase 1, TASK-433 — one writer per file: foundation-frontend never writes `src/main.ts`). `pnpm build` is green once that stub exists.
- [ ] **TASK-111** — TS contract: data DTOs (`src/lib/contract/model.ts`)
  - **Depends on:** TASK-110; mirrors `drawkov-model` (read `agent-foundation-model.md` outputs)
  - **Outputs:** TS interfaces mirroring `DocInfo, LayerInfo, FrameInfo, PaletteInfo`, the `Color`/`ColorMode`/`BlendMode`/`TagDirection` shapes, and the `Command` payload types used by IPC.
  - **Acceptance:** `tsc --noEmit` green; types exported from a single `index.ts` barrel.
- [ ] **TASK-112** — TS contract: IPC + events + errors (`src/lib/contract/ipc.ts`, `errors.ts`)
  - **Depends on:** TASK-111; mirrors `drawkov-model::ipc`
  - **Outputs:** `CMD_*` command-name string constants (identical values to the Rust `ipc.rs` consts), event-name constants (`doc-updated`, `timeline-updated`, `consent-request`, `audit-appended`), and JSON-RPC/`CoreError` code constants + a `CoreErrorCode` union.
  - **Acceptance:** constant **values** byte-match the Rust side (cross-checked in Phase 5 contract review); `tsc --noEmit` green.
- [ ] **TASK-113** — Contract barrel
  - **Depends on:** TASK-111, TASK-112
  - **Outputs:** `src/lib/contract/index.ts` re-exporting all contract symbols; `src/vite-env.d.ts`.
  - **Acceptance:** `pnpm check`/`tsc --noEmit` green (build gate met jointly with fe-shell's TASK-433 stub entry).

## Phase Gates
- **Before Phase 1:** none.
- **Exit Phase 1:** `pnpm install`/`pnpm check` green; `pnpm build` green together with fe-shell's stub `src/main.ts`; contract barrel stable; the contract is **frozen** for Phase 2 (gaps escalated to orchestrator).
