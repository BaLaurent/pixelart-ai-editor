//! Integration test: consent grant/revoke, settings persistence.

use drawkov_model::Settings;
use drawkov_persistence::Db;
use drawkov_security::{ConsentStore, Mode};

/// An unconsented client is allowed at the default level (allow-by-default policy).
#[test]
fn unconsented_client_allowed_by_default() {
    let store = ConsentStore::new();
    assert_eq!(
        store.mode("unknown-client"),
        Some(Mode::Rw),
        "an unconsented client is allowed by default"
    );
}

/// Grant RO consent, verify it, then grant RW, verify escalation.
#[test]
fn grant_ro_then_escalate_to_rw() {
    let store = ConsentStore::new();
    let id = "client-abc";

    store.grant(id, Mode::Ro);
    assert_eq!(store.mode(id), Some(Mode::Ro), "must have RO after grant");

    // Escalate to RW.
    store.grant(id, Mode::Rw);
    assert_eq!(
        store.mode(id),
        Some(Mode::Rw),
        "must have RW after escalation"
    );
}

/// Blacklist (deny) a client and verify it takes effect immediately.
#[test]
fn deny_cuts_consent_immediately() {
    let store = ConsentStore::new();
    let id = "client-xyz";

    store.grant(id, Mode::Rw);
    assert_eq!(store.mode(id), Some(Mode::Rw));

    store.deny(id);
    assert!(
        store.mode(id).is_none(),
        "consent must be gone immediately after blacklist"
    );
}

/// Settings persist across a simulated restart (load → store → open fresh Db → load).
#[test]
fn settings_persist_across_simulated_restart() {
    let tmp = tempfile::NamedTempFile::new().unwrap();
    let path = tmp.path().to_owned();

    // First "session": store custom settings.
    {
        let db = Db::open(&path).unwrap();
        let settings = Settings {
            autosave_interval_secs: 120,
            history_limit: 42,
            ..Default::default()
        };
        db.settings_store(&settings)
            .expect("settings_store must succeed");
    }

    // Second "session": load settings from same file.
    {
        let db = Db::open(&path).unwrap();
        let loaded = db.settings_load().expect("settings_load must succeed");
        assert_eq!(
            loaded.autosave_interval_secs, 120,
            "autosave_interval must persist"
        );
        assert_eq!(loaded.history_limit, 42, "history_limit must persist");
    }
}

/// Privacy ack setting persists.
#[test]
fn privacy_ack_persists() {
    let tmp = tempfile::NamedTempFile::new().unwrap();
    let path = tmp.path().to_owned();

    {
        let db = Db::open(&path).unwrap();
        // Not acked yet.
        let acked = db.settings_get("privacy_ack").unwrap();
        assert!(acked.is_none(), "privacy ack must not be set initially");

        // Acknowledge.
        db.settings_set("privacy_ack", "1").unwrap();
    }

    {
        let db = Db::open(&path).unwrap();
        let acked = db.settings_get("privacy_ack").unwrap();
        assert_eq!(acked.as_deref(), Some("1"), "privacy ack must persist");
    }
}

/// Multiple clients can hold different consent levels simultaneously.
#[test]
fn multiple_clients_have_independent_consent() {
    let store = ConsentStore::new();

    store.grant("client-ro", Mode::Ro);
    store.grant("client-rw", Mode::Rw);

    assert_eq!(store.mode("client-ro"), Some(Mode::Ro));
    assert_eq!(store.mode("client-rw"), Some(Mode::Rw));
    // A client with no explicit override is allowed at the default level.
    assert_eq!(store.mode("client-none"), Some(Mode::Rw));

    // Blacklisting one does not affect the other.
    store.deny("client-ro");
    assert!(store.mode("client-ro").is_none());
    assert_eq!(store.mode("client-rw"), Some(Mode::Rw));
}
