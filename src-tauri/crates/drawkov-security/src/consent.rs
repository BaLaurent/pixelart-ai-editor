//! Per-client consent: allow-by-default with a selective blacklist.
//!
//! # Policy
//! The local MCP server is operator-owned, so clients are **allowed by default**
//! at [`DEFAULT_MODE`]. The operator may:
//! - **blacklist** a client ([`ConsentStore::deny`]) → all access blocked, or
//! - **downgrade/override** a client to a specific [`Mode`] ([`ConsentStore::grant`]),
//!   e.g. force read-only.
//!
//! # Design
//! State lives in a `parking_lot::RwLock`. A `deny`/`revoke` call takes the write
//! lock and mutates the maps; any concurrent `mode` read that then acquires the
//! read lock sees the change immediately — well within the <1 s deadline.

use parking_lot::RwLock;
use std::collections::{HashMap, HashSet};

/// The two consent levels.
///
/// Wire format: `"ro"` / `"rw"` (serde `snake_case`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Read-only access to canvas data.
    Ro,
    /// Full read-write access (includes all mutating tools).
    Rw,
}

/// Consent level granted to any client that is neither blacklisted nor explicitly
/// overridden. Full read-write so the local operator's client works out of the box.
pub const DEFAULT_MODE: Mode = Mode::Rw;

struct Inner {
    /// Explicit per-client overrides (e.g. a forced downgrade to read-only).
    grants: HashMap<String, Mode>,
    /// Blacklisted clients — denied all access regardless of the default policy.
    denied: HashSet<String>,
}

/// Shared consent registry for all connected MCP clients.
///
/// Cheap to share — wrap in `Arc<ConsentStore>` and pass to both the tower
/// middleware and the admin UI handler.
pub struct ConsentStore {
    inner: RwLock<Inner>,
}

impl Default for ConsentStore {
    fn default() -> Self {
        Self::new()
    }
}

impl ConsentStore {
    /// Create an empty store: every client is allowed at [`DEFAULT_MODE`] until
    /// explicitly blacklisted or overridden.
    pub fn new() -> Self {
        ConsentStore {
            inner: RwLock::new(Inner {
                grants: HashMap::new(),
                denied: HashSet::new(),
            }),
        }
    }

    /// Override `client_id` to exactly `mode`, clearing any blacklist entry.
    ///
    /// Use to force read-only (`Mode::Ro`) or to re-allow a blacklisted client
    /// (`Mode::Rw`). RO → RW escalation is `grant(id, Mode::Rw)`.
    pub fn grant(&self, client_id: &str, mode: Mode) {
        let mut g = self.inner.write();
        g.denied.remove(client_id);
        g.grants.insert(client_id.to_owned(), mode);
    }

    /// Blacklist `client_id`: block all access regardless of the default-allow
    /// policy. Clears any explicit grant. `mode` returns `None` afterwards.
    pub fn deny(&self, client_id: &str) {
        let mut g = self.inner.write();
        g.grants.remove(client_id);
        g.denied.insert(client_id.to_owned());
    }

    /// Reset `client_id` to the default policy: removes any explicit override and
    /// lifts a blacklist entry. The client returns to [`DEFAULT_MODE`] access.
    pub fn revoke(&self, client_id: &str) {
        let mut g = self.inner.write();
        g.grants.remove(client_id);
        g.denied.remove(client_id);
    }

    /// Current consent level for `client_id`.
    ///
    /// `None` only when blacklisted; otherwise the explicit override if present,
    /// else [`DEFAULT_MODE`].
    pub fn mode(&self, client_id: &str) -> Option<Mode> {
        let g = self.inner.read();
        if g.denied.contains(client_id) {
            return None;
        }
        Some(g.grants.get(client_id).copied().unwrap_or(DEFAULT_MODE))
    }

    /// True if `client_id` is currently blacklisted.
    pub fn is_denied(&self, client_id: &str) -> bool {
        self.inner.read().denied.contains(client_id)
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    #[test]
    fn unknown_client_allowed_by_default() {
        let store = ConsentStore::new();
        assert_eq!(store.mode("unknown-client"), Some(DEFAULT_MODE));
    }

    #[test]
    fn default_mode_is_rw() {
        // The default must permit write tools so the local client works unprompted.
        assert_eq!(DEFAULT_MODE, Mode::Rw);
    }

    #[test]
    fn grant_ro_overrides_default() {
        let store = ConsentStore::new();
        store.grant("client-1", Mode::Ro);
        assert_eq!(store.mode("client-1"), Some(Mode::Ro));
    }

    #[test]
    fn grant_rw() {
        let store = ConsentStore::new();
        store.grant("client-1", Mode::Rw);
        assert_eq!(store.mode("client-1"), Some(Mode::Rw));
    }

    #[test]
    fn deny_blacklists_client() {
        let store = ConsentStore::new();
        assert_eq!(store.mode("client-1"), Some(DEFAULT_MODE));
        store.deny("client-1");
        assert!(store.mode("client-1").is_none());
        assert!(store.is_denied("client-1"));
    }

    #[test]
    fn grant_clears_blacklist() {
        let store = ConsentStore::new();
        store.deny("client-1");
        assert!(store.mode("client-1").is_none());
        store.grant("client-1", Mode::Rw);
        assert_eq!(store.mode("client-1"), Some(Mode::Rw));
        assert!(!store.is_denied("client-1"));
    }

    #[test]
    fn revoke_resets_to_default() {
        let store = ConsentStore::new();
        // A blacklisted client returns to default-allow after revoke.
        store.deny("client-1");
        store.revoke("client-1");
        assert_eq!(store.mode("client-1"), Some(DEFAULT_MODE));
        // An RO-overridden client also returns to default-allow.
        store.grant("client-2", Mode::Ro);
        store.revoke("client-2");
        assert_eq!(store.mode("client-2"), Some(DEFAULT_MODE));
    }

    #[test]
    fn escalation_ro_to_rw() {
        let store = ConsentStore::new();
        store.grant("client-1", Mode::Ro);
        assert_eq!(store.mode("client-1"), Some(Mode::Ro));
        store.grant("client-1", Mode::Rw);
        assert_eq!(store.mode("client-1"), Some(Mode::Rw));
    }

    #[test]
    fn de_escalation_rw_to_ro() {
        let store = ConsentStore::new();
        store.grant("client-1", Mode::Rw);
        store.grant("client-1", Mode::Ro);
        assert_eq!(store.mode("client-1"), Some(Mode::Ro));
    }

    /// A blacklist must be observed by a concurrent reader within the deadline.
    #[test]
    fn deny_observed_by_concurrent_checker_within_deadline() {
        let store = Arc::new(ConsentStore::new());

        let checker = Arc::clone(&store);
        let (tx, rx) = std::sync::mpsc::channel();

        let handle = std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_millis(500);
            loop {
                if checker.mode("client-rev").is_none() {
                    tx.send(true).unwrap();
                    return;
                }
                if Instant::now() >= deadline {
                    tx.send(false).unwrap();
                    return;
                }
                std::hint::spin_loop();
            }
        });

        // Small pause to let the checker thread start polling (it sees default-allow).
        std::thread::sleep(Duration::from_millis(5));
        store.deny("client-rev");

        let observed = rx
            .recv_timeout(Duration::from_secs(1))
            .expect("channel closed");
        assert!(observed, "deny was not observed within the 500 ms deadline");
        handle.join().unwrap();
    }

    #[test]
    fn mode_serde_round_trip() {
        assert_eq!(serde_json::to_string(&Mode::Ro).unwrap(), r#""ro""#);
        assert_eq!(serde_json::to_string(&Mode::Rw).unwrap(), r#""rw""#);
        assert_eq!(serde_json::from_str::<Mode>(r#""ro""#).unwrap(), Mode::Ro);
        assert_eq!(serde_json::from_str::<Mode>(r#""rw""#).unwrap(), Mode::Rw);
    }
}
