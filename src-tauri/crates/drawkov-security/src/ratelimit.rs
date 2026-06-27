//! Per-client weighted rate limiter and payload size guard.
//!
//! # Token-bucket design
//! Budget: **2 000 000 px-ops / second** per client.
//! Burst capacity equals one full second of budget so short bursts don't stall.
//! Tokens refill continuously based on wall-clock elapsed time; each `charge` call
//! refills first then deducts.
//!
//! # Thread safety
//! All per-client buckets live behind a single `parking_lot::Mutex`.  The lock is
//! held only for the duration of the arithmetic — no I/O inside.

use parking_lot::Mutex;
use std::collections::HashMap;
use std::time::Instant;

use drawkov_model::CoreError;

/// Pixel-operation budget per second.
pub const RATE_PX_OPS_PER_SEC: f64 = 2_000_000.0;

/// Maximum burst capacity (one full second of budget).
const MAX_TOKENS: f64 = RATE_PX_OPS_PER_SEC;

/// Maximum accepted payload size in bytes (8 MiB).
pub const MAX_PAYLOAD_BYTES: usize = 8 * 1024 * 1024;

struct Bucket {
    tokens: f64,
    last_refill: Instant,
}

impl Bucket {
    fn new() -> Self {
        Bucket {
            tokens: MAX_TOKENS,
            last_refill: Instant::now(),
        }
    }

    fn charge(&mut self, px_ops: u64) -> Result<(), CoreError> {
        // Refill proportional to elapsed time.
        let elapsed_secs = self.last_refill.elapsed().as_secs_f64();
        self.tokens = (self.tokens + RATE_PX_OPS_PER_SEC * elapsed_secs).min(MAX_TOKENS);
        self.last_refill = Instant::now();

        let cost = px_ops as f64;
        if self.tokens >= cost {
            self.tokens -= cost;
            Ok(())
        } else {
            Err(CoreError::RateLimited)
        }
    }
}

/// Per-client token-bucket rate limiter.
///
/// Create one instance per server and share it behind an `Arc`.
pub struct RateLimiter {
    clients: Mutex<HashMap<String, Bucket>>,
}

impl Default for RateLimiter {
    fn default() -> Self {
        Self::new()
    }
}

impl RateLimiter {
    /// Create a new limiter with an empty client table.
    pub fn new() -> Self {
        RateLimiter {
            clients: Mutex::new(HashMap::new()),
        }
    }

    /// Charge `px_ops` against `client_id`'s token bucket.
    ///
    /// Returns `Ok(())` if within budget, or `Err(CoreError::RateLimited)` if the
    /// client has exhausted their per-second allowance.
    ///
    /// A new bucket (full) is created on first access for an unknown client.
    pub fn charge(&self, client_id: &str, px_ops: u64) -> Result<(), CoreError> {
        let mut clients = self.clients.lock();
        let bucket = clients
            .entry(client_id.to_owned())
            .or_insert_with(Bucket::new);
        bucket.charge(px_ops)
    }
}

/// Validate that a request payload does not exceed the 8 MiB limit.
///
/// Returns `Err(CoreError::InvalidParams)` when `byte_len > MAX_PAYLOAD_BYTES`.
/// The MCP layer should call this before deserialising tool parameters.
pub fn check_payload_size(byte_len: usize) -> Result<(), CoreError> {
    if byte_len > MAX_PAYLOAD_BYTES {
        Err(CoreError::InvalidParams(format!(
            "payload {byte_len} B exceeds {MAX_PAYLOAD_BYTES} B limit"
        )))
    } else {
        Ok(())
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_charges_pass() {
        let limiter = RateLimiter::new();
        for _ in 0..100 {
            assert!(limiter.charge("client-1", 10_000).is_ok());
        }
        // 100 * 10_000 = 1_000_000 — consumed half the bucket, no refill needed.
    }

    #[test]
    fn exactly_full_bucket_passes() {
        let limiter = RateLimiter::new();
        // A single charge equal to the burst capacity should pass.
        assert!(limiter.charge("client-1", 2_000_000).is_ok());
    }

    #[test]
    fn over_budget_is_rate_limited() {
        let limiter = RateLimiter::new();
        // One more than the burst capacity — must fail.
        assert_eq!(
            limiter.charge("client-1", 2_000_001),
            Err(CoreError::RateLimited)
        );
    }

    #[test]
    fn bucket_refills_over_time() {
        let limiter = RateLimiter::new();
        // Drain the bucket completely.
        limiter.charge("client-2", 2_000_000).unwrap();
        // Any charge immediately after should fail.
        assert_eq!(
            limiter.charge("client-2", 1_000_000),
            Err(CoreError::RateLimited)
        );
        // Wait > 0.5 s — bucket should have refilled at least 1_000_000 tokens.
        std::thread::sleep(std::time::Duration::from_millis(600));
        assert!(limiter.charge("client-2", 1_000_000).is_ok());
    }

    #[test]
    fn clients_are_isolated() {
        let limiter = RateLimiter::new();
        limiter.charge("client-a", 2_000_000).unwrap(); // drain a
                                                        // client-b is unaffected.
        assert!(limiter.charge("client-b", 2_000_000).is_ok());
    }

    #[test]
    fn zero_cost_always_passes() {
        let limiter = RateLimiter::new();
        // Commands that return 0 from cost_px_ops (ClearLayer etc.) never consume budget.
        assert!(limiter.charge("client-1", 0).is_ok());
        // Even after full drain, zero-cost commands pass.
        limiter.charge("client-1", 2_000_000).unwrap();
        assert!(limiter.charge("client-1", 0).is_ok());
    }

    // ── Payload size guard ────────────────────────────────────────────────────

    #[test]
    fn payload_at_limit_accepted() {
        assert!(check_payload_size(MAX_PAYLOAD_BYTES).is_ok());
    }

    #[test]
    fn payload_over_limit_rejected() {
        assert!(matches!(
            check_payload_size(MAX_PAYLOAD_BYTES + 1),
            Err(CoreError::InvalidParams(_))
        ));
    }

    #[test]
    fn payload_zero_accepted() {
        assert!(check_payload_size(0).is_ok());
    }
}
