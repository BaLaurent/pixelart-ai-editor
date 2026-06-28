//! Bearer token lifecycle: generation, constant-time verification, persistence-friendly wrapping.
//!
//! # Design
//! - Generated tokens are 32 bytes (256 bits) of OS entropy via `getrandom`,
//!   encoded as URL-safe base64 (no padding) → 43 characters.
//! - User-defined tokens are accepted verbatim once validated via [`is_valid_token`].
//! - Constant-time comparison via `subtle` — no early return on content mismatch.
//! - The encoded secret is zeroed on drop via `ptr::write_volatile`.
//! - Token is never `Clone`, `Debug`, or serde-able; it must not leak.
//! - Tokens do **not** expire. The MCP server is local-only, so a stable,
//!   persistable token avoids tearing down the operator's client configuration
//!   on every launch.

use base64::Engine;
use subtle::{Choice, ConstantTimeEq};

/// Number of raw entropy bytes for generated tokens (256 bits — well above the 128-bit floor).
const TOKEN_BYTES: usize = 32;

/// URL-safe base64 without padding of 32 bytes = 43 characters.
const ENCODED_LEN: usize = 43;

/// Minimum length of an acceptable bearer token (generated or user-defined).
pub const MIN_TOKEN_LEN: usize = 16;

/// Maximum length of an acceptable bearer token.
pub const MAX_TOKEN_LEN: usize = 256;

/// The server-side bearer token.
///
/// Store behind an `Arc<parking_lot::RwLock<Token>>` so the MCP layer can
/// read-verify concurrently while the operator rotates or overrides it.
///
/// Never serialised, never cloned, never debugged.
pub struct Token {
    /// The bearer string clients present — zeroed on drop.
    encoded: String,
}

impl Token {
    /// Wrap an existing bearer string (loaded from persistence or supplied by the operator).
    ///
    /// The caller is responsible for validating untrusted input via
    /// [`is_valid_token`]; this constructor stores the value verbatim.
    pub fn from_string(encoded: String) -> Self {
        Token { encoded }
    }

    /// The bearer string clients must present in the `Authorization` header.
    pub fn encoded(&self) -> &str {
        &self.encoded
    }

    /// Replace this token's value with a freshly generated random one in place.
    ///
    /// The old bearer string is zeroed and immediately invalidated; any in-flight
    /// requests carrying it will fail the next `verify_bearer` call.
    pub fn rotate(&mut self) -> Result<(), getrandom::Error> {
        let fresh = random_encoded()?;
        // SAFETY: the old bytes are zeroed immediately before being overwritten;
        // 0x00 is valid UTF-8, so the String stays well-formed in between.
        unsafe { zeroize_str(&mut self.encoded) };
        self.encoded = fresh;
        Ok(())
    }
}

impl Drop for Token {
    fn drop(&mut self) {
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

/// Generate a fresh random token: 43-char URL-safe base64 of 256 bits of entropy.
pub fn generate_token() -> Result<Token, getrandom::Error> {
    Ok(Token::from_string(random_encoded()?))
}

/// Produce a fresh URL-safe base64 token string, zeroing the intermediate entropy.
fn random_encoded() -> Result<String, getrandom::Error> {
    let mut raw = [0u8; TOKEN_BYTES];
    getrandom::fill(&mut raw)?;
    let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw);
    debug_assert_eq!(encoded.len(), ENCODED_LEN);
    zeroize_bytes(&mut raw);
    Ok(encoded)
}

/// True if `value` is acceptable as a user-defined bearer token.
///
/// Requires 16–256 characters, all visible ASCII (`0x21..=0x7e`) — i.e. no
/// spaces or control characters, so the value is always a legal HTTP header value.
pub fn is_valid_token(value: &str) -> bool {
    let len = value.len();
    len >= MIN_TOKEN_LEN
        && len <= MAX_TOKEN_LEN
        && value.bytes().all(|b| (0x21..=0x7e).contains(&b))
}

/// Verify a bearer string against the active token in **constant time**.
///
/// - Copies both sides into fixed-size buffers so the comparison runs the same
///   number of iterations regardless of the presented length — timing does not
///   reveal where the first differing byte is.
/// - Length equality is folded into the result via a `Choice` (token length is
///   public state, not a secret).
pub fn verify_bearer(presented: &str, token: &Token) -> bool {
    let expected = token.encoded.as_bytes();
    let presented_bytes = presented.as_bytes();

    // Defensive: a token longer than the cap can never have been accepted.
    if expected.len() > MAX_TOKEN_LEN {
        return false;
    }

    let mut a = [0u8; MAX_TOKEN_LEN];
    let mut b = [0u8; MAX_TOKEN_LEN];
    let copy_len = presented_bytes.len().min(MAX_TOKEN_LEN);
    a[..copy_len].copy_from_slice(&presented_bytes[..copy_len]);
    b[..expected.len()].copy_from_slice(expected);

    // Length must match — encoded as a Choice so it feeds the AND without branching.
    let len_ok: Choice = Choice::from((presented_bytes.len() == expected.len()) as u8);
    // Byte-level constant-time compare over equal-length buffers.
    let content_ok: Choice = a.ct_eq(&b);

    bool::from(len_ok & content_ok)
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
    fn generated_token_never_expires() {
        // No TTL: the freshly generated bearer is and stays valid.
        let token = generate_token().unwrap();
        assert!(verify_bearer(token.encoded(), &token));
    }

    #[test]
    fn wrong_content_rejected() {
        let token = generate_token().unwrap();
        let mut wrong = token.encoded().to_owned();
        // Flip one character.
        let len = wrong.len();
        let c = wrong.remove(len - 1);
        let replacement = if c == 'A' { 'B' } else { 'A' };
        wrong.push(replacement);
        assert!(!verify_bearer(&wrong, &token));
    }

    #[test]
    fn wrong_length_rejected_without_panic() {
        let token = generate_token().unwrap();
        // Empty string.
        assert!(!verify_bearer("", &token));
        // One char short.
        let short = &token.encoded()[..ENCODED_LEN - 1];
        assert!(!verify_bearer(short, &token));
        // One char long.
        let long = format!("{}X", token.encoded());
        assert!(!verify_bearer(&long, &token));
        // Much longer than the cap.
        assert!(!verify_bearer(&"x".repeat(MAX_TOKEN_LEN + 50), &token));
    }

    #[test]
    fn from_string_round_trips_and_verifies() {
        let custom = "my-fixed-local-token-1234".to_owned();
        let token = Token::from_string(custom.clone());
        assert_eq!(token.encoded(), custom);
        assert!(verify_bearer(&custom, &token));
        assert!(!verify_bearer("my-fixed-local-token-9999", &token));
    }

    #[test]
    fn is_valid_token_boundaries() {
        // Too short.
        assert!(!is_valid_token(&"a".repeat(MIN_TOKEN_LEN - 1)));
        // Minimum length OK.
        assert!(is_valid_token(&"a".repeat(MIN_TOKEN_LEN)));
        // Maximum length OK.
        assert!(is_valid_token(&"a".repeat(MAX_TOKEN_LEN)));
        // Too long.
        assert!(!is_valid_token(&"a".repeat(MAX_TOKEN_LEN + 1)));
        // Spaces and control characters rejected.
        assert!(!is_valid_token("has a space in it ok"));
        assert!(!is_valid_token("has\ttab\tcharacters!!"));
        // Generated tokens are always valid.
        assert!(is_valid_token(generate_token().unwrap().encoded()));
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
