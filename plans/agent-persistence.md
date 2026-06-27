# Agent: persistence

Owns `drawkov-persistence` — the local SQLite store for settings, recent projects, macros, and the AI audit log (`AI_ACTION_LOG`). This is the **non-document** persistence tier (§4.4): it never travels inside `.drawkov`.

## Scope (exclusive)
- `src-tauri/crates/drawkov-persistence/**`

Depends on `drawkov-model` + `rusqlite` (bundled) + `chrono`. Implements `model::AuditSink`. Non-goals: no document serialization (that is `drawkov-format-*`), no token/secret storage (token is memory-only in `drawkov-security`).

## Tasks

### Phase 2
- [ ] **TASK-220** — Crate + schema + migrations
  - **Depends on:** drawkov-model (P1)
  - **Outputs:** `Cargo.toml`, `lib.rs`, `schema.rs` — `Db::open(path)` creating tables `settings(key,value)`, `recent_projects(path, name, opened_at)`, `macros(name, command_sequence_json)`, `ai_action_log(id, document_ref, client_id, kind, tool_name, params_json, ts, reverted)` with an idempotent migration runner.
  - **Acceptance:** `cargo check -p drawkov-persistence`; opening a fresh file creates all tables; reopening is a no-op.
- [ ] **TASK-221** — Settings + recent projects DAO
  - **Depends on:** TASK-220
  - **Outputs:** `settings.rs` — `settings_get/settings_set` and typed load/store of the `Settings` DTO (port mode, autosave interval, feedback verbosity, default onion-skin, history limit, G-06). `recent.rs` — `recent_list/recent_push` (bounded, most-recent-first, dedup by path).
  - **Acceptance:** tests: settings round-trip; recent list dedups + caps + orders.
- [ ] **TASK-222** — Macro store
  - **Depends on:** TASK-220
  - **Outputs:** `macros.rs` — `macro_list/macro_save/macro_delete` serializing `MacroDef` (command sequence as JSON). Round-trip without loss (F-M3).
  - **Acceptance:** test: save→list→load reproduces an identical `MacroDef`.
- [ ] **TASK-223** — Audit log + retention (G-04, §6.5)
  - **Depends on:** TASK-220
  - **Outputs:** `audit.rs` — implement `model::AuditSink for Db` (`record(AuditEntry)`); `audit_query(filter)` for the UI viewer; `audit_rotate()` enforcing bounded retention (default 30 days / 100 000 entries, configurable). Records **both** tool calls and resource reads, plus `consent`/`panic`/`denied` events.
  - **Acceptance:** tests: append + query by client/kind/time; rotation drops oldest beyond the cap; property test "1 mutation/read → 1 audit entry" harness present (joined with mcp in P5).

## Phase Gates
- **Before Phase 2:** drawkov-model frozen.
- **Exit Phase 2:** `cargo check -p drawkov-persistence` green; `AuditSink` implemented; DAO + retention tested. (No project-wide gates.)
