//! Audit trail types and the `AuditSink` trait.
//!
//! Every MCP tool call, resource read, consent decision, panic-rollback, and
//! denied request is recorded as an `AuditEntry`.  The `drawkov-security` crate
//! implements `AuditSink`; the persistence layer writes entries to SQLite.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Discriminator for an audit record (canon §1: snake_case wire format).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditKind {
    /// An MCP tool call was received (may have been allowed or denied).
    ToolCall,
    /// An MCP resource was read.
    ResourceRead,
    /// A consent decision was made by the human operator.
    Consent,
    /// A `panic` command triggered a rollback.
    Panic,
    /// A request was denied by the security guard.
    Denied,
}

/// One immutable audit record.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEntry {
    /// MCP client identifier that originated the event; `"human"` for the local UI.
    pub client_id: String,
    pub kind: AuditKind,
    /// MCP tool name, if the event was a tool call or resource read.
    pub tool_name: Option<String>,
    /// Raw JSON parameters as received from the caller.
    pub params: serde_json::Value,
    /// UTC wall-clock timestamp.
    pub ts: DateTime<Utc>,
    /// True if a subsequent `panic` command caused this entry's changes to be reverted.
    pub reverted: bool,
}

/// Object-safe sink for audit records.
///
/// `drawkov-security` holds an `Arc<dyn AuditSink>` and calls `record` for
/// every auditable event.  The implementation must be non-blocking (e.g. send
/// to an async channel).
pub trait AuditSink: Send + Sync {
    fn record(&self, entry: AuditEntry);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_kind_snake_case_wire() {
        assert_eq!(
            serde_json::to_string(&AuditKind::ToolCall).unwrap(),
            r#""tool_call""#
        );
        assert_eq!(
            serde_json::to_string(&AuditKind::ResourceRead).unwrap(),
            r#""resource_read""#
        );
        assert_eq!(
            serde_json::to_string(&AuditKind::Consent).unwrap(),
            r#""consent""#
        );
        assert_eq!(
            serde_json::to_string(&AuditKind::Panic).unwrap(),
            r#""panic""#
        );
        assert_eq!(
            serde_json::to_string(&AuditKind::Denied).unwrap(),
            r#""denied""#
        );
    }

    #[test]
    fn audit_entry_serde_round_trip() {
        let entry = AuditEntry {
            client_id: "client-abc".into(),
            kind: AuditKind::ToolCall,
            tool_name: Some("draw_pixel".into()),
            params: serde_json::json!({"x": 1, "y": 2}),
            ts: Utc::now(),
            reverted: false,
        };
        let json = serde_json::to_string(&entry).unwrap();
        let entry2: AuditEntry = serde_json::from_str(&json).unwrap();
        assert_eq!(entry2.client_id, "client-abc");
        assert_eq!(entry2.kind, AuditKind::ToolCall);
        assert_eq!(entry2.tool_name.as_deref(), Some("draw_pixel"));
        assert!(!entry2.reverted);
    }
}
