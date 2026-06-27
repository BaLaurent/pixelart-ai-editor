//! Scalar and identifier types shared across every Drawkov module.
//!
//! All boundary enums use `rename_all = "snake_case"` per canon §1.
//! `Color` uses fully custom serde per canon §2 (string on the wire).

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::CoreError;

// ─── Revision ──────────────────────────────────────────────────────────────

/// Monotonically increasing document revision counter (u64).
///
/// Advanced atomically by the core applier on every successful command.
/// Used for optimistic-concurrency checks (canon §3 `Receipt.revision`).
pub type Revision = u64;

// ─── Coord ─────────────────────────────────────────────────────────────────

/// A 2-D pixel coordinate in top-left-origin integer space.
///
/// Bounds validation (x < width, y < height) is the core applier's responsibility;
/// `Coord` itself never clamps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Coord {
    pub x: u32,
    pub y: u32,
}

// ─── ColorMode ─────────────────────────────────────────────────────────────

/// Selects whether a document's pixels are addressed as full RGBA or palette indices.
///
/// Wire: `"rgba"` | `"indexed"` (canon §1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ColorMode {
    Rgba,
    Indexed,
}

// ─── Color ─────────────────────────────────────────────────────────────────

/// A colour value that crosses the IPC / MCP boundary as a **string** (canon §2).
///
/// - `Rgba(r, g, b, a)` → `"#rrggbbaa"` (lowercase hex, always 8 digits).
/// - `Index(i)` → decimal string, e.g. `"5"`.
///
/// On deserialize the wire string is disambiguated by its leading character:
/// - `'#'` prefix → RGBA hex (`#RRGGBB` sets alpha to `0xff`; `#RRGGBBAA` explicit).
///   Case-insensitive.
/// - No `'#'` → parse as decimal integer → `Index`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    Rgba(u8, u8, u8, u8),
    Index(u16),
}

impl Color {
    /// Parse a wire-format color string without mode validation.
    ///
    /// `#` prefix → RGBA hex (`#RRGGBB` alpha=0xff, `#RRGGBBAA`), case-insensitive.
    /// Otherwise → decimal integer → `Index`.
    pub fn parse_wire(s: &str) -> Result<Self, CoreError> {
        if let Some(hex) = s.strip_prefix('#') {
            let hex_lc = hex.to_ascii_lowercase();
            match hex_lc.len() {
                6 => {
                    let r = parse_hex_byte(&hex_lc[0..2], s)?;
                    let g = parse_hex_byte(&hex_lc[2..4], s)?;
                    let b = parse_hex_byte(&hex_lc[4..6], s)?;
                    Ok(Color::Rgba(r, g, b, 0xff))
                }
                8 => {
                    let r = parse_hex_byte(&hex_lc[0..2], s)?;
                    let g = parse_hex_byte(&hex_lc[2..4], s)?;
                    let b = parse_hex_byte(&hex_lc[4..6], s)?;
                    let a = parse_hex_byte(&hex_lc[6..8], s)?;
                    Ok(Color::Rgba(r, g, b, a))
                }
                _ => Err(CoreError::InvalidParams(format!(
                    "invalid hex color (expected #RRGGBB or #RRGGBBAA): {s:?}"
                ))),
            }
        } else {
            let idx = s.parse::<u16>().map_err(|_| {
                CoreError::InvalidParams(format!(
                    "invalid color index (expected decimal u16): {s:?}"
                ))
            })?;
            Ok(Color::Index(idx))
        }
    }

    /// Parse a wire-format color string **and** validate it matches `mode`.
    ///
    /// An RGBA hex string when `mode = Indexed`, or a decimal index when
    /// `mode = Rgba`, both return `Err(CoreError::InvalidParams)`.
    pub fn parse(s: &str, mode: ColorMode) -> Result<Self, CoreError> {
        let color = Self::parse_wire(s)?;
        match (&color, mode) {
            (Color::Rgba(..), ColorMode::Rgba) | (Color::Index(_), ColorMode::Indexed) => Ok(color),
            (Color::Rgba(..), ColorMode::Indexed) => Err(CoreError::InvalidParams(format!(
                "document is in indexed mode but received RGBA color: {s:?}"
            ))),
            (Color::Index(_), ColorMode::Rgba) => Err(CoreError::InvalidParams(format!(
                "document is in RGBA mode but received indexed color: {s:?}"
            ))),
        }
    }
}

fn parse_hex_byte(h: &str, original: &str) -> Result<u8, CoreError> {
    u8::from_str_radix(h, 16)
        .map_err(|_| CoreError::InvalidParams(format!("invalid hex byte in color {original:?}")))
}

impl Serialize for Color {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Color::Rgba(r, g, b, a) => {
                serializer.serialize_str(&format!("#{r:02x}{g:02x}{b:02x}{a:02x}"))
            }
            Color::Index(i) => serializer.serialize_str(&i.to_string()),
        }
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Color::parse_wire(&s).map_err(serde::de::Error::custom)
    }
}

// ─── BlendMode ─────────────────────────────────────────────────────────────

/// Layer blend mode.
///
/// Wire: snake_case (canon §1), e.g. `"ping_pong"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BlendMode {
    Normal,
    Multiply,
    Screen,
    Overlay,
    Add,
    Subtract,
    Darken,
    Lighten,
}

// ─── Actor ─────────────────────────────────────────────────────────────────

/// Who is submitting a command.
///
/// `Ai(client_id)` carries the MCP client identifier string as reported by `rmcp`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Actor {
    Human,
    Ai(String),
}

// ─── TagDirection ──────────────────────────────────────────────────────────

/// Playback direction for a `FrameTag` animation range.
///
/// Wire: `"forward"` | `"reverse"` | `"ping_pong"` (canon §1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TagDirection {
    Forward,
    Reverse,
    PingPong,
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    // ── Color serde round-trips ────────────────────────────────────────────

    #[test]
    fn color_rgba_serialize() {
        let c = Color::Rgba(255, 0, 128, 200);
        let s = serde_json::to_string(&c).unwrap();
        // Must be lowercase 8-digit hex with leading #
        assert_eq!(s, r##""#ff0080c8""##);
    }

    #[test]
    fn color_rgba_round_trip() {
        let original = Color::Rgba(10, 20, 30, 255);
        let json = serde_json::to_string(&original).unwrap();
        let decoded: Color = serde_json::from_str(&json).unwrap();
        assert_eq!(original, decoded);
    }

    #[test]
    fn color_rgba_rrggbb_alpha_defaults_to_ff() {
        // #RRGGBB with no alpha → alpha = 0xff
        let c: Color = serde_json::from_str(r##""#ff0000""##).unwrap();
        assert_eq!(c, Color::Rgba(255, 0, 0, 0xff));
    }

    #[test]
    fn color_rgba_case_insensitive() {
        let c: Color = serde_json::from_str(r##""#FF0000FF""##).unwrap();
        assert_eq!(c, Color::Rgba(255, 0, 0, 255));
    }

    #[test]
    fn color_index_round_trip() {
        let original = Color::Index(42);
        let json = serde_json::to_string(&original).unwrap();
        assert_eq!(json, r#""42""#);
        let decoded: Color = serde_json::from_str(&json).unwrap();
        assert_eq!(original, decoded);
    }

    #[test]
    fn color_index_zero_round_trip() {
        let c: Color = serde_json::from_str(r#""0""#).unwrap();
        assert_eq!(c, Color::Index(0));
    }

    #[test]
    fn color_bad_hex_rejected() {
        assert!(Color::parse_wire("#GGGGGG").is_err());
        assert!(Color::parse_wire("#12345").is_err()); // wrong length
        assert!(Color::parse_wire("#123456789").is_err()); // too long
    }

    #[test]
    fn color_bad_index_rejected() {
        assert!(Color::parse_wire("not_a_number").is_err());
        assert!(Color::parse_wire("65536").is_err()); // exceeds u16
        assert!(Color::parse_wire("-1").is_err()); // negative
    }

    #[test]
    fn color_mode_mismatch_rgba_in_indexed_rejected() {
        let result = Color::parse("#ff0000ff", ColorMode::Indexed);
        assert!(matches!(result, Err(CoreError::InvalidParams(_))));
    }

    #[test]
    fn color_mode_mismatch_index_in_rgba_rejected() {
        let result = Color::parse("5", ColorMode::Rgba);
        assert!(matches!(result, Err(CoreError::InvalidParams(_))));
    }

    #[test]
    fn color_parse_mode_valid() {
        let c = Color::parse("#ff0000ff", ColorMode::Rgba).unwrap();
        assert_eq!(c, Color::Rgba(255, 0, 0, 255));

        let i = Color::parse("7", ColorMode::Indexed).unwrap();
        assert_eq!(i, Color::Index(7));
    }

    // ── BlendMode wire format ──────────────────────────────────────────────

    #[test]
    fn blend_mode_snake_case_wire() {
        let j = serde_json::to_string(&BlendMode::Normal).unwrap();
        assert_eq!(j, r#""normal""#);
        let j2 = serde_json::to_string(&BlendMode::Multiply).unwrap();
        assert_eq!(j2, r#""multiply""#);
        let j3 = serde_json::to_string(&BlendMode::Screen).unwrap();
        assert_eq!(j3, r#""screen""#);
    }

    // ── TagDirection wire format ───────────────────────────────────────────

    #[test]
    fn tag_direction_ping_pong_wire() {
        let j = serde_json::to_string(&TagDirection::PingPong).unwrap();
        assert_eq!(j, r#""ping_pong""#);
    }
}
