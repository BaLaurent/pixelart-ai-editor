//! Recent-projects DAO.
//!
//! Projects are keyed by filesystem path.  `recent_push` deduplicates: if the
//! same path is pushed again the entry is updated in place (new name, new
//! timestamp).  After every push the list is trimmed to at most
//! [`RECENT_CAP`] entries, removing the oldest by `opened_at`.
//!
//! `recent_list` returns entries ordered most-recent-first.

use crate::{Db, PersistError};
use chrono::{DateTime, Utc};

/// Maximum number of recent-project entries to keep.
const RECENT_CAP: usize = 20;

/// One recent-project record.
#[derive(Debug, Clone, PartialEq)]
pub struct RecentProject {
    /// Absolute path of the `.drawkov` file.
    pub path: String,
    /// Display name (file stem or user-assigned title).
    pub name: String,
    /// When the project was last opened (UTC).
    pub opened_at: DateTime<Utc>,
}

impl Db {
    /// List recent projects, most-recent-first.
    pub fn recent_list(&self) -> Result<Vec<RecentProject>, PersistError> {
        let conn = self.conn.lock();
        let mut stmt = conn
            .prepare("SELECT path, name, opened_at FROM recent_projects ORDER BY opened_at DESC")?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;

        let mut results = Vec::new();
        for row in rows {
            let (path, name, ts_str) = row?;
            let opened_at = DateTime::parse_from_rfc3339(&ts_str)
                .map_err(|e| PersistError::Parse(e.to_string()))?
                .with_timezone(&Utc);
            results.push(RecentProject {
                path,
                name,
                opened_at,
            });
        }
        Ok(results)
    }

    /// Record that `project` was opened.
    ///
    /// Deduplicates by `path` (upsert).  After inserting, the list is trimmed
    /// to [`RECENT_CAP`] entries (keeping the most-recently-opened).
    pub fn recent_push(&self, project: RecentProject) -> Result<(), PersistError> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO recent_projects (path, name, opened_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(path) DO UPDATE
               SET name = excluded.name, opened_at = excluded.opened_at",
            (
                &project.path,
                &project.name,
                &project.opened_at.to_rfc3339(),
            ),
        )?;
        // Trim to cap, keeping the RECENT_CAP most-recently-opened entries.
        conn.execute(
            "DELETE FROM recent_projects WHERE path NOT IN (
               SELECT path FROM recent_projects ORDER BY opened_at DESC LIMIT ?1
             )",
            [RECENT_CAP as i64],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    fn base_ts() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2024-01-01T00:00:00+00:00")
            .unwrap()
            .with_timezone(&Utc)
    }

    fn proj(path: &str, name: &str, offset_secs: i64) -> RecentProject {
        RecentProject {
            path: path.to_string(),
            name: name.to_string(),
            opened_at: base_ts() + Duration::seconds(offset_secs),
        }
    }

    #[test]
    fn recent_empty_on_fresh_db() {
        let db = crate::Db::open_in_memory().unwrap();
        assert!(db.recent_list().unwrap().is_empty());
    }

    #[test]
    fn recent_dedup_by_path() {
        let db = crate::Db::open_in_memory().unwrap();
        db.recent_push(proj("/a/b.drawkov", "First", 0)).unwrap();
        db.recent_push(proj("/a/b.drawkov", "Updated", 100))
            .unwrap();

        let list = db.recent_list().unwrap();
        assert_eq!(list.len(), 1, "duplicate path must produce only one entry");
        assert_eq!(list[0].name, "Updated");
    }

    #[test]
    fn recent_ordered_most_recent_first() {
        let db = crate::Db::open_in_memory().unwrap();
        db.recent_push(proj("/a", "A", 0)).unwrap();
        db.recent_push(proj("/b", "B", 200)).unwrap();
        db.recent_push(proj("/c", "C", 100)).unwrap();

        let list = db.recent_list().unwrap();
        let names: Vec<&str> = list.iter().map(|p| p.name.as_str()).collect();
        // B opened last (+200 s), then C (+100 s), then A (0)
        assert_eq!(names, vec!["B", "C", "A"]);
    }

    #[test]
    fn recent_cap_enforced() {
        let db = crate::Db::open_in_memory().unwrap();
        for i in 0..(RECENT_CAP + 5) {
            db.recent_push(proj(&format!("/p/{i}"), &format!("P{i}"), i as i64))
                .unwrap();
        }
        let list = db.recent_list().unwrap();
        assert_eq!(list.len(), RECENT_CAP, "must not exceed RECENT_CAP");
        // The most recently pushed entry should be first.
        assert_eq!(list[0].path, format!("/p/{}", RECENT_CAP + 4));
    }
}
