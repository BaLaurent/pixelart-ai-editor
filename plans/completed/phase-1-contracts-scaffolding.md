# Phase 1: Shared Contracts & Scaffolding — Completion Report

**Completed**: 2026-06-27
**Plan file**: plans/IMPLEMENTATION_PLAN.md
**Run**: `/implementation_run all`

## Tasks Executed

### FoundationModel — workspace + `drawkov-model` crate
**Status**: ✅ Success
- `/Cargo.toml` virtual workspace (`members=["src-tauri","src-tauri/crates/*"]`, `resolver=2`) with corrected, crates.io-verified `[workspace.dependencies]` (see `dep-pins`).
- `drawkov-model` crate: `ids, model, command, api, error, capability, audit, settings, macro_def, ipc` — full data model + all cross-module contracts, canon-conformant.
- 54 unit tests authored and **passing** (`cargo test -p drawkov-model` → 54 passed).

### FoundationFrontend — build config + TS contract
**Status**: ✅ Success
- `package.json`, `vite.config.ts` (port 1420, outDir dist), `svelte.config.js`, `tsconfig*.json`, `index.html` (`#app` + `/src/main.ts`), `.gitignore`, `src/vite-env.d.ts`.
- `src/lib/contract/**` (model.ts, ipc.ts, errors.ts, index.ts) mirroring the canon: 65 `CMD_*` + 4 `EVT_*` + 7 error codes byte-match Rust side.
- Resolved versions: svelte 5.56.4, vite 6.4.3, vitest 2.1.9, typescript 5.9.3, @tauri-apps/api 2.11.1.

### AppShell (skeleton) — `src-tauri/**`
**Status**: ✅ Success
- Compiling Tauri 2 app crate `drawkov` (Cargo.toml, build.rs, tauri.conf.json, capabilities/default.json, icons/icon.png, src/main.rs, src/lib.rs). Empty-window skeleton; full wiring deferred to Phase 4.

### FeShell (stub) — `src/main.ts` + `src/app.css`
**Status**: ✅ Success
- Minimal plain-DOM entry mounting into `#app`; self-contained so `pnpm build` is green.

## Fixes applied during integration (orchestrator)
1. **SetPixels wire reconciliation** — TS used `Array<{at,color}>`; Rust used `Vec<(Coord,Color)>` (tuple → JSON array). Added `PixelEntry{at,color}` struct in Rust and switched `SetPixels.pixels` to `Vec<PixelEntry>` so both sides match; re-exported `drawkov_model::PixelEntry`; documented in canon.
2. **Raw-string test bug** (`ids.rs` 193/207/213) — `r#""#ff0000""#` terminated early on the inner `"#`; switched to `r##"…"##`.
3. **Tauri icon** — skeleton icon was solid RGB; `generate_context!` requires RGBA. Regenerated a valid 32×32 RGBA PNG.
4. **pnpm build gate** — pnpm 11.7 escalates esbuild's ignored build script to exit 1; resolved with `pnpm-workspace.yaml` `allowBuilds: { esbuild: true }`.

## Gate (all green)
- `cargo check --workspace` → exit 0 (model + Tauri app skeleton; all deps incl. tauri resolve, system webkit2gtk/gtk3/glib/libsoup present).
- `cargo test -p drawkov-model` → 54 passed.
- `pnpm build` → exit 0 (dist/ produced).
- `pnpm check` (svelte-check) → 0 errors (1 benign "no svelte files yet" warning).

## Notes for later phases
- Contract is FROZEN. Consumers import from `drawkov_model` (Rust) / `$lib/contract` (TS).
- `Color` is Copy and crosses the wire as a string (`#rrggbbaa` or decimal index).
- DTO uuid ids are `String` on both sides.
- `requires_rw`: 6 read tools → false; unknown → true (deny-by-default).
- Full icon set (multi-size/.ico/.icns) can be generated in Phase 4/release via `cargo tauri icon`.
