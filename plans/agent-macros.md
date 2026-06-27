# Agent: macros

Owns `drawkov-macros` — recording a sequence of actions (human or AI) and replaying it deterministically through the command queue (F-M1..F-M3, M-17). Record/replay operate purely on `model::Command` + the `CommandSink` seam, so this crate never imports `drawkov-core`.

## Scope (exclusive)
- `src-tauri/crates/drawkov-macros/**`

Depends on `drawkov-model`. Persistence of macros is via `model::MacroDef` DTOs (the app stores them through `drawkov-persistence`). Non-goals: no SQLite calls here, no UI.

## Tasks

### Phase 2
- [ ] **TASK-240** — Crate + recorder (F-M1)
  - **Depends on:** drawkov-model (P1)
  - **Outputs:** `Cargo.toml`, `lib.rs`, `record.rs` — `Recorder` with `start/stop`, `push(Command)` (captures exact command order, both human and AI sources), `into_macro(name) -> MacroDef`.
  - **Acceptance:** test: a recorded sequence preserves exact command order and parameters.
- [ ] **TASK-241** — Replay (F-M2, M-17)
  - **Depends on:** TASK-240
  - **Outputs:** `replay.rs` — `play(sink:&dyn CommandSink, m:&MacroDef, actor:Actor) -> Result<(), CoreError>` submitting commands in order at the current document position; stops + reports on the first `CoreError`.
  - **Acceptance:** golden test (TC-MACRO): replaying a reference macro against a fresh document reproduces the expected buffer (uses a real `drawkov-core` engine instance in the test, or a recording `CommandSink` double that forwards to core) — the buffer equals the committed golden.
- [ ] **TASK-242** — Macro management glue (F-M3)
  - **Depends on:** TASK-241
  - **Outputs:** `manage.rs` — helpers to name/validate `MacroDef`, and import/export to a portable JSON form (round-trip without loss). (Storage itself is the app's call into `drawkov-persistence`.)
  - **Acceptance:** test: export→import yields an identical `MacroDef`.

## Phase Gates
- **Before Phase 2:** drawkov-model frozen.
- **Exit Phase 2:** `cargo check -p drawkov-macros` green; record + replay + management tested; replay golden authored. (No project-wide gates.)
