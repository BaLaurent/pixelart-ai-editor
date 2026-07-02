//! Macro store DAO.
//!
//! A `MacroDef` is stored with its `name` as the primary key and its
//! `commands` field serialised to JSON.  `macro_save` is an upsert so recording
//! an existing macro name overwrites it.

use crate::{Db, PersistError};
use drawkov_model::MacroDef;

impl Db {
    /// Return all saved macros, ordered by name.
    pub fn macro_list(&self) -> Result<Vec<MacroDef>, PersistError> {
        let conn = self.conn.lock();
        let mut stmt =
            conn.prepare("SELECT name, command_sequence_json FROM macros ORDER BY name")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;

        let mut result = Vec::new();
        for row in rows {
            let (name, json) = row?;
            let commands = serde_json::from_str(&json)?;
            result.push(MacroDef { name, commands });
        }
        Ok(result)
    }

    /// Save or overwrite a macro (keyed by `def.name`).
    pub fn macro_save(&self, def: &MacroDef) -> Result<(), PersistError> {
        // Serialize only the commands slice; the name is stored as a column.
        let json = serde_json::to_string(&def.commands)?;
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO macros (name, command_sequence_json) VALUES (?1, ?2)
             ON CONFLICT(name) DO UPDATE
               SET command_sequence_json = excluded.command_sequence_json",
            (&def.name, &json),
        )?;
        Ok(())
    }

    /// Delete a macro by name.  No-op if the name does not exist.
    pub fn macro_delete(&self, name: &str) -> Result<(), PersistError> {
        let conn = self.conn.lock();
        conn.execute("DELETE FROM macros WHERE name = ?1", [name])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::Db;
    use drawkov_model::{Color, Command, Coord, MacroDef};

    fn sample_macro() -> MacroDef {
        MacroDef {
            name: "cross".to_string(),
            commands: vec![
                Command::DrawPixel {
                    layer: None,
                    layer_id: None,
                    layer_name: None,
                    frame: None,
                    at: Coord { x: 5, y: 5 },
                    color: Color::Rgba(255, 0, 0, 255),
                },
                Command::DrawPixel {
                    layer: None,
                    layer_id: None,
                    layer_name: None,
                    frame: None,
                    at: Coord { x: 6, y: 6 },
                    color: Color::Rgba(0, 255, 0, 255),
                },
            ],
        }
    }

    #[test]
    fn macro_list_empty_on_fresh_db() {
        let db = Db::open_in_memory().unwrap();
        assert!(db.macro_list().unwrap().is_empty());
    }

    #[test]
    fn macro_save_list_load_round_trip() {
        let db = Db::open_in_memory().unwrap();
        let m = sample_macro();
        db.macro_save(&m).unwrap();

        let list = db.macro_list().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, m.name);
        assert_eq!(list[0].commands.len(), m.commands.len());

        // Verify commands round-trip without loss by comparing JSON.
        let orig_json = serde_json::to_string(&m.commands).unwrap();
        let loaded_json = serde_json::to_string(&list[0].commands).unwrap();
        assert_eq!(
            loaded_json, orig_json,
            "command serialisation must be identical"
        );
    }

    #[test]
    fn macro_save_overwrites_same_name() {
        let db = Db::open_in_memory().unwrap();
        let mut m = sample_macro();
        db.macro_save(&m).unwrap();

        m.commands.clear();
        db.macro_save(&m).unwrap();

        let list = db.macro_list().unwrap();
        assert_eq!(list.len(), 1, "must remain a single entry after overwrite");
        assert!(
            list[0].commands.is_empty(),
            "commands should be empty after overwrite"
        );
    }

    #[test]
    fn macro_delete_removes_entry() {
        let db = Db::open_in_memory().unwrap();
        let m = sample_macro();
        db.macro_save(&m).unwrap();
        db.macro_delete(&m.name).unwrap();
        assert!(db.macro_list().unwrap().is_empty());
    }

    #[test]
    fn macro_delete_nonexistent_is_noop() {
        let db = Db::open_in_memory().unwrap();
        db.macro_delete("does-not-exist").unwrap(); // must not panic or error
    }

    #[test]
    fn macro_multiple_round_trip() {
        let db = Db::open_in_memory().unwrap();
        let m1 = sample_macro();
        let m2 = MacroDef {
            name: "empty".to_string(),
            commands: vec![],
        };
        db.macro_save(&m1).unwrap();
        db.macro_save(&m2).unwrap();

        let list = db.macro_list().unwrap();
        assert_eq!(list.len(), 2);
        // Ordered by name: "cross" < "empty"
        assert_eq!(list[0].name, "cross");
        assert_eq!(list[1].name, "empty");
        assert!(list[1].commands.is_empty());
    }
}
