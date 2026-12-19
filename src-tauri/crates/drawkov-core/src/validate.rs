//! Shared validation helpers for the applier and pixel ops.
//!
//! All validation follows §3.9 of the spec: coordinates are **rejected**, never clamped.

use drawkov_model::{Color, ColorMode, CoreError, Document, Layer};

// ─── Coordinate validation ─────────────────────────────────────────────────

/// Validate that `(x, y)` is within the document canvas.
///
/// Returns `Err(InvalidParams)` if out of bounds.  **Never clamps.**
pub fn validate_coord(x: u32, y: u32, doc: &Document) -> Result<(), CoreError> {
    if x >= doc.width || y >= doc.height {
        Err(CoreError::InvalidParams(format!(
            "coordinate ({x}, {y}) is out of bounds for canvas {}×{}",
            doc.width, doc.height
        )))
    } else {
        Ok(())
    }
}

// ─── Color mode validation ─────────────────────────────────────────────────

/// Validate that `color` is consistent with `mode`.
///
/// - `Color::Rgba` is only valid when `mode == Rgba`.
/// - `Color::Index` is only valid when `mode == Indexed`.
pub fn validate_color_for_mode(color: Color, mode: ColorMode) -> Result<(), CoreError> {
    match (color, mode) {
        (Color::Rgba(..), ColorMode::Rgba) | (Color::Index(_), ColorMode::Indexed) => Ok(()),
        (Color::Rgba(..), ColorMode::Indexed) => Err(CoreError::InvalidParams(
            "document is in indexed mode but received an RGBA color".into(),
        )),
        (Color::Index(_), ColorMode::Rgba) => Err(CoreError::InvalidParams(
            "document is in RGBA mode but received a palette index".into(),
        )),
    }
}

// ─── Layer validation ──────────────────────────────────────────────────────

/// Validate that a layer index is in range.
///
/// Returns `Err(NotFound)` if the index is out of range.
pub fn validate_layer_exists(layer_idx: usize, doc: &Document) -> Result<&Layer, CoreError> {
    doc.layers
        .get(layer_idx)
        .ok_or_else(|| CoreError::NotFound(format!("layer {layer_idx}")))
}

/// Validate that a layer index is in range **and** not locked.
///
/// Returns `Err(NotFound)` if missing, `Err(LockedLayer)` if locked.
pub fn validate_layer_unlocked(layer_idx: usize, doc: &Document) -> Result<&Layer, CoreError> {
    let layer = validate_layer_exists(layer_idx, doc)?;
    if layer.locked {
        Err(CoreError::LockedLayer)
    } else {
        Ok(layer)
    }
}

// ─── Layer resolution ─────────────────────────────────────────────────────

/// Resolve a layer reference to a concrete positional index into `doc.layers`,
/// atomically (called inside the op, under the applier lock).
///
/// Precedence: `layer_id` > `layer_name` > (only when `allow_active`) active layer.
/// The z-order index (`layer`) is **never** a live target: a command carrying only
/// `layer` (legacy persisted macro) is rejected.
///
/// - `layer_id = Some(s)`: parse as UUID (`InvalidParams` if malformed); find the
///   layer whose `id` matches (`NotFound` if absent).
/// - `layer_name = Some(n)`: match by `name`; 0 matches → `NotFound`,
///   ≥2 → `InvalidParams("ambiguous layer name …, use layer_id")`, 1 → its index.
/// - `layer = Some(_)` with both id/name `None`: `InvalidParams` (index addressing removed).
/// - all `None`: `allow_active` → active layer, else `InvalidParams("layer_id or layer_name required")`.
///
/// `allow_active = true` for draw/selection ops (`None` = active, historical contract);
/// `false` for layer-management ops (delete/clear/merge/… — anti-footgun).
pub fn resolve_layer_ref(
    layer: Option<usize>,
    layer_id: Option<&str>,
    layer_name: Option<&str>,
    allow_active: bool,
    doc: &Document,
) -> Result<usize, CoreError> {
    if let Some(id_str) = layer_id {
        let uuid = uuid::Uuid::parse_str(id_str)
            .map_err(|_| CoreError::InvalidParams(format!("malformed layer_id '{id_str}'")))?;
        return doc
            .layers
            .iter()
            .position(|l| l.id == uuid)
            .ok_or_else(|| CoreError::NotFound(format!("layer_id '{id_str}'")));
    }
    if let Some(name) = layer_name {
        let mut matches = doc
            .layers
            .iter()
            .enumerate()
            .filter(|(_, l)| l.name == name)
            .map(|(i, _)| i);
        let first = matches.next();
        return match (first, matches.next()) {
            (None, _) => Err(CoreError::NotFound(format!("layer name '{name}'"))),
            (Some(_), Some(_)) => Err(CoreError::InvalidParams(format!(
                "ambiguous layer name '{name}', use layer_id"
            ))),
            (Some(i), None) => Ok(i),
        };
    }
    if layer.is_some() {
        return Err(CoreError::InvalidParams(
            "layer index addressing removed; use layer_id".to_string(),
        ));
    }
    if allow_active {
        let active = doc.active_layer;
        validate_layer_exists(active, doc)?;
        Ok(active)
    } else {
        Err(CoreError::InvalidParams(
            "layer_id or layer_name required".to_string(),
        ))
    }
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use drawkov_model::{BlendMode, Document, Frame, Layer, Palette};
    use uuid::Uuid;

    fn tiny_doc(locked_layer: bool) -> Document {
        let layer = Layer {
            id: Uuid::new_v4(),
            z_order: 0,
            name: "L".into(),
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            visible: true,
            locked: locked_layer,
            group_id: None,
        };
        let frame = Frame {
            id: Uuid::new_v4(),
            index: 0,
            duration_ms: 100,
        };
        Document {
            id: Uuid::new_v4(),
            name: "t".into(),
            width: 4,
            height: 4,
            color_mode: ColorMode::Rgba,
            active_frame: 0,
            active_layer: 0,
            layers: vec![layer],
            frames: vec![frame],
            tags: vec![],
            cels: vec![],
            palette: Palette {
                id: Uuid::new_v4(),
                name: "p".into(),
                indexed: false,
                colors: vec![],
            },
        }
    }

    #[test]
    fn oob_coord_rejected() {
        let doc = tiny_doc(false);
        assert!(
            validate_coord(4, 0, &doc).is_err(),
            "x == width should fail"
        );
        assert!(
            validate_coord(0, 4, &doc).is_err(),
            "y == height should fail"
        );
        assert!(validate_coord(3, 3, &doc).is_ok());
    }

    #[test]
    fn color_mode_mismatch() {
        assert!(validate_color_for_mode(Color::Rgba(0, 0, 0, 255), ColorMode::Indexed).is_err());
        assert!(validate_color_for_mode(Color::Index(1), ColorMode::Rgba).is_err());
        assert!(validate_color_for_mode(Color::Rgba(0, 0, 0, 255), ColorMode::Rgba).is_ok());
        assert!(validate_color_for_mode(Color::Index(0), ColorMode::Indexed).is_ok());
    }

    #[test]
    fn locked_layer_rejected() {
        let doc = tiny_doc(true);
        assert!(matches!(
            validate_layer_unlocked(0, &doc),
            Err(CoreError::LockedLayer)
        ));
    }

    #[test]
    fn missing_layer_rejected() {
        let doc = tiny_doc(false);
        assert!(matches!(
            validate_layer_unlocked(99, &doc),
            Err(CoreError::NotFound(_))
        ));
    }

    #[test]
    fn resolve_layer_ref_active_and_index_rejected() {
        let doc = tiny_doc(false);
        // No target + allow_active → active layer (0).
        assert_eq!(resolve_layer_ref(None, None, None, true, &doc).unwrap(), 0);
        // Bare index is no longer a live target: rejected.
        assert!(matches!(
            resolve_layer_ref(Some(5), None, None, true, &doc),
            Err(CoreError::InvalidParams(_))
        ));
        // Resolve by UUID.
        let id = doc.layers[0].id.to_string();
        assert_eq!(
            resolve_layer_ref(None, Some(&id), None, false, &doc).unwrap(),
            0
        );
    }

    #[test]
    fn resolve_layer_ref_by_name_and_ambiguity() {
        let mut doc = tiny_doc(false);
        // Add a second layer sharing the same name as the first ("L").
        let dup = Layer {
            id: Uuid::new_v4(),
            z_order: 1,
            name: "L".into(),
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            visible: true,
            locked: false,
            group_id: None,
        };
        doc.layers.push(dup);
        // Two layers named "L" → ambiguous.
        assert!(matches!(
            resolve_layer_ref(None, None, Some("L"), false, &doc),
            Err(CoreError::InvalidParams(_))
        ));
        // Rename the second so the name is unique again → resolves to index 1.
        doc.layers[1].name = "Top".into();
        assert_eq!(
            resolve_layer_ref(None, None, Some("Top"), false, &doc).unwrap(),
            1
        );
        // A name that matches nothing → NotFound.
        assert!(matches!(
            resolve_layer_ref(None, None, Some("nope"), false, &doc),
            Err(CoreError::NotFound(_))
        ));
    }

    #[test]
    fn resolve_layer_ref_malformed_uuid_and_no_target() {
        let doc = tiny_doc(false);
        // Non-UUID layer_id → InvalidParams (not NotFound).
        assert!(matches!(
            resolve_layer_ref(None, Some("not-a-uuid"), None, true, &doc),
            Err(CoreError::InvalidParams(_))
        ));
        // Valid-but-unknown UUID → NotFound.
        let ghost = Uuid::new_v4().to_string();
        assert!(matches!(
            resolve_layer_ref(None, Some(&ghost), None, true, &doc),
            Err(CoreError::NotFound(_))
        ));
        // Management op (allow_active = false) with no target → InvalidParams (anti-wipe).
        assert!(matches!(
            resolve_layer_ref(None, None, None, false, &doc),
            Err(CoreError::InvalidParams(_))
        ));
    }
}
