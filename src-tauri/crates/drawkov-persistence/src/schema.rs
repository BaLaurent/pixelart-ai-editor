//! Idempotent schema migrations for the Drawkov local database.
//!
//! Uses `PRAGMA user_version` to track applied migrations.  The initial schema
//! (v1) creates all four tables with `IF NOT EXISTS`; future phases add new
//! migrations without touching existing DDL.

use crate::PersistError;
use rusqlite::Connection;

/// DDL for the initial (v1) schema.
const MIGRATION_V1: &str = "
CREATE TABLE IF NOT EXISTS settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS recent_projects (
    path      TEXT PRIMARY KEY,
    name      TEXT NOT NULL,
    opened_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS macros (
    name                  TEXT PRIMARY KEY,
    command_sequence_json TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS ai_action_log (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    document_ref TEXT,
    client_id    TEXT NOT NULL,
    kind         TEXT NOT NULL,
    tool_name    TEXT,
    params_json  TEXT NOT NULL,
    ts           TEXT NOT NULL,
    reverted     INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_audit_ts        ON ai_action_log(ts);
CREATE INDEX IF NOT EXISTS idx_audit_client_id ON ai_action_log(client_id);
CREATE INDEX IF NOT EXISTS idx_audit_kind      ON ai_action_log(kind);
";

/// Apply all pending migrations to `conn`.
///
/// Safe to call on an already-migrated database (idempotent).
pub(crate) fn migrate(conn: &Connection) -> Result<(), PersistError> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version < 1 {
        conn.execute_batch(MIGRATION_V1)?;
        // PRAGMA user_version does not accept bound parameters — use format.
        conn.execute_batch("PRAGMA user_version = 1")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn tmp_path() -> std::path::PathBuf {
        static CTR: AtomicU64 = AtomicU64::new(0);
        std::env::temp_dir().join(format!(
            "drawkov_schema_test_{}_{}.db",
            std::process::id(),
            CTR.fetch_add(1, Ordering::Relaxed),
        ))
    }

    #[test]
    fn fresh_db_has_all_tables() {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();

        let mut stmt = conn
            .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
            .unwrap();
        let tables: Vec<String> = stmt
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();

        assert!(
            tables.contains(&"ai_action_log".to_string()),
            "ai_action_log missing"
        );
        assert!(tables.contains(&"macros".to_string()), "macros missing");
        assert!(
            tables.contains(&"recent_projects".to_string()),
            "recent_projects missing"
        );
        assert!(tables.contains(&"settings".to_string()), "settings missing");
    }

    #[test]
    fn migrate_is_idempotent_in_memory() {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        migrate(&conn).unwrap(); // must not error
    }

    #[test]
    fn reopen_file_db_is_noop() {
        let path = tmp_path();
        {
            let conn = Connection::open(&path).unwrap();
            migrate(&conn).unwrap();
            conn.execute(
                "INSERT INTO settings (key, value) VALUES ('sentinel','42')",
                [],
            )
            .unwrap();
        }
        {
            let conn = Connection::open(&path).unwrap();
            migrate(&conn).unwrap(); // tables already exist; user_version == 1 → no-op
            let v: String = conn
                .query_row("SELECT value FROM settings WHERE key='sentinel'", [], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(v, "42");
        }
        let _ = std::fs::remove_file(&path);
    }
}
