//! Key/value settings store and typed `Settings` DAO.
//!
//! Raw access (`settings_get` / `settings_set`) is available for callers that
//! want to persist arbitrary string values.  The typed helpers
//! (`settings_load` / `settings_store`) serialize the full `Settings` DTO as a
//! single JSON blob under the well-known key `"app_settings"`.

use crate::{Db, PersistError};
use drawkov_model::Settings;

/// Key used to store the serialised `Settings` blob.
const APP_SETTINGS_KEY: &str = "app_settings";

impl Db {
    /// Retrieve the raw string value for `key`, or `None` if absent.
    pub fn settings_get(&self, key: &str) -> Result<Option<String>, PersistError> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare("SELECT value FROM settings WHERE key = ?1")?;
        match stmt.query_row([key], |row| row.get::<_, String>(0)) {
            Ok(v) => Ok(Some(v)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Upsert `value` at `key`.
    pub fn settings_set(&self, key: &str, value: &str) -> Result<(), PersistError> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            (key, value),
        )?;
        Ok(())
    }

    /// Load the typed `Settings` DTO.  Returns `Settings::default()` when no
    /// settings have been saved yet.
    pub fn settings_load(&self) -> Result<Settings, PersistError> {
        match self.settings_get(APP_SETTINGS_KEY)? {
            Some(json) => Ok(serde_json::from_str(&json)?),
            None => Ok(Settings::default()),
        }
    }

    /// Persist the typed `Settings` DTO, overwriting any previous value.
    pub fn settings_store(&self, settings: &Settings) -> Result<(), PersistError> {
        let json = serde_json::to_string(settings)?;
        self.settings_set(APP_SETTINGS_KEY, &json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Db;
    use drawkov_model::settings::{FeedbackVerbosity, OnionSkinDefaults, PortMode};

    #[test]
    fn settings_raw_get_returns_none_when_absent() {
        let db = Db::open_in_memory().unwrap();
        assert!(db.settings_get("nonexistent").unwrap().is_none());
    }

    #[test]
    fn settings_raw_round_trip() {
        let db = Db::open_in_memory().unwrap();
        db.settings_set("k", "v").unwrap();
        assert_eq!(db.settings_get("k").unwrap().as_deref(), Some("v"));
    }

    #[test]
    fn settings_raw_upsert() {
        let db = Db::open_in_memory().unwrap();
        db.settings_set("k", "first").unwrap();
        db.settings_set("k", "second").unwrap();
        assert_eq!(db.settings_get("k").unwrap().as_deref(), Some("second"));
    }

    #[test]
    fn settings_typed_defaults_when_empty() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(db.settings_load().unwrap(), Settings::default());
    }

    #[test]
    fn settings_typed_round_trip() {
        let db = Db::open_in_memory().unwrap();
        let s = Settings {
            autosave_interval_secs: 60,
            feedback_verbosity: FeedbackVerbosity::Full,
            port_mode: PortMode::Fixed(9999),
            history_limit: 50,
            default_onion: OnionSkinDefaults {
                enabled: true,
                count: 3,
                opacity: 0.25,
            },
            ..Settings::default()
        };

        db.settings_store(&s).unwrap();
        assert_eq!(db.settings_load().unwrap(), s);
    }

    #[test]
    fn settings_typed_overwrites_previous() {
        let db = Db::open_in_memory().unwrap();
        let mut s = Settings {
            history_limit: 10,
            ..Settings::default()
        };
        db.settings_store(&s).unwrap();

        s.history_limit = 999;
        db.settings_store(&s).unwrap();

        assert_eq!(db.settings_load().unwrap().history_limit, 999);
    }
}
