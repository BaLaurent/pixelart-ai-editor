# Agent: tooling

Owns the test/verification outillage required by §10.0: a deterministic scripted MCP client, a performance harness, versioned fixtures, multi-OS CI, and the traceability-matrix gate. These feed the orchestrator's Phase 5 review (which executes them).

## Scope (exclusive)
- `src-tauri/crates/drawkov-testkit/**`
- `fixtures/**`
- `.github/workflows/**`
- `tests/**` (workspace-level integration tests + perf)

Depends (at runtime/test time) on the built app + `drawkov-mcp` endpoint and `drawkov-model`. Add `drawkov-testkit` to the workspace members (it already matches the `src-tauri/crates/*` glob).

## Tasks

### Phase 4
- [ ] **TASK-440** — Deterministic scripted MCP client (§10.0)
  - **Depends on:** drawkov-mcp (P3), app-shell MCP task (TASK-422)
  - **Outputs:** `drawkov-testkit/src/client.rs` — a Streamable HTTP MCP client (no LLM) that connects to `/mcp` with a Bearer token, runs `initialize`/`list_tools`/`list_resources`, and replays fixed tool/resource sequences; asserts JSON-RPC responses, revision etags, and SSE behavior.
  - **Acceptance:** the client compiles and, against a running app, drives the §10.5 reference scenario ("draw a 16×16 character + 4-frame walk animation") — used by the orchestrator in P5.
- [ ] **TASK-441** — Performance harness (§10.3)
  - **Depends on:** drawkov-core (P3), drawkov-mcp (P3)
  - **Outputs:** `drawkov-testkit/src/perf.rs` + `tests/perf/` — generators sustaining ≥100 ops/s ≥60 s, p95 latency probes with explicit start/stop around the Core (internal latency, §2), and KPI assertions (`draw_pixel` <5 ms, `set_pixels` 1000 px <20 ms, grid/preview targets, memory ceiling). A regression gate comparing p95 to the §5.2 targets.
  - **Acceptance:** harness runs locally and emits a pass/fail KPI report; wired as the CI perf gate (TASK-443).
- [ ] **TASK-442** — Fixtures (§10.0)
  - **Depends on:** drawkov-model (P1); reference outputs from format/render agents
  - **Outputs:** `fixtures/` — empty document, a 256×256×10-layer×20-frame perf document, PNG goldens + a golden `canvas://grid`, reference `.ora`/`.aseprite` files (sourced from the real third-party tools — document provenance in `fixtures/README.md`), valid/invalid `set_pixels` batches, and reference macros. Note clearly which fixtures require manual capture from Aseprite / an `.ora` editor.
  - **Acceptance:** fixtures present + documented; consumed by the round-trip/golden tests in core/render/format crates and the scripted client.
- [ ] **TASK-443** — CI + traceability gate (§10.6, §5.2.1)
  - **Depends on:** TASK-440, TASK-441, TASK-442
  - **Outputs:** `.github/workflows/ci.yml` — matrix (Linux/Windows/macOS) running `cargo build`/`cargo test`/`clippy`/`fmt --check`, `pnpm build`/`check`/`test`, the scripted-client integration job, and a **pinned perf runner** job with the KPI regression gate; a traceability check that every `F-`/`M-`/`G-` ref in `specs.md` maps to ≥1 test (build red on a gap).
  - **Acceptance:** workflow is valid (lints clean); jobs reference the real test commands; the traceability check fails on a missing mapping.

## Phase Gates
- **Before Phase 4:** drawkov-mcp + app-shell MCP task exist; format/render goldens available for fixture cross-checks.
- **Exit Phase 4:** testkit compiles; fixtures committed; CI workflow valid. (Execution of the full suite + perf gate is the orchestrator's Phase 5.)
