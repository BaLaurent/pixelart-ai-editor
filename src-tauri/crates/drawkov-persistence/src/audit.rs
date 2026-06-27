//! AI audit log DAO and `AuditSink` implementation.
//!
//! # Timestamp format
//!
//! `AuditEntry::ts` (a `DateTime<Utc>`) is stored in `ai_action_log.ts` as an
//! RFC 3339 string in UTC (e.g. `2024-06-15T10:30:00.123456789+00:00`).  RFC
//! 3339 strings are lexicographically sortable, human-readable, and parsed
//! losslessly back into `DateTime<Utc>`.
//!
//! # AuditKind wire format
//!
//! `AuditKind` is stored as its serde `snake_case` discriminant string
//! (`tool_call`, `resource_read`, `consent`, `panic`, `denied`) without JSON
//! quotation marks.
//!
//! # `document_ref`
//!
//! The `ai_action_log` schema carries an optional `document_ref` column for
//! correlating entries with a specific document.  Because `AuditSink::record`
//! receives only an `AuditEntry` (which has no `document_ref` field), the
//! column is always `NULL` for events originating via the trait.  Phase 3/4
//! callers that know the document context may call `audit_insert` directly.

use crate::{Db, PersistError};
use chrono::{DateTime, Duration, Utc};
use drawkov_model::{AuditEntry, AuditKind, AuditSink};

/// Filter for [`Db::audit_query`].  All fields are optional; absent fields are
/// not constrained.
#[derive(Debug, Default, Clone)]
pub struct AuditFilter {
    /// Restrict to entries from this MCP client id.
    pub client_id: Option<String>,
    /// Restrict to entries of this kind.
    pub kind: Option<AuditKind>,
    /// Restrict to entries with `ts >= since`.
    pub since: Option<DateTime<Utc>>,
    /// Restrict to entries with `ts <= until`.
    pub until: Option<DateTime<Utc>>,
    /// Maximum number of entries to return.
    pub limit: Option<usize>,
}

/// One row returned by [`Db::audit_query`].
#[derive(Debug, Clone)]
pub struct AuditRecord {
    /// Database-assigned row id.
    pub id: i64,
    /// Document path if recorded at insert time; `None` for entries inserted
    /// via `AuditSink::record`.
    pub document_ref: Option<String>,
    pub entry: AuditEntry,
}

/// Retention policy for [`Db::audit_rotate`].
#[derive(Debug, Clone)]
pub struct RetentionConfig {
    /// Delete entries older than this many days.  Default: 30.
    pub retention_days: u32,
    /// Keep at most this many total entries (oldest by id removed first).
    /// Default: 100 000.
    pub max_entries: usize,
}

impl Default for RetentionConfig {
    fn default() -> Self {
        RetentionConfig {
            retention_days: 30,
            max_entries: 100_000,
        }
    }
}

// ── helpers ──────────────────────────────────────────────────────────────────

fn kind_to_str(k: &AuditKind) -> &'static str {
    match k {
        AuditKind::ToolCall => "tool_call",
        AuditKind::ResourceRead => "resource_read",
        AuditKind::Consent => "consent",
        AuditKind::Panic => "panic",
        AuditKind::Denied => "denied",
    }
}

fn kind_from_str(s: &str) -> Result<AuditKind, PersistError> {
    // Re-use serde's snake_case deserialization by wrapping in JSON quotes.
    let json = format!("\"{}\"", s);
    serde_json::from_str(&json).map_err(|e| PersistError::Parse(e.to_string()))
}

// ── DAO ──────────────────────────────────────────────────────────────────────

impl Db {
    /// Insert one audit entry, optionally associating it with a document path.
    ///
    /// This is the low-level write path; callers that know the document context
    /// should prefer this over `AuditSink::record`.
    pub fn audit_insert(
        &self,
        entry: &AuditEntry,
        document_ref: Option<&str>,
    ) -> Result<(), PersistError> {
        let params_json = serde_json::to_string(&entry.params)?;
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO ai_action_log
             (document_ref, client_id, kind, tool_name, params_json, ts, reverted)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            (
                document_ref,
                &entry.client_id,
                kind_to_str(&entry.kind),
                entry.tool_name.as_deref(),
                &params_json,
                &entry.ts.to_rfc3339(),
                entry.reverted as i64,
            ),
        )?;
        Ok(())
    }

    /// Query the audit log with optional filters.  Results are ordered
    /// newest-first (by insertion id).
    pub fn audit_query(&self, filter: AuditFilter) -> Result<Vec<AuditRecord>, PersistError> {
        let conn = self.conn.lock();

        // Build WHERE clause and corresponding positional parameter list.
        let mut where_parts: Vec<&'static str> = Vec::new();
        let mut param_strings: Vec<String> = Vec::new();

        if let Some(v) = filter.client_id {
            where_parts.push("client_id = ?");
            param_strings.push(v);
        }
        if let Some(k) = filter.kind {
            where_parts.push("kind = ?");
            param_strings.push(kind_to_str(&k).to_string());
        }
        if let Some(since) = filter.since {
            where_parts.push("ts >= ?");
            param_strings.push(since.to_rfc3339());
        }
        if let Some(until) = filter.until {
            where_parts.push("ts <= ?");
            param_strings.push(until.to_rfc3339());
        }

        let where_clause = if where_parts.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", where_parts.join(" AND "))
        };
        let limit_clause = filter
            .limit
            .map(|l| format!("LIMIT {l}"))
            .unwrap_or_default();

        let sql = format!(
            "SELECT id, document_ref, client_id, kind, tool_name, params_json, ts, reverted \
             FROM ai_action_log {where_clause} ORDER BY id DESC {limit_clause}"
        );

        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(
            rusqlite::params_from_iter(param_strings.iter().map(String::as_str)),
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, String>(2)?,         // client_id
                    row.get::<_, String>(3)?,         // kind
                    row.get::<_, Option<String>>(4)?, // tool_name
                    row.get::<_, String>(5)?,         // params_json
                    row.get::<_, String>(6)?,         // ts
                    row.get::<_, i64>(7)?,            // reverted
                ))
            },
        )?;

        let mut records = Vec::new();
        for row in rows {
            let (id, document_ref, client_id, kind_s, tool_name, params_json, ts_s, reverted_i) =
                row?;
            let kind = kind_from_str(&kind_s)?;
            let params = serde_json::from_str(&params_json)?;
            let ts = DateTime::parse_from_rfc3339(&ts_s)
                .map_err(|e| PersistError::Parse(e.to_string()))?
                .with_timezone(&Utc);
            records.push(AuditRecord {
                id,
                document_ref,
                entry: AuditEntry {
                    client_id,
                    kind,
                    tool_name,
                    params,
                    ts,
                    reverted: reverted_i != 0,
                },
            });
        }
        Ok(records)
    }

    /// Enforce the retention policy: first prune by age, then trim to the
    /// entry count cap (oldest by id removed first).
    ///
    /// Pass `None` to use the defaults (30 days / 100 000 entries).
    pub fn audit_rotate(&self, cfg: Option<RetentionConfig>) -> Result<(), PersistError> {
        let cfg = cfg.unwrap_or_default();
        let conn = self.conn.lock();

        // Age-based pruning.
        let cutoff = Utc::now() - Duration::days(cfg.retention_days as i64);
        conn.execute(
            "DELETE FROM ai_action_log WHERE ts < ?1",
            [cutoff.to_rfc3339()],
        )?;

        // Count-based pruning: keep the max_entries most-recent rows by id.
        conn.execute(
            "DELETE FROM ai_action_log WHERE id NOT IN (
               SELECT id FROM ai_action_log ORDER BY id DESC LIMIT ?1
             )",
            [cfg.max_entries as i64],
        )?;

        Ok(())
    }
}

// ── AuditSink ────────────────────────────────────────────────────────────────

impl AuditSink for Db {
    /// Record an audit entry.
    ///
    /// Errors are swallowed with an `eprintln!` so callers remain non-blocking.
    /// The underlying insert is a single prepared statement — fast enough to
    /// call from synchronous contexts without spawning a thread.
    fn record(&self, entry: AuditEntry) {
        if let Err(e) = self.audit_insert(&entry, None) {
            eprintln!("[drawkov-persistence] audit record error: {e}");
        }
    }
}

// ── tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use drawkov_model::AuditSink;

    fn base_ts() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2024-06-01T12:00:00+00:00")
            .unwrap()
            .with_timezone(&Utc)
    }

    fn make_entry(client: &str, kind: AuditKind, offset_secs: i64) -> AuditEntry {
        AuditEntry {
            client_id: client.to_string(),
            kind,
            tool_name: Some("test_tool".to_string()),
            params: serde_json::json!({"x": offset_secs}),
            ts: base_ts() + Duration::seconds(offset_secs),
            reverted: false,
        }
    }

    // ── basic insert + query ──────────────────────────────────────────────────

    #[test]
    fn audit_append_query_by_client() {
        let db = Db::open_in_memory().unwrap();
        db.audit_insert(&make_entry("alice", AuditKind::ToolCall, 0), None)
            .unwrap();
        db.audit_insert(&make_entry("bob", AuditKind::ResourceRead, 1), None)
            .unwrap();
        db.audit_insert(&make_entry("alice", AuditKind::Consent, 2), None)
            .unwrap();

        let alice = db
            .audit_query(AuditFilter {
                client_id: Some("alice".to_string()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(alice.len(), 2);
        assert!(alice.iter().all(|r| r.entry.client_id == "alice"));

        let bob = db
            .audit_query(AuditFilter {
                client_id: Some("bob".to_string()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(bob.len(), 1);
    }

    #[test]
    fn audit_append_query_by_kind() {
        let db = Db::open_in_memory().unwrap();
        db.audit_insert(&make_entry("c1", AuditKind::ToolCall, 0), None)
            .unwrap();
        db.audit_insert(&make_entry("c1", AuditKind::ResourceRead, 1), None)
            .unwrap();
        db.audit_insert(&make_entry("c2", AuditKind::ToolCall, 2), None)
            .unwrap();
        db.audit_insert(&make_entry("c2", AuditKind::Denied, 3), None)
            .unwrap();

        let tool_calls = db
            .audit_query(AuditFilter {
                kind: Some(AuditKind::ToolCall),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(tool_calls.len(), 2);
        assert!(tool_calls
            .iter()
            .all(|r| r.entry.kind == AuditKind::ToolCall));

        let reads = db
            .audit_query(AuditFilter {
                kind: Some(AuditKind::ResourceRead),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(reads.len(), 1);
    }

    #[test]
    fn audit_append_query_by_time() {
        let db = Db::open_in_memory().unwrap();
        // 5 entries at 0 h, 1 h, 2 h, 3 h, 4 h from base_ts.
        for i in 0..5i64 {
            db.audit_insert(&make_entry("c", AuditKind::ToolCall, i * 3600), None)
                .unwrap();
        }

        // Since 2 h: entries at +2 h, +3 h, +4 h → 3
        let since = base_ts() + Duration::hours(2);
        let after = db
            .audit_query(AuditFilter {
                since: Some(since),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(after.len(), 3, "since filter");

        // Until 2 h: entries at +0 h, +1 h, +2 h → 3
        let until = base_ts() + Duration::hours(2);
        let before = db
            .audit_query(AuditFilter {
                until: Some(until),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(before.len(), 3, "until filter");
    }

    #[test]
    fn audit_query_combined_filters() {
        let db = Db::open_in_memory().unwrap();
        db.audit_insert(&make_entry("alice", AuditKind::ToolCall, 0), None)
            .unwrap();
        db.audit_insert(&make_entry("alice", AuditKind::ResourceRead, 10), None)
            .unwrap();
        db.audit_insert(&make_entry("bob", AuditKind::ToolCall, 20), None)
            .unwrap();

        let results = db
            .audit_query(AuditFilter {
                client_id: Some("alice".to_string()),
                kind: Some(AuditKind::ToolCall),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].entry.client_id, "alice");
        assert_eq!(results[0].entry.kind, AuditKind::ToolCall);
    }

    #[test]
    fn audit_query_limit() {
        let db = Db::open_in_memory().unwrap();
        for i in 0..10i64 {
            db.audit_insert(&make_entry("c", AuditKind::ToolCall, i), None)
                .unwrap();
        }
        let results = db
            .audit_query(AuditFilter {
                limit: Some(3),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(results.len(), 3);
    }

    #[test]
    fn audit_results_ordered_newest_first() {
        let db = Db::open_in_memory().unwrap();
        for i in 0..5i64 {
            db.audit_insert(&make_entry("c", AuditKind::ToolCall, i), None)
                .unwrap();
        }
        let results = db.audit_query(AuditFilter::default()).unwrap();
        let ids: Vec<i64> = results.iter().map(|r| r.id).collect();
        assert!(
            ids.windows(2).all(|w| w[0] > w[1]),
            "must be ordered newest-first by id"
        );
    }

    // ── rotation ─────────────────────────────────────────────────────────────

    #[test]
    fn audit_rotation_drops_oldest_beyond_cap() {
        let db = Db::open_in_memory().unwrap();
        for i in 0..10i64 {
            db.audit_insert(&make_entry("c", AuditKind::ToolCall, i), None)
                .unwrap();
        }
        // Rotate with max 5, far-future age cutoff.
        db.audit_rotate(Some(RetentionConfig {
            retention_days: 36500,
            max_entries: 5,
        }))
        .unwrap();
        let all = db.audit_query(AuditFilter::default()).unwrap();
        assert_eq!(all.len(), 5, "must keep exactly max_entries");
        // Remaining entries are the newest (highest id).
        let ids: Vec<i64> = all.iter().map(|r| r.id).collect();
        assert!(
            ids.windows(2).all(|w| w[0] > w[1]),
            "must remain ordered newest-first"
        );
    }

    #[test]
    fn audit_rotation_drops_old_by_age() {
        let db = Db::open_in_memory().unwrap();

        // One entry from 60 days ago, one from now.
        let old = AuditEntry {
            client_id: "c".to_string(),
            kind: AuditKind::Panic,
            tool_name: None,
            params: serde_json::Value::Null,
            ts: Utc::now() - Duration::days(60),
            reverted: false,
        };
        let new = AuditEntry {
            ts: Utc::now(),
            ..old.clone()
        };

        db.audit_insert(&old, None).unwrap();
        db.audit_insert(&new, None).unwrap();

        // Default policy: 30-day retention → old entry must be pruned.
        db.audit_rotate(None).unwrap();
        let all = db.audit_query(AuditFilter::default()).unwrap();
        assert_eq!(
            all.len(),
            1,
            "60-day-old entry must be pruned by default 30d policy"
        );
    }

    #[test]
    fn audit_rotation_noop_when_within_limits() {
        let db = Db::open_in_memory().unwrap();
        for i in 0..5i64 {
            db.audit_insert(&make_entry("c", AuditKind::ToolCall, i), None)
                .unwrap();
        }
        // Far-future age cutoff, huge cap: nothing should be removed.
        db.audit_rotate(Some(RetentionConfig {
            retention_days: 36500,
            max_entries: 100_000,
        }))
        .unwrap();
        assert_eq!(db.audit_query(AuditFilter::default()).unwrap().len(), 5);
    }

    // ── AuditSink trait ──────────────────────────────────────────────────────

    #[test]
    fn audit_sink_tool_call_one_record_one_entry() {
        let db = Db::open_in_memory().unwrap();
        db.record(make_entry("mcp-client", AuditKind::ToolCall, 0));
        let all = db.audit_query(AuditFilter::default()).unwrap();
        assert_eq!(
            all.len(),
            1,
            "one AuditSink::record → exactly one ai_action_log row"
        );
        assert_eq!(all[0].entry.client_id, "mcp-client");
        assert_eq!(all[0].entry.kind, AuditKind::ToolCall);
    }

    #[test]
    fn audit_sink_resource_read_one_record_one_entry() {
        let db = Db::open_in_memory().unwrap();
        db.record(make_entry("mcp-client", AuditKind::ResourceRead, 0));
        let all = db.audit_query(AuditFilter::default()).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].entry.kind, AuditKind::ResourceRead);
    }

    #[test]
    fn audit_sink_all_kinds_round_trip() {
        let db = Db::open_in_memory().unwrap();
        let kinds = [
            AuditKind::ToolCall,
            AuditKind::ResourceRead,
            AuditKind::Consent,
            AuditKind::Panic,
            AuditKind::Denied,
        ];
        for kind in &kinds {
            db.record(make_entry("c", kind.clone(), 0));
        }
        let all = db.audit_query(AuditFilter::default()).unwrap();
        assert_eq!(
            all.len(),
            kinds.len(),
            "every kind must produce exactly one row"
        );
        // Spot-check all kinds are stored and retrievable.
        for kind in &kinds {
            let filtered = db
                .audit_query(AuditFilter {
                    kind: Some(kind.clone()),
                    ..Default::default()
                })
                .unwrap();
            assert_eq!(
                filtered.len(),
                1,
                "kind {:?} must have exactly one row",
                kind
            );
        }
    }

    #[test]
    fn audit_document_ref_stored_and_returned() {
        let db = Db::open_in_memory().unwrap();
        let entry = make_entry("c", AuditKind::ToolCall, 0);
        db.audit_insert(&entry, Some("/docs/art.drawkov")).unwrap();

        let all = db.audit_query(AuditFilter::default()).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].document_ref.as_deref(), Some("/docs/art.drawkov"));
    }

    #[test]
    fn audit_reverted_flag_round_trips() {
        let db = Db::open_in_memory().unwrap();
        let mut entry = make_entry("c", AuditKind::ToolCall, 0);
        entry.reverted = true;
        db.audit_insert(&entry, None).unwrap();

        let all = db.audit_query(AuditFilter::default()).unwrap();
        assert!(all[0].entry.reverted);
    }
}
