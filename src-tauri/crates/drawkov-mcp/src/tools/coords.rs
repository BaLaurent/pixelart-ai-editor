//! Serde helpers for pixel-quantity fields that accept JSON floats as well as integers.
//!
//! LLMs and scripting clients frequently emit coordinates such as `3.0` or `3.7`
//! rather than the integer `3`.  serde's default `u32` deserializer rejects any
//! JSON float, causing the entire MCP call to fail before the tool body runs.
//!
//! These helpers deserialise via `f64` first, round to the nearest integer, and
//! produce a clear error for values that are genuinely out of range.  JSON
//! integers round-trip exactly because u32::MAX (≈4.3 × 10⁹) is well within
//! the lossless integer range of `f64` (2⁵³).

use serde::{Deserialize, Deserializer};

/// Accept any JSON number for a pixel quantity, rounding to the nearest `u32`.
///
/// Rejects negative, non-finite, and values exceeding `u32::MAX`.
pub fn de_u32<'de, D: Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    let v = f64::deserialize(d)?;
    if !v.is_finite() || v < 0.0 || v > u32::MAX as f64 {
        return Err(serde::de::Error::custom(format!(
            "coordinate {v} out of range [0, {}]",
            u32::MAX
        )));
    }
    Ok(v.round() as u32)
}

/// Accept any JSON number (or `null`) for an optional pixel quantity.
///
/// `null` → `None`; a number is rounded to the nearest `u32` after the same
/// finite / range check as [`de_u32`].
pub fn de_opt_u32<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u32>, D::Error> {
    let opt = Option::<f64>::deserialize(d)?;
    match opt {
        None => Ok(None),
        Some(v) => {
            if !v.is_finite() || v < 0.0 || v > u32::MAX as f64 {
                return Err(serde::de::Error::custom(format!(
                    "coordinate {v} out of range [0, {}]",
                    u32::MAX
                )));
            }
            Ok(Some(v.round() as u32))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;
    use serde_json::json;

    /// Thin wrapper to drive `de_u32` via `serde_json`.
    #[derive(Deserialize)]
    struct U32Wrapper {
        #[serde(deserialize_with = "de_u32")]
        v: u32,
    }

    /// Thin wrapper to drive `de_opt_u32` via `serde_json`.
    #[derive(Deserialize)]
    struct OptU32Wrapper {
        #[serde(default, deserialize_with = "de_opt_u32")]
        v: Option<u32>,
    }

    #[test]
    fn de_u32_rounds_float_up() {
        let w: U32Wrapper = serde_json::from_value(json!({"v": 3.7})).unwrap();
        assert_eq!(w.v, 4);
    }

    #[test]
    fn de_u32_rounds_float_down() {
        let w: U32Wrapper = serde_json::from_value(json!({"v": 3.2})).unwrap();
        assert_eq!(w.v, 3);
    }

    #[test]
    fn de_u32_accepts_plain_integer() {
        let w: U32Wrapper = serde_json::from_value(json!({"v": 5})).unwrap();
        assert_eq!(w.v, 5);
    }

    #[test]
    fn de_u32_accepts_zero() {
        let w: U32Wrapper = serde_json::from_value(json!({"v": 0})).unwrap();
        assert_eq!(w.v, 0);
    }

    #[test]
    fn de_u32_rejects_negative() {
        let err = serde_json::from_value::<U32Wrapper>(json!({"v": -1.0}));
        assert!(err.is_err(), "expected error for -1.0");
    }

    #[test]
    fn de_u32_rejects_overflow() {
        // 2^32 = 4 294 967 296 > u32::MAX and must be rejected.
        let err = serde_json::from_value::<U32Wrapper>(json!({"v": 4294967296.0}));
        assert!(err.is_err(), "expected error for value > u32::MAX");
    }

    #[test]
    fn de_opt_u32_null_gives_none() {
        let w: OptU32Wrapper = serde_json::from_value(json!({"v": null})).unwrap();
        assert_eq!(w.v, None);
    }

    #[test]
    fn de_opt_u32_absent_gives_none() {
        let w: OptU32Wrapper = serde_json::from_value(json!({})).unwrap();
        assert_eq!(w.v, None);
    }

    #[test]
    fn de_opt_u32_integer_rounds() {
        let w: OptU32Wrapper = serde_json::from_value(json!({"v": 2.0})).unwrap();
        assert_eq!(w.v, Some(2));
    }

    #[test]
    fn de_opt_u32_float_rounds() {
        let w: OptU32Wrapper = serde_json::from_value(json!({"v": 7.6})).unwrap();
        assert_eq!(w.v, Some(8));
    }

    #[test]
    fn de_opt_u32_rejects_negative() {
        let err = serde_json::from_value::<OptU32Wrapper>(json!({"v": -5.0}));
        assert!(err.is_err(), "expected error for -5.0");
    }
}
