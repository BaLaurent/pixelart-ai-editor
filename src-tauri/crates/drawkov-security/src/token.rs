//! Bearer token lifecycle: generation, constant-time verification, TTL, rotation.
//!
//! # Design
//! - 32 bytes (256 bits) of OS entropy via `getrandom`.
//! - URL-safe base64 (no padding) encoding for transport.
//! - Constant-time comparison via `subtle` — no early return on length mismatch.
//! - Raw bytes and encoding are zeroed on drop via `ptr::write_volatile`.
//! - Token is never `Clone`, `Debug`, or serde-able; it must not leak.

use std::time::{Duration, Instant};

use base64::Engine;
use subtle::{Choice, ConstantTimeEq};

/// Default token lifetime: 8 hours.
pub const DEFAULT_TTL: Duration = Duration::from_secs(8 * 3600);

/// Number of raw entropy bytes (256 bits — well above the 128-bit floor).
const TOKEN_BYTES: usize = 32;

/// URL-safe base64 without padding of 32 bytes = 43 characters.
const ENCODED_LEN: usize = 43;

/// The server-side bearer token.
///
/// Only one instance is active per server launch. Store behind an
/// `Arc<parking_lot::RwLock<Token>>` so the MCP layer can read-verify concurrently
/// and the operator can rotate on demand.
///
/// Never serialised, never cloned, never debugged.
pub struct Token {
    /// Raw entropy — zeroed on drop.
    raw: [u8; TOKEN_BYTES],
    /// URL-safe base64 (no padding) of `raw` — zeroed on drop.
    encoded: String,
    created_at: Instant,
    ttl: Duration,
}

impl Token {
    fn from_raw(raw: [u8; TOKEN_BYTES], ttl: Duration) -> Self {
        let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw);
        debug_assert_eq!(encoded.len(), ENCODED_LEN);
        Token {
            raw,
            encoded,
            created_at: Instant::now(),
            ttl,
        }
    }

    /// True if the token's TTL has elapsed.
    pub fn is_expired(&self) -> bool {
        self.created_at.elapsed() >= self.ttl
    }

    /// The URL-safe base64 representation of this token (the bearer string).
    pub fn encoded(&self) -> &str {
        &self.encoded
    }

    /// Replace this token's entropy, encoding, and creation time in-place.
    ///
    /// The old bearer string is immediately invalidated; any in-flight requests
    /// carrying the old string will fail the next `verify_bearer` call.
    pub fn rotate(&mut self) -> Result<(), getrandom::Error> {
        let mut new_raw = [0u8; TOKEN_BYTES];
        getrandom::fill(&mut new_raw)?;
        // Zeroize old secret material before overwriting.
        zeroize_bytes(&mut self.raw);
        // SAFETY: zeroing is done before drop; the bytes remain valid UTF-8 (0x00 is valid).
        unsafe { zeroize_str(&mut self.encoded) };
        self.raw = new_raw;
        self.encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(new_raw);
        self.created_at = Instant::now();
        Ok(())
    }
}

impl Drop for Token {
    fn drop(&mut self) {
        zeroize_bytes(&mut self.raw);
        // SAFETY: bytes are zeroed immediately before the String is deallocated.
        unsafe { zeroize_str(&mut self.encoded) };
    }
}

fn zeroize_bytes(buf: &mut [u8]) {
    for b in buf.iter_mut() {
        // volatile write prevents the compiler from optimising this away.
        unsafe { std::ptr::write_volatile(b as *mut u8, 0) };
    }
}

/// # Safety
/// Caller must ensure the String is never used as UTF-8 after this call.
/// It is only safe to call immediately before the String is overwritten or dropped.
unsafe fn zeroize_str(s: &mut str) {
    let bytes = s.as_bytes_mut();
    for b in bytes.iter_mut() {
        std::ptr::write_volatile(b as *mut u8, 0);
    }
}

// ── Public API ────────────────────────────────────────────────────────────────

/// Generate a new token with the default 8-hour TTL.
pub fn generate_token() -> Result<Token, getrandom::Error> {
    generate_token_with_ttl(DEFAULT_TTL)
}

/// Generate a new token with an explicit TTL (useful for testing short-lived tokens).
pub fn generate_token_with_ttl(ttl: Duration) -> Result<Token, getrandom::Error> {
    let mut raw = [0u8; TOKEN_BYTES];
    getrandom::fill(&mut raw)?;
    Ok(Token::from_raw(raw, ttl))
}

/// Verify a bearer string against the active token in **constant time**.
///
/// - Does not short-circuit on length mismatch; always compares `ENCODED_LEN` bytes.
/// - Returns `false` for expired tokens (expiry check is on public wall-clock state,
///   not on the secret bytes).
pub fn verify_bearer(presented: &str, token: &Token) -> bool {
    let expected = token.encoded.as_bytes();
    debug_assert_eq!(expected.len(), ENCODED_LEN);

    let presented_bytes = presented.as_bytes();

    // Pad `presented` to exactly ENCODED_LEN so the comparison always runs the same
    // number of iterations (no early-exit on length mismatch).
    let mut padded = [0u8; ENCODED_LEN];
    let copy_len = presented_bytes.len().min(ENCODED_LEN);
    padded[..copy_len].copy_from_slice(&presented_bytes[..copy_len]);

    // Length must match — encoded as a Choice so it feeds into the AND without branching.
    let len_ok: Choice = Choice::from((presented_bytes.len() == ENCODED_LEN) as u8);

    // Byte-level constant-time compare (subtle's [u8]::ct_eq sees equal lengths here).
    let content_ok: Choice = expected.ct_eq(&padded[..]);

    // Expiry is wall-clock public state, not a secret — safe to branch after the CT compare.
    let not_expired: Choice = Choice::from((!token.is_expired()) as u8);

    bool::from(len_ok & content_ok & not_expired)
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_different_tokens() {
        // Entropy >= 128 bits: probability of collision is astronomically small.
        let t1 = generate_token().unwrap();
        let t2 = generate_token().unwrap();
        assert_ne!(t1.encoded(), t2.encoded());
    }

    #[test]
    fn encoded_length_is_43() {
        let t = generate_token().unwrap();
        assert_eq!(t.encoded().len(), ENCODED_LEN);
    }

    #[test]
    fn correct_bearer_verifies() {
        let token = generate_token().unwrap();
        let enc = token.encoded().to_owned();
        assert!(verify_bearer(&enc, &token));
    }

    #[test]
    fn wrong_content_rejected() {
        let token = generate_token().unwrap();
        let mut wrong = token.encoded().to_owned();
        // Flip one character
        let len = wrong.len();
        let c = wrong.remove(len - 1);
        let replacement = if c == 'A' { 'B' } else { 'A' };
        wrong.push(replacement);
        assert!(!verify_bearer(&wrong, &token));
    }

    #[test]
    fn wrong_length_rejected_without_panic() {
        let token = generate_token().unwrap();
        // Empty string
        assert!(!verify_bearer("", &token));
        // One char short
        let short = &token.encoded()[..ENCODED_LEN - 1];
        assert!(!verify_bearer(short, &token));
        // One char long
        let long = format!("{}X", token.encoded());
        assert!(!verify_bearer(&long, &token));
        // Much longer
        assert!(!verify_bearer(&"x".repeat(200), &token));
    }

    #[test]
    fn expired_token_is_invalid() {
        // TTL of zero — already expired by the time we check.
        let token = generate_token_with_ttl(Duration::ZERO).unwrap();
        // Even the correct bearer is rejected when expired.
        assert!(!verify_bearer(token.encoded(), &token));
    }

    #[test]
    fn rotation_invalidates_old_bearer() {
        let mut token = generate_token().unwrap();
        let old = token.encoded().to_owned();
        token.rotate().unwrap();
        // Old bearer no longer valid.
        assert!(!verify_bearer(&old, &token));
        // New bearer is valid.
        let new_enc = token.encoded().to_owned();
        assert!(verify_bearer(&new_enc, &token));
        // They are different.
        assert_ne!(old, new_enc);
    }
}
