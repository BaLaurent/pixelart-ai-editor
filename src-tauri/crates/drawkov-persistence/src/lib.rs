//! Local SQLite persistence for Drawkov: settings, recent projects, macros,
//! and the AI audit log.
//!
//! All non-document application state is stored in a single `drawkov.db` file.
//! The file path is chosen by the app-shell (typically the platform app-data
//! directory) and passed to [`Db::open`].
//!
//! # Usage (app-shell)
//!
//! ```rust,ignore
//! use drawkov_persistence::Db;
//! use std::sync::Arc;
//!
//! // Open (or create) the database.  Run this once at startup.
//! let db = Arc::new(Db::open(app_data_dir.join("drawkov.db"))?);
//!
//! // Pass Arc::clone(&db) to drawkov-security as Arc<dyn AuditSink>.
//! // Pass Arc::clone(&db) wherever settings/recent/macro DAOs are needed.
//! ```
//!
//! # Timestamp format
//!
//! All timestamps are stored as RFC 3339 strings in UTC
//! (e.g. `2024-06-15T10:30:00.000000000+00:00`).  They are human-readable,
//! lexicographically sortable, and round-trip losslessly with
//! `chrono::DateTime<Utc>`.

pub mod audit;
mod error;
pub mod macros;
pub mod recent;
mod schema;
pub mod settings;

pub use audit::{AuditFilter, AuditRecord, RetentionConfig};
pub use error::PersistError;
pub use recent::RecentProject;

use parking_lot::Mutex;
use rusqlite::Connection;
use std::path::Path;

/// Handle to the Drawkov local SQLite database.
///
/// Internally owns a `Mutex<Connection>` so `Db` is `Send + Sync` and can be
/// shared freely behind an `Arc`.  Each method acquires the lock for the
/// duration of its query/insert and releases it immediately — there are no
/// multi-method transactions.
pub struct Db {
    pub(crate) conn: Mutex<Connection>,
}

impl Db {
    /// Open (or create) the database at `path` and apply any pending schema
    /// migrations idempotently.
    ///
    /// WAL journal mode is enabled for better concurrency and crash-safety.
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self, PersistError> {
        let conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
        schema::migrate(&conn)?;
        Ok(Db {
            conn: Mutex::new(conn),
        })
    }

    /// Open an in-memory database for unit tests.
    #[cfg(test)]
    pub(crate) fn open_in_memory() -> Result<Self, PersistError> {
        let conn = Connection::open_in_memory()?;
        schema::migrate(&conn)?;
        Ok(Db {
            conn: Mutex::new(conn),
        })
    }
}
