//! The write contract: every action the UI, MCP server, or macro engine can submit.
//!
//! `Command` is serde-tagged with `type` (canon §4):
//! ```json
//! { "type": "draw_pixel", "layer": 0, "at": {"x": 1, "y": 2}, "color": "#ff0000ff" }
//! ```
//!
//! The `SetPixels` variant accepts up to **100 000 entries per call** for atomic
//! batch updates; the core applier validates this limit before applying.
//!
//! `cost_px_ops` returns a pixel-operation cost estimate for rate-limiting.
//! For commands whose cost depends on document state (e.g. `ClearLayer`,
//! `FillBucket`), this returns 0 and the applier accounts for the actual cost.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::ids::{BlendMode, Color, ColorMode, Coord, TagDirection};
use crate::model::{Palette, PixelBuffer};

/// A single `(coordinate, color)` entry in a [`Command::SetPixels`] batch.
///
/// Serialised as `{ "at": {"x":..,"y":..}, "color": "..." }` to match the
/// TypeScript IPC contract (`Array<{ at, color }>`, canon §4).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct PixelEntry {
    pub at: Coord,
    pub color: Color,
}

/// Rigid / reflective transform op applied to the active selection.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TransformOp {
    FlipH,
    FlipV,
    RotateCw,
    RotateCcw,
    Rotate180,
}

/// Every action that can mutate a document.
///
/// Serialised as an internally-tagged JSON object with `"type"` in snake_case.
/// Enum variants without fields serialise as `{"type":"undo"}` etc.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Command {
    // ── Document ─────────────────────────────────────────────────────────
    /// Create a new blank document (replaces the current one after confirmation).
    NewDocument {
        width: u32,
        height: u32,
        mode: ColorMode,
        /// Optional initial palette; if `None` the core creates a default palette.
        palette: Option<Palette>,
    },

    // ── Draw / Edit ───────────────────────────────────────────────────────
    /// Set a single pixel.
    DrawPixel {
        /// Target layer index; `None` = active layer.
        layer: Option<usize>,
        /// Target layer by UUID (from `get_layers`); resolved atomically in the applier. Precedence over `layer_name`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_id: Option<String>,
        /// Target layer by name (error if ambiguous); resolved atomically in the applier.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_name: Option<String>,
        /// Target frame index; `None` = active frame.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        frame: Option<usize>,
        at: Coord,
        color: Color,
    },

    /// Set a batch of pixels atomically. **Cap: ≤ 100 000 entries** (validated by applier).
    SetPixels {
        /// Target layer index; `None` = active layer.
        layer: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_name: Option<String>,
        /// Target frame index; `None` = active frame.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        frame: Option<usize>,
        /// List of `{ at, color }` entries.
        pixels: Vec<PixelEntry>,
    },

    /// Erase a single pixel (set to transparent).
    Erase {
        /// Target layer index; `None` = active layer.
        layer: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_name: Option<String>,
        /// Target frame index; `None` = active frame.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        frame: Option<usize>,
        at: Coord,
    },

    /// Erase all pixels on a layer.
    ClearLayer {
        /// Legacy z-index tombstone — deserialize/compat only; NEVER authored, rejected at apply. Do not remove.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_name: Option<String>,
        /// Target frame index; `None` = active frame.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        frame: Option<usize>,
    },

    /// Draw a straight line using Bresenham's algorithm.
    DrawLine {
        /// Target layer index; `None` = active layer.
        layer: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_name: Option<String>,
        /// Target frame index; `None` = active frame.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        frame: Option<usize>,
        from: Coord,
        to: Coord,
        color: Color,
    },

    /// Draw a rectangle outline or filled rectangle.
    DrawRect {
        /// Target layer index; `None` = active layer.
        layer: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_name: Option<String>,
        /// Target frame index; `None` = active frame.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        frame: Option<usize>,
        /// One corner of the rectangle.
        from: Coord,
        /// The opposite corner (inclusive).
        to: Coord,
        color: Color,
        /// If `true`, fill the interior; otherwise draw only the outline.
        filled: bool,
    },
    /// Draw an ellipse (axis-aligned) outline or filled ellipse.
    DrawEllipse {
        /// Target layer index; `None` = active layer.
        layer: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_name: Option<String>,
        /// Target frame index; `None` = active frame.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        frame: Option<usize>,
        center: Coord,
        /// Horizontal radius.
        rx: u32,
        /// Vertical radius.
        ry: u32,
        color: Color,
        /// If `true`, fill the interior; otherwise draw only the outline.
        filled: bool,
    },

    /// Draw a smooth curve through the given control/spline points.
    DrawCurve {
        /// Target layer index; `None` = active layer.
        layer: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_name: Option<String>,
        /// Target frame index; `None` = active frame.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        frame: Option<usize>,
        /// Two or more points defining the curve; first and last are endpoints.
        points: Vec<Coord>,
        color: Color,
    },

    /// Flood-fill starting at `at` with `color`.
    FillBucket {
        /// Target layer index; `None` = active layer.
        layer: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_name: Option<String>,
        /// Target frame index; `None` = active frame.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        frame: Option<usize>,
        at: Coord,
        color: Color,
    },

    // ── Selection ─────────────────────────────────────────────────────────
    /// Define a rectangular selection region from `from` to `to` (inclusive corners).
    SelectRegion {
        /// Target layer index; `None` = active layer.
        layer: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_name: Option<String>,
        /// One corner of the selection.
        from: Coord,
        /// The opposite corner.
        to: Coord,
    },

    /// Translate the current selection by `(dx, dy)` pixels.
    MoveSelection { dx: i32, dy: i32 },

    /// Copy the current selection to the internal clipboard.
    Copy,

    /// Paste the clipboard contents.
    Paste {
        /// Paste top-left; `None` = centre of canvas.
        at: Option<Coord>,
        /// Target layer index; `None` = active layer.
        layer: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_name: Option<String>,
    },

    /// Delete pixels within the current selection.
    DeleteSelection,

    /// Define a freeform selection from an explicit pixel mask (lasso / wand).
    SelectMask {
        /// Target layer index; `None` = active layer.
        layer: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_name: Option<String>,
        /// Selected canvas pixels.
        pixels: Vec<Coord>,
    },

    /// Clear the active selection (deselect); pixels are untouched.
    ClearSelection,

    /// Flip or rotate the active selection in place (anchored at its bbox top-left, clipped to canvas).
    TransformSelection { op: TransformOp },

    /// Nearest-neighbour resample the active selection's bbox content into a `width`×`height` rect at `origin`.
    ScaleSelection {
        origin: Coord,
        width: u32,
        height: u32,
    },

    // ── Layers ────────────────────────────────────────────────────────────
    /// Create a new layer.
    NewLayer {
        /// New layer name; `None` = the core assigns a default name.
        name: Option<String>,
        /// Insert above this layer index; `None` = top of the stack.
        above: Option<usize>,
    },

    /// Delete a layer and all its cels.
    DeleteLayer {
        /// Legacy z-index tombstone — deserialize/compat only; NEVER authored, rejected at apply. Do not remove.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_name: Option<String>,
    },

    /// Rename a layer.
    RenameLayer {
        /// Legacy z-index tombstone — deserialize/compat only; NEVER authored, rejected at apply. Do not remove.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_name: Option<String>,
        name: String,
    },

    /// Change a layer's stacking z-order.
    ReorderLayer {
        /// Legacy z-index tombstone (target) — deserialize/compat only; NEVER authored, rejected at apply. Do not remove.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_name: Option<String>,
        z_order: i32,
    },

    /// Set the active (focused) layer.
    SetActiveLayer {
        /// Legacy z-index tombstone — deserialize/compat only; NEVER authored, rejected at apply. Do not remove.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_name: Option<String>,
    },

    /// Adjust a layer's opacity (0.0 – 1.0).
    SetLayerOpacity {
        /// Legacy z-index tombstone — deserialize/compat only; NEVER authored, rejected at apply. Do not remove.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_name: Option<String>,
        opacity: f32,
    },

    /// Change a layer's blend mode.
    SetBlendMode {
        /// Legacy z-index tombstone — deserialize/compat only; NEVER authored, rejected at apply. Do not remove.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_name: Option<String>,
        blend_mode: BlendMode,
    },

    /// Merge `layer` down into the layer directly below it, flattening the two.
    MergeLayer {
        /// Legacy z-index tombstone — deserialize/compat only; NEVER authored, rejected at apply. Do not remove.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_name: Option<String>,
    },

    /// Show or hide a layer.
    SetLayerVisible {
        /// Legacy z-index tombstone — deserialize/compat only; NEVER authored, rejected at apply. Do not remove.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_name: Option<String>,
        visible: bool,
    },

    /// Lock or unlock a layer (locked layers reject pixel writes).
    SetLayerLocked {
        /// Legacy z-index tombstone — deserialize/compat only; NEVER authored, rejected at apply. Do not remove.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_name: Option<String>,
        locked: bool,
    },

    /// Duplicate a layer (deep copy of all its cels) directly above the source.
    DuplicateLayer {
        /// Legacy z-index tombstone — deserialize/compat only (persisted macros/exports); NEVER authored by FE/MCP, rejected at apply. Do not remove.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_name: Option<String>,
    },

    /// Assign a layer to a group (folder); `None` removes it from any group.
    /// `group_id` is the UUID (as a string) of the group-parent layer.
    SetLayerGroup {
        /// Legacy z-index tombstone — deserialize/compat only (persisted macros/exports); NEVER authored by FE/MCP, rejected at apply. Do not remove.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<usize>,
        /// Target layer by UUID (from `get_layers`); resolved atomically in the applier. Precedence over `layer_name`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_id: Option<String>,
        /// Target layer by name (error if ambiguous); resolved atomically in the applier.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_name: Option<String>,
        group_id: Option<String>,
    },

    /// Import decoded image pixels as a new layer.
    ///
    /// `buffer` is already sized to the document's dimensions (the app layer
    /// fits / clips the source image before submitting). A new layer is inserted
    /// above `above` (top of the stack when `None`) and `buffer` is placed on its
    /// `frame` cel (active frame when `None`). Applied as one atomic, undoable
    /// command. Constructed by the native import path and the MCP `import_image` tool.
    ImportLayer {
        /// New layer name; `None` = the core assigns a default name.
        name: Option<String>,
        /// Insert above this layer index; `None` = top of the stack.
        above: Option<usize>,
        /// Target frame index; `None` = active frame.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        frame: Option<usize>,
        /// Canvas-sized pixel buffer to place on the new layer's cel.
        buffer: PixelBuffer,
    },

    // ── Palette ───────────────────────────────────────────────────────────
    /// Replace the document's entire palette.
    SetPalette { palette: Palette },

    /// Set the RGBA value of a specific palette colour slot.
    SetColorIndex {
        index: u16,
        /// Must be a Rgba colour in non-indexed mode; validated by applier.
        color: Color,
    },

    /// Remap palette indices across the canvas: `mapping[i]` is the new index for
    /// old index `i`; the table covers the full palette.
    RemapPalette { mapping: Vec<u16> },

    // ── Animation ─────────────────────────────────────────────────────────
    /// Insert a blank frame.
    AddFrame {
        /// Insert after this frame index; `None` = append at end.
        after: Option<usize>,
    },

    /// Delete a frame and all its cels.
    DeleteFrame { index: usize },

    /// Duplicate a frame (deep copy of all its cels).
    DuplicateFrame { index: usize },

    /// Move a frame to a new index in the timeline.
    ReorderFrame { index: usize, to_index: usize },

    /// Set the active (scrubbed) frame.
    SetActiveFrame { index: usize },

    /// Set the display duration of a frame.
    SetFrameDuration { index: usize, duration_ms: u32 },

    /// Configure onion skinning for the viewport.
    SetOnionSkin {
        enabled: bool,
        /// Number of preceding frames to ghost.
        prev_frames: u32,
        /// Number of following frames to ghost.
        next_frames: u32,
    },

    /// Create a named animation tag over a frame range.
    AddFrameTag {
        name: String,
        from_frame: usize,
        to_frame: usize,
        direction: TagDirection,
    },

    /// Link the `(frame, layer)` cel to `linked_frame`'s cel on the same layer so
    /// they share pixel data.
    LinkCel {
        frame: usize,
        layer: usize,
        linked_frame: usize,
    },

    // ── History ───────────────────────────────────────────────────────────
    /// Undo the last command in the actor's history stack.
    Undo,

    /// Redo the last undone command in the actor's history stack.
    Redo,

    /// Surgically undo a SPECIFIC past command by its history id.
    ///
    /// The `id` is the `history_id` returned in the [`Receipt`] of every mutating
    /// command. Only the actor that created the entry may undo it. The target
    /// need not be the most recent command: the engine restores the pixels that
    /// were underneath and replays later non-conflicting commands.
    UndoEntry { id: Uuid },
}

impl Command {
    /// Estimated pixel-operation cost for rate-limiting.
    ///
    /// Returns a conservative over-estimate based only on the command parameters.
    /// Commands whose cost is unknowable without document state (`ClearLayer`,
    /// `FillBucket`, etc.) return 0; the core applier charges the real cost at
    /// apply time.
    pub fn cost_px_ops(&self) -> u64 {
        match self {
            Command::DrawPixel { .. } => 1,
            Command::Erase { .. } => 1,

            Command::SetPixels { pixels, .. } => pixels.len() as u64,

            // Cost unknown without canvas size; applier charges actual cost.
            Command::ClearLayer { .. } => 0,

            Command::DrawLine { from, to, .. } => {
                let dx = from.x.abs_diff(to.x) as u64;
                let dy = from.y.abs_diff(to.y) as u64;
                dx.max(dy) + 1
            }

            Command::DrawRect {
                from, to, filled, ..
            } => {
                let width = from.x.abs_diff(to.x) as u64 + 1;
                let height = from.y.abs_diff(to.y) as u64 + 1;
                if *filled {
                    width * height
                } else {
                    2 * (width + height).saturating_sub(2)
                }
            }

            Command::DrawEllipse { rx, ry, filled, .. } => {
                if *filled {
                    3 * (*rx as u64) * (*ry as u64)
                } else {
                    4 * (*rx as u64 + *ry as u64)
                }
            }

            Command::DrawCurve { points, .. } => {
                // Estimate: each segment adds ~10 px of rasterised output.
                (points.len().saturating_sub(1) as u64) * 10 + 1
            }

            // Cost depends on fill area — unknowable without flood-fill.
            Command::FillBucket { .. } => 0,

            Command::ImportLayer { buffer, .. } => buffer.iter_nonempty().count() as u64,

            // All other commands don't directly touch pixel data.
            _ => 0,
        }
    }

    /// Stable snake_case label for this command, identical to its serde `type`
    /// tag. Recorded on each history entry so `get_history` can name past strokes
    /// without re-serialising the (possibly large) command payload.
    pub fn label(&self) -> &'static str {
        match self {
            Command::NewDocument { .. } => "new_document",
            Command::DrawPixel { .. } => "draw_pixel",
            Command::SetPixels { .. } => "set_pixels",
            Command::Erase { .. } => "erase",
            Command::ClearLayer { .. } => "clear_layer",
            Command::DrawLine { .. } => "draw_line",
            Command::DrawRect { .. } => "draw_rect",
            Command::DrawEllipse { .. } => "draw_ellipse",
            Command::DrawCurve { .. } => "draw_curve",
            Command::FillBucket { .. } => "fill_bucket",
            Command::SelectRegion { .. } => "select_region",
            Command::MoveSelection { .. } => "move_selection",
            Command::Copy => "copy",
            Command::Paste { .. } => "paste",
            Command::DeleteSelection => "delete_selection",
            Command::SelectMask { .. } => "select_mask",
            Command::ClearSelection => "clear_selection",
            Command::TransformSelection { .. } => "transform_selection",
            Command::ScaleSelection { .. } => "scale_selection",
            Command::NewLayer { .. } => "new_layer",
            Command::DeleteLayer { .. } => "delete_layer",
            Command::RenameLayer { .. } => "rename_layer",
            Command::ReorderLayer { .. } => "reorder_layer",
            Command::SetActiveLayer { .. } => "set_active_layer",
            Command::SetLayerOpacity { .. } => "set_layer_opacity",
            Command::SetBlendMode { .. } => "set_blend_mode",
            Command::MergeLayer { .. } => "merge_layer",
            Command::SetLayerVisible { .. } => "set_layer_visible",
            Command::SetLayerLocked { .. } => "set_layer_locked",
            Command::DuplicateLayer { .. } => "duplicate_layer",
            Command::SetLayerGroup { .. } => "set_layer_group",
            Command::ImportLayer { .. } => "import_layer",
            Command::SetPalette { .. } => "set_palette",
            Command::SetColorIndex { .. } => "set_color_index",
            Command::RemapPalette { .. } => "remap_palette",
            Command::AddFrame { .. } => "add_frame",
            Command::DeleteFrame { .. } => "delete_frame",
            Command::DuplicateFrame { .. } => "duplicate_frame",
            Command::ReorderFrame { .. } => "reorder_frame",
            Command::SetActiveFrame { .. } => "set_active_frame",
            Command::SetFrameDuration { .. } => "set_frame_duration",
            Command::SetOnionSkin { .. } => "set_onion_skin",
            Command::AddFrameTag { .. } => "add_frame_tag",
            Command::LinkCel { .. } => "link_cel",
            Command::Undo => "undo",
            Command::Redo => "redo",
            Command::UndoEntry { .. } => "undo_entry",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{Color, ColorMode, Coord};

    fn draw_pixel() -> Command {
        Command::DrawPixel {
            layer: Some(0),
            layer_id: None,
            layer_name: None,
            frame: None,
            at: Coord { x: 10, y: 20 },
            color: Color::Rgba(255, 0, 0, 255),
        }
    }

    #[test]
    fn draw_pixel_serde_type_tag() {
        let json = serde_json::to_string(&draw_pixel()).unwrap();
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["type"], "draw_pixel");
        assert_eq!(v["color"], "#ff0000ff");
        assert_eq!(v["at"]["x"], 10);
        assert_eq!(v["at"]["y"], 20);
    }

    #[test]
    fn draw_pixel_round_trip() {
        let cmd = draw_pixel();
        let json = serde_json::to_string(&cmd).unwrap();
        let cmd2: Command = serde_json::from_str(&json).unwrap();
        let json2 = serde_json::to_string(&cmd2).unwrap();
        assert_eq!(json, json2);
    }

    #[test]
    fn set_pixels_round_trip() {
        let cmd = Command::SetPixels {
            layer: None,
            layer_id: None,
            layer_name: None,
            frame: None,
            pixels: vec![
                PixelEntry {
                    at: Coord { x: 0, y: 0 },
                    color: Color::Rgba(1, 2, 3, 4),
                },
                PixelEntry {
                    at: Coord { x: 1, y: 1 },
                    color: Color::Index(5),
                },
            ],
        };
        let json = serde_json::to_string(&cmd).unwrap();
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["type"], "set_pixels");
        // Re-deserialise
        let cmd2: Command = serde_json::from_str(&json).unwrap();
        let json2 = serde_json::to_string(&cmd2).unwrap();
        assert_eq!(json, json2);
    }

    #[test]
    fn undo_redo_unit_variants() {
        let ju = serde_json::to_string(&Command::Undo).unwrap();
        let jr = serde_json::to_string(&Command::Redo).unwrap();
        assert_eq!(ju, r#"{"type":"undo"}"#);
        assert_eq!(jr, r#"{"type":"redo"}"#);
    }

    #[test]
    fn undo_entry_serde_and_label() {
        let cmd = Command::UndoEntry { id: Uuid::nil() };
        let json = serde_json::to_string(&cmd).unwrap();
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["type"], "undo_entry");
        assert_eq!(v["id"], "00000000-0000-0000-0000-000000000000");
        let cmd2: Command = serde_json::from_str(&json).unwrap();
        assert_eq!(serde_json::to_string(&cmd2).unwrap(), json);
        assert_eq!(cmd.label(), "undo_entry");
        assert_eq!(cmd.cost_px_ops(), 0);
    }

    #[test]
    fn label_matches_serde_tag() {
        let cases: Vec<Command> = vec![
            Command::Undo,
            Command::Redo,
            Command::Copy,
            Command::DrawPixel {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                at: Coord { x: 0, y: 0 },
                color: Color::Rgba(0, 0, 0, 255),
            },
        ];
        for cmd in &cases {
            let v: serde_json::Value = serde_json::to_value(cmd).unwrap();
            assert_eq!(v["type"], cmd.label());
        }
    }

    #[test]
    fn copy_delete_selection_unit_variants() {
        let jc = serde_json::to_string(&Command::Copy).unwrap();
        let jd = serde_json::to_string(&Command::DeleteSelection).unwrap();
        assert_eq!(jc, r#"{"type":"copy"}"#);
        assert_eq!(jd, r#"{"type":"delete_selection"}"#);
    }

    #[test]
    fn rename_layer_round_trip() {
        let cmd = Command::RenameLayer {
            layer: Some(2),
            layer_id: None,
            layer_name: None,
            name: "sky".into(),
        };
        let json = serde_json::to_string(&cmd).unwrap();
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["type"], "rename_layer");
        assert_eq!(v["name"], "sky");
        assert_eq!(v["layer"], 2);
    }

    #[test]
    fn add_frame_tag_round_trip() {
        let cmd = Command::AddFrameTag {
            name: "run".into(),
            from_frame: 0,
            to_frame: 7,
            direction: TagDirection::PingPong,
        };
        let json = serde_json::to_string(&cmd).unwrap();
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["type"], "add_frame_tag");
        assert_eq!(v["direction"], "ping_pong");
    }

    #[test]
    fn new_document_round_trip() {
        let cmd = Command::NewDocument {
            width: 32,
            height: 32,
            mode: ColorMode::Rgba,
            palette: None,
        };
        let json = serde_json::to_string(&cmd).unwrap();
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["type"], "new_document");
        assert_eq!(v["mode"], "rgba");
    }

    // ── cost_px_ops ───────────────────────────────────────────────────────

    #[test]
    fn cost_draw_pixel_is_one() {
        assert_eq!(draw_pixel().cost_px_ops(), 1);
    }

    #[test]
    fn cost_set_pixels_is_entry_count() {
        let cmd = Command::SetPixels {
            layer: None,
            layer_id: None,
            layer_name: None,
            frame: None,
            pixels: vec![
                PixelEntry {
                    at: Coord { x: 0, y: 0 },
                    color: Color::Rgba(0, 0, 0, 255)
                };
                250
            ],
        };
        assert_eq!(cmd.cost_px_ops(), 250);
    }

    #[test]
    fn cost_draw_rect_fill() {
        let cmd = Command::DrawRect {
            layer: None,
            layer_id: None,
            layer_name: None,
            frame: None,
            from: Coord { x: 0, y: 0 },
            to: Coord { x: 9, y: 4 },
            color: Color::Rgba(0, 0, 0, 255),
            filled: true,
        };
        assert_eq!(cmd.cost_px_ops(), 50); // 10 × 5
    }

    #[test]
    fn cost_draw_line() {
        let cmd = Command::DrawLine {
            layer: None,
            layer_id: None,
            layer_name: None,
            frame: None,
            from: Coord { x: 0, y: 0 },
            to: Coord { x: 9, y: 4 },
            color: Color::Rgba(0, 0, 0, 255),
        };
        // Chebyshev: max(9, 4) + 1 = 10
        assert_eq!(cmd.cost_px_ops(), 10);
    }

    #[test]
    fn cost_clear_and_fill_bucket_are_zero() {
        assert_eq!(
            Command::ClearLayer {
                layer: Some(0),
                layer_id: None,
                layer_name: None,
                frame: None
            }
            .cost_px_ops(),
            0
        );
        assert_eq!(
            Command::FillBucket {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                at: Coord { x: 5, y: 5 },
                color: Color::Rgba(0, 0, 0, 255)
            }
            .cost_px_ops(),
            0
        );
    }

    #[test]
    fn cost_non_pixel_ops_are_zero() {
        assert_eq!(Command::Undo.cost_px_ops(), 0);
        assert_eq!(Command::Redo.cost_px_ops(), 0);
        assert_eq!(
            Command::NewLayer {
                name: Some("x".into()),
                above: None
            }
            .cost_px_ops(),
            0
        );
    }

    // ── Reconciled wire shapes (Rust↔TS contract, canon §4) ────────────────

    #[test]
    fn aligned_variants_wire_keys() {
        let json = |c: &Command| -> serde_json::Value {
            serde_json::from_str(&serde_json::to_string(c).unwrap()).unwrap()
        };

        // select_region: { layer?, from, to } (was x/y/width/height)
        let v = json(&Command::SelectRegion {
            layer: Some(1),
            layer_id: None,
            layer_name: None,
            from: Coord { x: 1, y: 2 },
            to: Coord { x: 3, y: 4 },
        });
        assert_eq!(v["type"], "select_region");
        assert_eq!(v["layer"], 1);
        assert_eq!(v["from"]["x"], 1);
        assert_eq!(v["to"]["y"], 4);
        assert!(v.get("width").is_none());

        // move_selection: signed { dx, dy }
        let v = json(&Command::MoveSelection { dx: -2, dy: 5 });
        assert_eq!(v["type"], "move_selection");
        assert_eq!(v["dx"], -2);
        assert_eq!(v["dy"], 5);

        // paste: { at?, layer? } (layer added)
        let v = json(&Command::Paste {
            at: None,
            layer: Some(0),
            layer_id: None,
            layer_name: None,
        });
        assert_eq!(v["type"], "paste");
        assert!(v["at"].is_null());
        assert_eq!(v["layer"], 0);

        // new_layer: { name?, above? } (was name:String, position)
        let v = json(&Command::NewLayer {
            name: Some("bg".into()),
            above: Some(2),
        });
        assert_eq!(v["type"], "new_layer");
        assert_eq!(v["name"], "bg");
        assert_eq!(v["above"], 2);
        assert!(v.get("position").is_none());

        // reorder_layer: { layer, z_order } (was new_z)
        let v = json(&Command::ReorderLayer {
            layer: Some(1),
            layer_id: None,
            layer_name: None,
            z_order: 3,
        });
        assert_eq!(v["z_order"], 3);
        assert!(v.get("new_z").is_none());

        // set_blend_mode: { layer, blend_mode } (was mode)
        let v = json(&Command::SetBlendMode {
            layer: Some(0),
            layer_id: None,
            layer_name: None,
            blend_mode: BlendMode::Multiply,
        });
        assert_eq!(v["blend_mode"], "multiply");
        assert!(v.get("mode").is_none());

        // merge_layer: { layer } (into_layer dropped)
        let v = json(&Command::MergeLayer {
            layer: Some(2),
            layer_id: None,
            layer_name: None,
        });
        assert_eq!(v["layer"], 2);
        assert!(v.get("into_layer").is_none());

        // remap_palette: { mapping } (was old_index/new_index)
        let v = json(&Command::RemapPalette {
            mapping: vec![2, 0, 1],
        });
        assert_eq!(v["mapping"][0], 2);
        assert!(v.get("old_index").is_none());

        // frame index renames (was `frame`)
        assert_eq!(json(&Command::DeleteFrame { index: 4 })["index"], 4);
        assert_eq!(json(&Command::DuplicateFrame { index: 4 })["index"], 4);
        assert_eq!(json(&Command::SetActiveFrame { index: 4 })["index"], 4);
        let v = json(&Command::SetFrameDuration {
            index: 1,
            duration_ms: 120,
        });
        assert_eq!(v["index"], 1);
        assert_eq!(v["duration_ms"], 120);

        // reorder_frame: { index, to_index } (Rust field frame→index)
        let v = json(&Command::ReorderFrame {
            index: 0,
            to_index: 3,
        });
        assert_eq!(v["type"], "reorder_frame");
        assert_eq!(v["index"], 0);
        assert_eq!(v["to_index"], 3);
        assert!(v.get("frame").is_none());

        // set_onion_skin: { enabled, prev_frames, next_frames } (was count/opacity)
        let v = json(&Command::SetOnionSkin {
            enabled: true,
            prev_frames: 2,
            next_frames: 1,
        });
        assert_eq!(v["prev_frames"], 2);
        assert_eq!(v["next_frames"], 1);
        assert!(v.get("count").is_none());
        assert!(v.get("opacity").is_none());

        // link_cel: { frame, layer, linked_frame } (was to_frame/to_layer)
        let v = json(&Command::LinkCel {
            frame: 3,
            layer: 0,
            linked_frame: 2,
        });
        assert_eq!(v["linked_frame"], 2);
        assert!(v.get("to_frame").is_none());
        assert!(v.get("to_layer").is_none());

        // new layer/anim variants present with canonical keys
        let v = json(&Command::SetLayerVisible {
            layer: Some(0),
            layer_id: None,
            layer_name: None,
            visible: false,
        });
        assert_eq!(v["type"], "set_layer_visible");
        assert_eq!(v["visible"], false);
        let v = json(&Command::SetLayerLocked {
            layer: Some(0),
            layer_id: None,
            layer_name: None,
            locked: true,
        });
        assert_eq!(v["type"], "set_layer_locked");
        assert_eq!(v["locked"], true);
        let v = json(&Command::DuplicateLayer {
            layer: Some(1),
            layer_id: None,
            layer_name: None,
        });
        assert_eq!(v["type"], "duplicate_layer");
        assert_eq!(v["layer"], 1);
        let v = json(&Command::SetLayerGroup {
            layer: Some(1),
            layer_id: None,
            layer_name: None,
            group_id: None,
        });
        assert_eq!(v["type"], "set_layer_group");
        assert!(v["group_id"].is_null());
    }
    #[test]
    fn transform_selection_serde() {
        let v = serde_json::to_value(Command::TransformSelection {
            op: TransformOp::RotateCw,
        })
        .unwrap();
        assert_eq!(v["type"], "transform_selection");
        assert_eq!(v["op"], "rotate_cw");
        let c2: Command = serde_json::from_value(v).unwrap();
        assert!(matches!(
            c2,
            Command::TransformSelection {
                op: TransformOp::RotateCw
            }
        ));
    }

    #[test]
    fn scale_selection_serde() {
        let v = serde_json::to_value(Command::ScaleSelection {
            origin: Coord { x: 2, y: 3 },
            width: 4,
            height: 5,
        })
        .unwrap();
        assert_eq!(v["type"], "scale_selection");
        assert_eq!(v["origin"]["x"], 2);
        assert_eq!(v["width"], 4);
        assert_eq!(v["height"], 5);
        let c2: Command = serde_json::from_value(v).unwrap();
        assert!(matches!(
            c2,
            Command::ScaleSelection {
                width: 4,
                height: 5,
                ..
            }
        ));
    }

    // A pre-migration persisted macro carries a bare `layer` index and no
    // layer_id/layer_name. The tombstone field must still deserialize (so the
    // applier can reject it loudly) instead of serde dropping an unknown field
    // and silently retargeting the active layer.
    #[test]
    fn legacy_layer_index_deserializes_into_tombstone() {
        let c: Command = serde_json::from_str(r#"{"type":"delete_layer","layer":1}"#).unwrap();
        assert!(matches!(
            c,
            Command::DeleteLayer {
                layer: Some(1),
                layer_id: None,
                layer_name: None,
            }
        ));
        // Draw variant legacy form too.
        let c: Command = serde_json::from_str(
            r##"{"type":"draw_pixel","layer":2,"at":{"x":0,"y":0},"color":"#ff0000ff"}"##,
        )
        .unwrap();
        assert!(matches!(
            c,
            Command::DrawPixel {
                layer: Some(2),
                layer_id: None,
                layer_name: None,
                ..
            }
        ));
    }
}
