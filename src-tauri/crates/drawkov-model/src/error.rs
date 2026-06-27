//! Stable error type for all cross-module failure paths.
//!
//! `jsonrpc_code` returns the exact JSON-RPC 2.0 error codes from canon §7; these
//! codes are shared with the TypeScript `CORE_ERROR_CODES` constant and must never
//! be changed without a coordinated update of both sides.

use crate::ids::Revision;

/// All failure modes that can cross a module boundary (core → mcp, core → app-shell, etc.).
///
/// The `jsonrpc_code` method returns the stable integer used in JSON-RPC error responses;
/// the `kind_str` method returns a short kebab-case label used in audit logs.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum CoreError {
    /// The request parameters are malformed or out-of-bounds.
    #[error("invalid params: {0}")]
    InvalidParams(String),

    /// The actor does not have a valid session / has not consented.
    #[error("unauthorized")]
    Unauthorized,

    /// The actor's session exists but lacks the required permission (e.g. RW on RO consent).
    #[error("forbidden")]
    Forbidden,

    /// The actor has exceeded the pixel-ops rate limit.
    #[error("rate limited")]
    RateLimited,

    /// Optimistic-concurrency check failed; caller must refresh and retry.
    #[error("stale revision: expected {expected}, got {actual}")]
    StaleRevision {
        expected: Revision,
        actual: Revision,
    },

    /// The target layer is locked and does not accept mutations.
    #[error("layer is locked")]
    LockedLayer,

    /// A referenced resource (layer, frame, cel, palette index, macro) does not exist.
    #[error("not found: {0}")]
    NotFound(String),
}

impl CoreError {
    /// Returns the stable JSON-RPC 2.0 error code for this error variant (canon §7).
    ///
    /// These codes are identical to `CORE_ERROR_CODES` on the TypeScript side:
    /// | Variant         | Code    |
    /// |-----------------|---------|
    /// | InvalidParams   | -32602  |
    /// | Unauthorized    | -32001  |
    /// | Forbidden       | -32002  |
    /// | RateLimited     | -32003  |
    /// | StaleRevision   | -32004  |
    /// | LockedLayer     | -32005  |
    /// | NotFound        | -32006  |
    pub fn jsonrpc_code(&self) -> i32 {
        match self {
            CoreError::InvalidParams(_) => -32602,
            CoreError::Unauthorized => -32001,
            CoreError::Forbidden => -32002,
            CoreError::RateLimited => -32003,
            CoreError::StaleRevision { .. } => -32004,
            CoreError::LockedLayer => -32005,
            CoreError::NotFound(_) => -32006,
        }
    }

    /// Short kebab-case label for audit records and structured logs.
    pub fn kind_str(&self) -> &'static str {
        match self {
            CoreError::InvalidParams(_) => "invalid-params",
            CoreError::Unauthorized => "unauthorized",
            CoreError::Forbidden => "forbidden",
            CoreError::RateLimited => "rate-limited",
            CoreError::StaleRevision { .. } => "stale-revision",
            CoreError::LockedLayer => "locked-layer",
            CoreError::NotFound(_) => "not-found",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jsonrpc_codes_match_canon() {
        // Canon §7 — each code must stay stable forever.
        assert_eq!(
            CoreError::InvalidParams("test".into()).jsonrpc_code(),
            -32602
        );
        assert_eq!(CoreError::Unauthorized.jsonrpc_code(), -32001);
        assert_eq!(CoreError::Forbidden.jsonrpc_code(), -32002);
        assert_eq!(CoreError::RateLimited.jsonrpc_code(), -32003);
        assert_eq!(
            CoreError::StaleRevision {
                expected: 0,
                actual: 1
            }
            .jsonrpc_code(),
            -32004
        );
        assert_eq!(CoreError::LockedLayer.jsonrpc_code(), -32005);
        assert_eq!(CoreError::NotFound("layer".into()).jsonrpc_code(), -32006);
    }

    #[test]
    fn kind_str_covers_all_variants() {
        let variants: &[CoreError] = &[
            CoreError::InvalidParams("x".into()),
            CoreError::Unauthorized,
            CoreError::Forbidden,
            CoreError::RateLimited,
            CoreError::StaleRevision {
                expected: 0,
                actual: 1,
            },
            CoreError::LockedLayer,
            CoreError::NotFound("x".into()),
        ];
        for v in variants {
            let s = v.kind_str();
            assert!(!s.is_empty(), "kind_str must not be empty for {v:?}");
        }
    }
}
