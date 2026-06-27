# Agent: core

Owns `drawkov-core` — the deep module holding the single source of truth for pixels: the live `Document`, the single-writer command queue + applier thread, the monotonic revision counter, the invertible-patch history (undo/redo/rollback), and **all** command application logic + applier-side validation. Spans **Phase 2** (engine + pixels + history) and **Phase 3** (layers/animation/palette/selection). Single owner across both phases.

## Scope (exclusive)
- `src-tauri/crates/drawkov-core/**`

Depends only on `drawkov-model`. Non-goals: no rendering/compositing (that is `drawkov-render`), no file I/O, no network, no rate-limit/token (that is `drawkov-security`). Implements `model::CommandSink` and `model::DocRead`.

## Tasks

### Phase 2 — Engine, pixels, history
- [ ] **TASK-201** — Crate + live state
  - **Depends on:** drawkov-model (P1)
  - **Outputs:** `Cargo.toml`, `lib.rs`. `Engine` holding `Arc<RwLock<Document>>` + `AtomicU64` revision. Read access via a `DocRead` impl over a read-guard wrapper. Doc-comment states the applier thread is the **sole writer**.
  - **Acceptance:** `cargo check -p drawkov-core`; a `DocRead` snapshot reflects the current document.
- [ ] **TASK-202** — Single-writer queue + applier thread (§4.8)
  - **Depends on:** TASK-201
  - **Outputs:** `queue.rs` — MPSC channel of `CommandEnvelope{actor, cmd, expected_revision, reply: oneshot<Result<Receipt,CoreError>>}`; `applier.rs` — one consumer thread applying **in FIFO order**, incrementing revision per applied command, last-writer-wins on conflicts. `CommandSink` impl = the sender wrapper. A coalesced update channel (revision + dirty rect) for the UI.
  - **Acceptance:** property test: N concurrent producers → applied order == arrival order; revision strictly monotonic; KPI micro-bench `draw_pixel` p95 <5 ms harness present (asserted in Phase 5 on the reference runner).
- [ ] **TASK-203** — History engine (§4.9)
  - **Depends on:** TASK-202
  - **Outputs:** `history.rs` — linear stack of `HistoryEntry{id, actor, patch_inverse, patch_direct, revision, ts}` where `patch_*` capture exact prior/next state of touched pixels+metadata. Bounded (default 200, configurable). `undo_global()` (top entry, any actor), `undo_for_actor(client_id)` (filter; non-top → apply inverse then replay newer valid `patch_direct`; dependency conflict → clean `CoreError` refusal), `redo`, `rollback_actor(client_id, mode: Safe|Aggressive)` for panic.
  - **Acceptance:** property test "1 mutation = exactly 1 invertible entry"; interleaved human/AI undo scenarios (TC-UNDO); panic rollback deterministic; non-top actor-undo replay correctness.
- [ ] **TASK-204** — Pixel ops + atomicity + validation
  - **Depends on:** TASK-202, TASK-203
  - **Outputs:** `ops/pixels.rs` applying `DrawPixel`, `SetPixels` (**all-or-nothing**: validate every entry — bounds/color-mode/layer-lock — before any write; one out-of-bounds → reject whole batch with the faulting index; one history entry + one revision bump), `Erase`, `ClearLayer`. Shared validation in `validate.rs` (bounds per §3.9 no-clamp, color matches `ColorMode`, batch ≤100 000, layer exists + unlocked). `get_pixels` read.
  - **Acceptance:** unit/property tests: out-of-bounds rejected (no clamp); locked layer write → `LockedLayer`; batch atomicity (partial never observed); KPI bench `set_pixels` 1000 px p95 <20 ms harness present.

### Phase 3 — Structure, animation, palette, selection
- [ ] **TASK-301** — Layer commands
  - **Depends on:** TASK-204
  - **Outputs:** `ops/layers.rs` — `NewLayer/DeleteLayer/RenameLayer/ReorderLayer/SetActiveLayer/SetLayerOpacity/SetBlendMode/MergeLayer` + group handling (group opacity/visibility propagation rules consumed by `drawkov-render`). Each = one invertible history entry. Invalid ref → `NotFound`.
  - **Acceptance:** unit tests per op; merge result equals the documented composite of merged layers (verified jointly with render goldens in P5).
- [ ] **TASK-302** — Animation commands (frames/tags/cels)
  - **Depends on:** TASK-204
  - **Outputs:** `ops/anim.rs` — `AddFrame/DeleteFrame/DuplicateFrame/SetActiveFrame/SetFrameDuration/SetOnionSkin/AddFrameTag/LinkCel`. Linked-cel semantics: editing a linked cel updates all frames sharing it (shared buffer / CoW). Frame add/layer create = one history entry.
  - **Acceptance:** tests: timeline order/duration reflected; tag from/to/direction stored; **editing a linked cel propagates** to all linked frames (TC-ANIM-LINK).
- [ ] **TASK-303** — Palette commands
  - **Depends on:** TASK-204
  - **Outputs:** `ops/palette.rs` — `SetPalette/SetColorIndex/RemapPalette`. In indexed mode, index remap rewrites indexed pixels accordingly; non-existent index → `InvalidParams`.
  - **Acceptance:** tests: remap updates indexed pixels; invalid index rejected; reversible by undo.
- [ ] **TASK-304** — Selection commands + expected_revision
  - **Depends on:** TASK-204
  - **Outputs:** `ops/selection.rs` — `SelectRegion/MoveSelection/Copy/Paste/DeleteSelection` (empty selection → explicit error). Enforce `expected_revision` on mutating submits: mismatch → `StaleRevision{expected,actual}` (§4.5).
  - **Acceptance:** tests: selection ops match F-04 semantics; stale revision rejected with both values; empty selection → error.

## Phase Gates
- **Before Phase 2:** drawkov-model frozen (P1 exit).
- **Before Phase 3:** TASK-201..204 complete (engine + history + pixel ops stable).
- **Exit Phase 3:** `cargo check -p drawkov-core` green; every `Command` variant handled by the applier; `CommandSink`+`DocRead` fully implemented; KPI benches present. (Do not run project-wide build/lint/format — orchestrator does that in P5.)
