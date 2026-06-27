# Agent: security

Owns `drawkov-security` — the policy + state behind the MCP garde-fou (§6.1/§6.2): token lifecycle, per-client identity, consent (RO/RW + in-flight revoke), capability enforcement, weighted rate-limiting, and Host/Origin checks. Exposes **pure functions + state types** with no transport dependency; `drawkov-mcp` wires them as an axum tower layer in the documented order.

## Scope (exclusive)
- `src-tauri/crates/drawkov-security/**`

Depends on `drawkov-model` + `getrandom`/`ring` + `subtle` + `sha2` + `base64`. Non-goals: no axum/rmcp (the middleware lives in `drawkov-mcp`), no SQLite (audit writes go through `model::AuditSink`, injected).

## Tasks

### Phase 2
- [ ] **TASK-230** — Crate + token lifecycle (§6.2)
  - **Depends on:** drawkov-model (P1)
  - **Outputs:** `Cargo.toml`, `lib.rs`, `token.rs` — `generate_token()` (CSPRNG **≥128-bit**, URL-safe base64, memory-only, regenerated per launch), `verify_bearer(presented,&Token)` using **constant-time** compare (`subtle`), TTL (default 8 h) + `rotate()`. Token type zeroizes on drop; never serialized.
  - **Acceptance:** tests: entropy ≥128 bits; constant-time path (no early return on mismatch length — timing test harness); expired token → invalid; rotation invalidates the old token.
- [ ] **TASK-231** — Per-client identity + consent (G-02/G-03)
  - **Depends on:** TASK-230
  - **Outputs:** `identity.rs` — `derive_client_id(&ClientInfo)` (stable `sha2` digest of MCP `clientInfo`). `consent.rs` — `ConsentStore` with `grant(client_id, Mode)`, `revoke(client_id)` taking effect **<1 s** (shared atomic flag checked by the applier/guard), `mode(client_id)`, RO→RW escalation. Default = not consented (blocked).
  - **Acceptance:** tests: unconsented blocked; grant RO/RW; revoke flips the flag observed by a concurrent checker within the deadline; escalation RO→RW.
- [ ] **TASK-232** — Capability enforcement + Host/Origin (§6.1)
  - **Depends on:** TASK-231; uses `model::requires_rw`
  - **Outputs:** `capability.rs` — `check(tool, mode) -> Result<(), CoreError::Forbidden>` consulting `model::requires_rw` (single source). `net.rs` — `host_ok(host, port)` (exact `127.0.0.1:port`, anti-DNS-rebinding) + `origin_ok(origin)` (reject non-allowlisted browser origins).
  - **Acceptance:** tests: RO mode refuses every RW tool; wrong Host → reject; browser Origin → reject; loopback non-browser → allow.
- [ ] **TASK-233** — Weighted rate limiter (§5.3/§6.8)
  - **Depends on:** TASK-231
  - **Outputs:** `ratelimit.rs` — per-client token-bucket budget of **2 000 000 px-op/s**; `charge(client_id, px_ops)` (cost from `Command::cost_px_ops`) → `Ok` or `CoreError::RateLimited`; payload-size guard helper (≤8 MB). Bounded-queue overflow signaling for the app.
  - **Acceptance:** tests: sustained under-budget passes; a giant `set_pixels` over budget → `RateLimited`; payload >8 MB rejected.

## Phase Gates
- **Before Phase 2:** drawkov-model frozen.
- **Exit Phase 2:** `cargo check -p drawkov-security` green; token/consent/capability/rate-limit/net all tested as pure units. The guard **ordering** (Host→Origin→Bearer→TTL→consent→capability→validation→rate-limit) is assembled by `drawkov-mcp` in Phase 3 using these functions. (No project-wide gates.)
