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

/// Resolve an optional layer index to a concrete index.
///
/// `None` means "use the document's active layer".
#[inline]
pub fn resolve_layer(layer: Option<usize>, doc: &Document) -> usize {
    layer.unwrap_or(doc.active_layer)
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use drawkov_model::{BlendMode, Document, Frame, Layer, Palette, PixelBuffer};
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
    fn resolve_layer_active() {
        let doc = tiny_doc(false);
        assert_eq!(resolve_layer(None, &doc), 0);
        assert_eq!(resolve_layer(Some(5), &doc), 5);
    }
}
