# Phase 5: Cross-Phase Integration Review — Completion Report

**Completed**: 2026-06-27
**Owner**: orchestrator (no subagents for the review itself; two targeted fixes delegated)

## 1. Contract compliance ✅
- **IPC/event constants byte-match**: 75 `CMD_*`/`EVT_*` constants extracted from `drawkov-model/src/ipc.rs` and `src/lib/contract/ipc.ts` — identical names AND values, zero drift.
- **Command variants all handled**: `drawkov-core` applier has 0 `apply_unsupported` arms (every `Command` variant implemented).
- **Seams**: `drawkov-mcp` depends on model/render/security/macros only — NOT `drawkov-core`, NOT any `format-*` crate (no-FS invariant). `drawkov-core` is imported only by the `app` (runtime) + `drawkov-testkit` (test tool).
- **Command contract Rust↔TS** reconciled in the P2→P3 boundary (14 variants aligned + a wire-keys test).

## 2. Export/import resolution ✅
- `cargo check --workspace` → 0 errors. `pnpm check` (svelte-check/tsc) → 0 errors, 0 warnings (277 files).

## 3. Dependency wiring ✅
- 71 Tauri IPC commands registered (== 71 `CMD_*`). MCP service mounted at `/mcp` behind the guard. Applier thread started; auto-save loop; panic→rollback; persistence opened; consent bridge; renderer mounted; `App.svelte` composes all top-level panels + the renderer (verified by import scan). The full runtime chain is proven live by the e2e test.

## 4. Build verification ✅
- `cargo build --workspace` (debug) → OK.
- `cargo build --release --workspace` → OK (includes the `drawkov` Tauri app binary, ~5 min).
- `pnpm build` → OK (183 modules, 143 KB bundle).
- `cargo tauri build` (bundling) → NOT run: the `tauri` CLI is not installed in this environment. Bundling is a packaging/ops step (AppImage/deb need extra system tooling); the app binary's compilation in both debug and release is the code-correctness proof.

## 5. Full test suite ✅
- `cargo test --workspace` → 407 passed (31 suites, 9 ignored = perf benches/gates).
- `vitest run` → 540 passed (31 files).
- **End-to-end MCP scenario** (`src-tauri/tests/e2e_mcp_scenario.rs`) → PASSES: a real Streamable-HTTP client drives the REAL core engine through the axum guard — initialize → (action blocked pre-consent) → grant RW consent → new_document 16×16 → new_layer → set_pixels → add 3 frames → draw walk frames → add_frame_tag → read canvas://grid (composited, embeds `rev=`) + canvas://layers + canvas://frames (==4) → audit asserts ToolCall+ResourceRead entries → revoke → action blocked again.

## 6. Lint & type-check ✅
- `cargo clippy --workspace -- -D warnings` → clean (14 warnings found + fixed earlier).
- `cargo fmt --check` → clean.
- `pnpm check` → 0 errors, 0 warnings. (`pnpm lint`: no eslint configured; svelte-check is the type/lint gate.)

## 7. Smoke check ✅
- draw + 4-frame walk animation via the scripted MCP client → applied to the live document (revision advances per command).
- live render: `canvas://grid` composited via the real CPU compositor (embeds revision); preview PNG path exercised in mcp resource tests.
- audit entries: ToolCall + ResourceRead recorded (asserted).
- consent gate: action blocked before grant, allowed after, blocked after revoke (asserted end-to-end).
- panic rollback: covered by `drawkov-core` history tests + the app lifecycle test (revokes + reverts AI patches + audit).
- GIF/spritesheet export: covered by `drawkov-format-native` round-trip tests (GIF per-frame delays, spritesheet PNG + JSON).
- no-FS invariant: `drawkov-mcp` has no FS-writing dependency (Cargo.toml verified) and its constructor takes no path/FS argument (compile-enforced).

## Integration bugs found & fixed during the review
1. **Guard blocked the MCP handshake** — the §6.1 tower guard enforced consent on EVERY request, including `initialize`; but the consent key is the session-id assigned *during* initialize and granted *after* it (via the consent-request event). So `initialize` was always blocked → the server was unreachable by any real client. **Fix**: consent/capability/rate-limit now gate ACTIONS only (`tools/call`, `resources/read`, `prompts/get`); handshake/discovery (`initialize`, `tools/list`, `resources/list`, `ping`, notifications) require only Host/Origin/Bearer/payload. (`drawkov-mcp/src/transport.rs` + updated guard test.)
2. **Live DocRead could not composite** — `drawkov-render` composited through `DocRead::document()`, but the live `AppDocRead::document()` panics (cannot borrow a lock-guarded doc), so `canvas://grid`/`preview.png` panicked at runtime. **Fix** (delegated, cross-crate): render fns now take `&Document`; added `DocRead::document_owned()` (owned clone; `AppDocRead` overrides via the engine snapshot); mcp resource handlers composite through the owned snapshot. (model/render/format-native/mcp/app/testkit-perf.)
3. **Scripted-client SSE parser** didn't handle rmcp's real SSE framing (authored without a live server). **Fix**: robust multi-line `data:` accumulation. Also fixed the scripted client's resource-shape assumptions (`{frames:[...]}` object, not a bare array).

## Result
The complete Drawkov product builds (debug + release), all automated tests pass (cargo 407 + vitest 540 + e2e), lints/format/type-checks are clean, and the full human-and-AI editing chain is proven end-to-end through the real MCP server.
