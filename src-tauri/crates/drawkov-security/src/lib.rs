//! `drawkov-security` — pure policy types and functions for the MCP garde-fou.
//!
//! No transport dependency; `drawkov-mcp` assembles these into axum tower layers.
//!
//! # Guard ordering (for Phase-3 MCP wiring)
//! ```text
//! Host check  → host_ok(host, port)
//! Origin check → origin_ok(origin)
//! Bearer auth  → verify_bearer(presented, &*token_lock.read())
//! Consent      → store.mode(client_id).ok_or(Unauthorized)?
//! Capability   → capability::check(tool, mode)?
//! Payload size → check_payload_size(byte_len)?
//! Rate limit   → limiter.charge(client_id, cmd.cost_px_ops())?
//! ```

pub mod capability;
pub mod consent;
pub mod identity;
pub mod net;
pub mod ratelimit;
pub mod token;

pub use capability::check as check_capability;
pub use consent::{ConsentStore, Mode};
pub use identity::{derive_client_id, ClientInfo};
pub use net::{host_ok, origin_ok};
pub use ratelimit::{check_payload_size, RateLimiter};
pub use token::{generate_token, generate_token_with_ttl, verify_bearer, Token, DEFAULT_TTL};
