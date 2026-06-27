use thiserror::Error;

/// Errors produced by the persistence layer.
#[derive(Debug, Error)]
pub enum PersistError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    /// Timestamp or other string parse failure.
    #[error("Parse error: {0}")]
    Parse(String),
}
