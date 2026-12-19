//! Macro management: name validation and portable JSON import/export.
//!
//! Storage (SQLite, file system) is the app-shell's responsibility; this module
//! only concerns itself with the portable representation and structural validity
//! of a [`MacroDef`].
//!
//! # JSON wire format
//!
//! [`export_json`] serialises a `MacroDef` to a compact JSON string using the
//! same `Command` serde schema as the IPC layer (snake_case `"type"` tag).
//! [`import_json`] is the exact inverse; the round-trip is lossless.

use drawkov_model::{CoreError, MacroDef};

/// Maximum byte length of a macro name (UTF-8 encoded).
pub const MAX_NAME_LEN: usize = 128;

/// Validate that `name` is an acceptable macro name.
///
/// Rules:
/// - Must not be empty.
/// - Must not exceed [`MAX_NAME_LEN`] bytes.
/// - Characters must be alphanumeric or one of `' '`, `'-'`, `'_'`, `'.'`.
///
/// Returns `Err(CoreError::InvalidParams(_))` on any violation so the app-shell
/// or MCP layer can forward the error as-is.
pub fn validate_name(name: &str) -> Result<(), CoreError> {
    if name.is_empty() {
        return Err(CoreError::InvalidParams(
            "macro name must not be empty".into(),
        ));
    }
    if name.len() > MAX_NAME_LEN {
        return Err(CoreError::InvalidParams(format!(
            "macro name exceeds {MAX_NAME_LEN}-byte limit ({} bytes)",
            name.len()
        )));
    }
    for ch in name.chars() {
        if !ch.is_alphanumeric() && !matches!(ch, ' ' | '-' | '_' | '.') {
            return Err(CoreError::InvalidParams(format!(
                "macro name contains invalid character: {ch:?}"
            )));
        }
    }
    Ok(())
}

/// Serialise `m` to a portable, compact JSON string.
///
/// The format is a `MacroDef`-shaped JSON object; it round-trips through
/// [`import_json`] without loss.  `Command` variants are serialised with the
/// `"type"` snake_case tag (identical to the MCP/IPC wire format).
///
/// Returns `Err(CoreError::InvalidParams(_))` if serialisation fails (in
/// practice this cannot happen for a well-formed `MacroDef`).
pub fn export_json(m: &MacroDef) -> Result<String, CoreError> {
    serde_json::to_string(m)
        .map_err(|e| CoreError::InvalidParams(format!("macro export failed: {e}")))
}

/// Deserialise a [`MacroDef`] from a JSON string produced by [`export_json`].
///
/// Returns `Err(CoreError::InvalidParams(_))` on any parse or structural error.
pub fn import_json(json: &str) -> Result<MacroDef, CoreError> {
    serde_json::from_str(json)
        .map_err(|e| CoreError::InvalidParams(format!("macro import failed: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use drawkov_model::ids::{Color, Coord};
    use drawkov_model::{Command, MacroDef, PixelEntry};

    // ── Helpers ──────────────────────────────────────────────────────────────

    fn sample_macro() -> MacroDef {
        MacroDef {
            name: "sample".into(),
            commands: vec![
                Command::DrawPixel {
                    layer: None,
                    layer_id: None,
                    layer_name: None,
                    frame: None,
                    at: Coord { x: 3, y: 7 },
                    color: Color::Rgba(10, 20, 30, 255),
                },
                Command::Undo,
                Command::SetPixels {
                    layer: Some(1),
                    layer_id: None,
                    layer_name: None,
                    frame: None,
                    pixels: vec![PixelEntry {
                        at: Coord { x: 0, y: 0 },
                        color: Color::Rgba(0, 0, 0, 128),
                    }],
                },
            ],
        }
    }

    // ── Round-trip ───────────────────────────────────────────────────────────

    #[test]
    fn export_import_round_trip_identical() {
        let original = sample_macro();
        let json = export_json(&original).expect("export must succeed");
        let restored = import_json(&json).expect("import must succeed");

        assert_eq!(restored.name, original.name);
        assert_eq!(
            restored.commands.len(),
            original.commands.len(),
            "command count must be preserved"
        );

        // Verify first command in full detail.
        if let Command::DrawPixel {
            at, color, layer, ..
        } = &restored.commands[0]
        {
            assert_eq!(*at, Coord { x: 3, y: 7 });
            assert_eq!(*color, Color::Rgba(10, 20, 30, 255));
            assert_eq!(*layer, None);
        } else {
            panic!("commands[0] must be DrawPixel");
        }

        // Verify second command.
        assert!(matches!(restored.commands[1], Command::Undo));

        // Verify third command.
        if let Command::SetPixels { layer, pixels, .. } = &restored.commands[2] {
            assert_eq!(*layer, Some(1));
            assert_eq!(pixels.len(), 1);
            assert_eq!(pixels[0].at, Coord { x: 0, y: 0 });
            assert_eq!(pixels[0].color, Color::Rgba(0, 0, 0, 128));
        } else {
            panic!("commands[2] must be SetPixels");
        }
    }

    #[test]
    fn round_trip_empty_macro() {
        let m = MacroDef {
            name: "empty".into(),
            commands: vec![],
        };
        let json = export_json(&m).unwrap();
        let m2 = import_json(&json).unwrap();
        assert_eq!(m2.name, "empty");
        assert!(m2.commands.is_empty());
    }

    #[test]
    fn exported_json_uses_type_tag() {
        let m = sample_macro();
        let json = export_json(&m).unwrap();
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();

        assert_eq!(v["name"], "sample");
        assert_eq!(
            v["commands"][0]["type"], "draw_pixel",
            "must use snake_case type tag"
        );
        assert_eq!(v["commands"][1]["type"], "undo");
        assert_eq!(v["commands"][2]["type"], "set_pixels");
    }

    #[test]
    fn color_round_trips_as_hex_string() {
        let m = MacroDef {
            name: "colors".into(),
            commands: vec![Command::DrawPixel {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                at: Coord { x: 0, y: 0 },
                color: Color::Rgba(0xDE, 0xAD, 0xBE, 0xEF),
            }],
        };
        let json = export_json(&m).unwrap();
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(
            v["commands"][0]["color"], "#deadbeef",
            "RGBA must serialise as #rrggbbaa"
        );

        let m2 = import_json(&json).unwrap();
        if let Command::DrawPixel { color, .. } = &m2.commands[0] {
            assert_eq!(*color, Color::Rgba(0xDE, 0xAD, 0xBE, 0xEF));
        } else {
            panic!("unexpected variant after import");
        }
    }

    #[test]
    fn import_invalid_json_returns_core_error() {
        let err = import_json("not json at all").unwrap_err();
        assert!(matches!(err, CoreError::InvalidParams(_)));
    }

    #[test]
    fn import_wrong_schema_returns_core_error() {
        // Valid JSON but missing required fields.
        let err = import_json(r#"{"name": 42, "commands": "wrong"}"#).unwrap_err();
        assert!(matches!(err, CoreError::InvalidParams(_)));
    }

    // ── Name validation ──────────────────────────────────────────────────────

    #[test]
    fn valid_names_accepted() {
        for name in [
            "hello",
            "my-macro",
            "My Macro 1",
            "dot.sep",
            "under_score",
            "ABC",
        ] {
            validate_name(name).unwrap_or_else(|_| panic!("{name:?} should be a valid macro name"));
        }
    }

    #[test]
    fn empty_name_rejected() {
        assert!(
            matches!(validate_name(""), Err(CoreError::InvalidParams(_))),
            "empty name must be rejected"
        );
    }

    #[test]
    fn name_exactly_at_limit_accepted() {
        let name = "a".repeat(MAX_NAME_LEN);
        validate_name(&name).expect("name at exact limit must be valid");
    }

    #[test]
    fn name_one_over_limit_rejected() {
        let name = "a".repeat(MAX_NAME_LEN + 1);
        assert!(
            matches!(validate_name(&name), Err(CoreError::InvalidParams(_))),
            "name exceeding limit must be rejected"
        );
    }

    #[test]
    fn invalid_chars_rejected() {
        for bad in [
            "hello/world",
            "foo@bar",
            "x<y>z",
            "tab\there",
            "new\nline",
            "null\0byte",
        ] {
            assert!(
                matches!(validate_name(bad), Err(CoreError::InvalidParams(_))),
                "{bad:?} should be rejected"
            );
        }
    }
}
