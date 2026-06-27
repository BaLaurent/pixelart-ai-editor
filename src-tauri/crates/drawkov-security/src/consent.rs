//! Per-client consent: grant / revoke RO or RW access.
//!
//! # Design
//! State lives in a `parking_lot::RwLock<HashMap>`.  A `revoke` call takes the
//! write lock and removes the entry; any concurrent `mode` read that then acquires
//! the read lock will see the absence immediately — well within the <1 s deadline.
//!
//! Default state: **not consented** (blocked).

use parking_lot::RwLock;
use std::collections::HashMap;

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

/// Shared consent registry for all connected MCP clients.
///
/// Cheap to clone (`Arc`-style) — wrap in `Arc<ConsentStore>` and share across
/// the tower middleware and the admin UI handler.
pub struct ConsentStore {
    inner: RwLock<HashMap<String, Mode>>,
}

impl Default for ConsentStore {
    fn default() -> Self {
        Self::new()
    }
}

impl ConsentStore {
    /// Create an empty store (all clients start unconsented).
    pub fn new() -> Self {
        ConsentStore {
            inner: RwLock::new(HashMap::new()),
        }
    }

    /// Grant `mode` to `client_id`, replacing any existing consent level.
    ///
    /// RO → RW escalation is performed by calling `grant(id, Mode::Rw)`.
    pub fn grant(&self, client_id: &str, mode: Mode) {
        self.inner.write().insert(client_id.to_owned(), mode);
    }

    /// Revoke all consent for `client_id`.
    ///
    /// The next `mode` call from any thread will return `None` after this returns.
    pub fn revoke(&self, client_id: &str) {
        self.inner.write().remove(client_id);
    }

    /// Return the current consent level for `client_id`, or `None` if unconsented.
    pub fn mode(&self, client_id: &str) -> Option<Mode> {
        self.inner.read().get(client_id).copied()
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    #[test]
    fn unconsented_client_is_blocked() {
        let store = ConsentStore::new();
        assert!(store.mode("unknown-client").is_none());
    }

    #[test]
    fn grant_ro() {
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
    fn revoke_removes_consent() {
        let store = ConsentStore::new();
        store.grant("client-1", Mode::Rw);
        store.revoke("client-1");
        assert!(store.mode("client-1").is_none());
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

    /// Revoke must be observed by a concurrent reader within 1 second.
    #[test]
    fn revoke_observed_by_concurrent_checker_within_deadline() {
        let store = Arc::new(ConsentStore::new());
        store.grant("client-rev", Mode::Rw);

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

        // Small pause to let the checker thread start polling.
        std::thread::sleep(Duration::from_millis(5));
        store.revoke("client-rev");

        let observed = rx
            .recv_timeout(Duration::from_secs(1))
            .expect("channel closed");
        assert!(
            observed,
            "revoke was not observed within the 500 ms deadline"
        );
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
