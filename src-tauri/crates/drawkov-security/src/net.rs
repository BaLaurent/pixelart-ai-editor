//! Network-level guard functions: Host header validation (anti-DNS-rebinding)
//! and Origin header validation (browser origin allowlist).
//!
//! # Policy
//! - **Host**: must be exactly `127.0.0.1:{port}`.  Any other value — including
//!   `localhost:{port}` — is rejected to prevent DNS rebinding via mDNS or
//!   `/etc/hosts` manipulation.
//! - **Origin**: MCP native clients (Rust, Python SDK, etc.) do **not** send an
//!   `Origin` header.  A missing Origin is therefore allowed.  Any browser-sent
//!   Origin is rejected; no browser origins are on the allowlist for a local
//!   desktop MCP server.

/// Returns `true` if `host` is the exact loopback address for `port`.
///
/// `None` (missing header) is rejected — a well-formed HTTP/1.1 request to a
/// local MCP server always includes `Host`.
pub fn host_ok(host: Option<&str>, port: u16) -> bool {
    match host {
        None => false,
        Some(h) => h == format!("127.0.0.1:{port}"),
    }
}

/// Returns `true` if the `Origin` header value is acceptable.
///
/// - `None` → allowed (native/CLI MCP clients do not set Origin).
/// - `Some(_)` → rejected (browser-sent; no origins are allowlisted).
pub fn origin_ok(origin: Option<&str>) -> bool {
    origin.is_none()
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    // ── host_ok ───────────────────────────────────────────────────────────────

    #[test]
    fn correct_loopback_host_allowed() {
        assert!(host_ok(Some("127.0.0.1:3000"), 3000));
        assert!(host_ok(Some("127.0.0.1:8080"), 8080));
        assert!(host_ok(Some("127.0.0.1:65535"), 65535));
    }

    #[test]
    fn missing_host_rejected() {
        assert!(!host_ok(None, 3000));
    }

    #[test]
    fn wrong_ip_rejected() {
        // DNS rebinding: attacker resolves "evil.com" to 127.0.0.1 but Host is wrong.
        assert!(!host_ok(Some("evil.com:3000"), 3000));
        assert!(!host_ok(Some("0.0.0.0:3000"), 3000));
    }

    #[test]
    fn localhost_name_rejected() {
        // Even `localhost` is rejected — only the numeric loopback is trusted.
        assert!(!host_ok(Some("localhost:3000"), 3000));
    }

    #[test]
    fn wrong_port_rejected() {
        assert!(!host_ok(Some("127.0.0.1:3001"), 3000));
        assert!(!host_ok(Some("127.0.0.1:0"), 3000));
    }

    #[test]
    fn missing_port_rejected() {
        assert!(!host_ok(Some("127.0.0.1"), 80));
    }

    // ── origin_ok ─────────────────────────────────────────────────────────────

    #[test]
    fn no_origin_allowed() {
        // Native MCP clients (Rust SDK, Python SDK) do not send Origin.
        assert!(origin_ok(None));
    }

    #[test]
    fn browser_origins_rejected() {
        assert!(!origin_ok(Some("http://evil.com")));
        assert!(!origin_ok(Some("https://evil.com")));
        assert!(!origin_ok(Some("http://localhost:3000")));
        assert!(!origin_ok(Some("http://127.0.0.1:3000")));
        assert!(!origin_ok(Some("null")));
        assert!(!origin_ok(Some("")));
    }

    #[test]
    fn loopback_non_browser_allowed() {
        // A loopback request with no Origin header (e.g. curl, native app).
        assert!(host_ok(Some("127.0.0.1:3000"), 3000));
        assert!(origin_ok(None));
    }
}
