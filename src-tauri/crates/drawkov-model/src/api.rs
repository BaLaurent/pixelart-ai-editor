//! Core seam traits and read-only data transfer objects.
//!
//! `drawkov-core` implements `CommandSink` and `DocRead`; `drawkov-mcp`,
//! `drawkov-macros`, and the Tauri app consume them through trait objects.
//!
//! All DTO field names match canon §3 exactly (snake_case, same as the TS mirror).
//! All read DTOs derive `schemars::JsonSchema` so the MCP layer can generate
//! JSON schemas for its tool responses without additional annotation.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::command::Command;
use crate::error::CoreError;
use crate::ids::{Actor, BlendMode, Color, ColorMode, Coord, Revision, TagDirection};
use crate::model::Document;

// ─── Receipt ───────────────────────────────────────────────────────────────

/// Returned by `CommandSink::submit` on success.
///
/// Canon §3: `{ revision: u64, affected: u64, history_id: string(uuid) }`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Receipt {
    /// New document revision after the command was applied.
    pub revision: Revision,
    /// Units affected by this command: pixels for pixel commands, structural
    /// elements (layers, frames, tags, palette entries, links) for metadata
    /// commands.  For UI progress / rate accounting and success signalling.
    pub affected: u64,
    /// UUID of the history entry created for undo/redo.
    pub history_id: Uuid,
}

// ─── CommandSink ───────────────────────────────────────────────────────────

/// Object-safe write interface into the document engine.
///
/// `drawkov-core` is the sole implementor.  All callers (MCP, macros, app-shell)
/// hold an `Arc<dyn CommandSink>`.
///
/// `expected_revision` enables optimistic-concurrency: if non-None and it
/// doesn't match the engine's current revision, the call returns
/// `Err(CoreError::StaleRevision { … })`.
pub trait CommandSink: Send + Sync {
    fn submit(
        &self,
        actor: Actor,
        cmd: Command,
        expected_revision: Option<Revision>,
    ) -> Result<Receipt, CoreError>;
}

// ─── DocRead ───────────────────────────────────────────────────────────────

/// Object-safe read interface over the live document.
///
/// `drawkov-core` exposes a `DocRead` handle to the MCP layer, the render
/// compositor, and the export pipeline.  The underlying data is protected by
/// the core's internal lock; callers never receive `&mut Document`.
pub trait DocRead: Send + Sync {
    /// Compact document metadata (dimensions, counts, current revision).
    fn info(&self) -> DocInfo;
    /// Current revision number (cheap; no lock held beyond the call).
    fn revision(&self) -> Revision;
    /// Snapshot of all layers as DTOs.
    fn layers(&self) -> Vec<LayerInfo>;
    /// Snapshot of all frames as DTOs.
    fn frames(&self) -> Vec<FrameInfo>;
    /// Current palette as a DTO.
    fn palette(&self) -> PaletteInfo;
    /// Snapshot of all frame tags.
    ///
    /// Default implementation reads tags from `document_owned()` — works
    /// correctly for any impl that already provides that method, including
    /// the Tauri `AppDocRead` forwarder. Override in `DocSnapshot` for
    /// efficiency (avoids a clone when the doc is already held).
    fn tags(&self) -> Vec<TagInfo> {
        self.document_owned()
            .tags
            .iter()
            .map(TagInfo::from_tag)
            .collect()
    }
    /// Read a rectangular region of the composited canvas (all visible layers)
    /// for the active frame. Used by callers that do not need frame targeting.
    fn get_pixels(&self, x: u32, y: u32, w: u32, h: u32) -> Result<Vec<Color>, CoreError>;
    /// Read a rectangular region from a specific frame (all visible layers).
    ///
    /// `frame = None` reads from the active frame. Reading a non-active frame
    /// MUST NOT change `active_frame` in the underlying document.
    ///
    /// Default implementation ignores `frame` and delegates to `get_pixels`.
    /// Override in impls that can efficiently address individual frames
    /// (e.g. `DocSnapshot`).
    fn get_pixels_at(
        &self,
        _frame: Option<usize>,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
    ) -> Result<Vec<Color>, CoreError> {
        self.get_pixels(x, y, w, h)
    }
    /// Read a rectangular region of a SINGLE layer×frame cel (not composited).
    ///
    /// Target the layer by UUID (`layer_id`) or name (`layer_name`); an explicit
    /// target is required. `frame = None` → active frame. A rect exceeding the
    /// canvas is rejected (`InvalidParams`); within bounds, empty cel regions read
    /// transparent. The default impl returns the composite (same as
    /// `get_pixels_at`) so non-core impls stay correct; `DocSnapshot` overrides it.
    #[allow(clippy::too_many_arguments)]
    fn get_layer_pixels_at(
        &self,
        _layer_id: Option<&str>,
        _layer_name: Option<&str>,
        frame: Option<usize>,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
    ) -> Result<Vec<Color>, CoreError> {
        self.get_pixels_at(frame, x, y, w, h)
    }
    /// Owned snapshot of the current document (for compositor / exporter).
    ///
    /// Returns an owned clone of the document. Concrete snapshot types clone
    /// the document they hold; lock-guarded or swappable handles take their
    /// snapshot here. This is the *only* whole-document accessor on the trait:
    /// no `&Document` borrow is exposed, because a live lock-guarded reader
    /// cannot hand out a stable reference.
    fn document_owned(&self) -> Document;
}

// ─── HistoryRead ─────────────────────────────────────────────────────────────

/// Object-safe read interface over the engine's undo history.
///
/// `drawkov-core` implements this on its sink; the MCP layer holds an
/// `Arc<dyn HistoryRead>` to power the `get_history` tool. It is kept separate
/// from [`DocRead`] because history lives on the applier thread, not inside the
/// `Document`, so it cannot be served from a document snapshot.
pub trait HistoryRead: Send + Sync {
    /// Most-recent-first summaries of undoable entries.
    ///
    /// `actor = Some(a)` filters to entries created by that actor; `None`
    /// returns entries from every actor. `offset` entries are skipped before
    /// `limit` are taken (pagination). At most `limit` entries are returned.
    fn history(&self, actor: Option<Actor>, offset: usize, limit: usize) -> Vec<HistorySummary>;
}

// ─── SelectionRead ───────────────────────────────────────────────────────────

/// Object-safe read interface over the active selection.
///
/// `drawkov-core` implements this on its sink; the MCP layer holds an
/// `Arc<dyn SelectionRead>` to power the `get_selection` tool and to annotate
/// mutator responses with the active selection. It is kept separate from
/// [`DocRead`] because the selection lives on the applier thread (in the
/// editor state), not inside the `Document`, so it cannot be served from a
/// document snapshot — same rationale as [`HistoryRead`].
pub trait SelectionRead: Send + Sync {
    /// The active selection, or `None` when nothing is selected (or the
    /// selection is empty). Pixel draws are clipped to the active selection,
    /// so this lets a caller explain an unexpectedly low/zero `affected`.
    fn selection(&self) -> Option<SelectionInfo>;

    /// The full active-selection pixel mask, or `None` when nothing is selected.
    ///
    /// Unlike [`selection`](Self::selection) (a compact bounds+count summary for
    /// the MCP hot path), this carries every selected pixel so the FE overlay can
    /// reconcile its mirror exactly. Callers should gate pulls (it can be large).
    fn selection_mask(&self) -> Option<SelectionMask>;
}

// Object-safety smoke test (compile-time only).
fn _assert_object_safe(
    _: &dyn CommandSink,
    _: &dyn DocRead,
    _: &dyn HistoryRead,
    _: &dyn SelectionRead,
) {
}

// ─── Read DTOs ─────────────────────────────────────────────────────────────

/// Compact document metadata.  Canon §3 `DocInfo`.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DocInfo {
    /// UUID of the document (hyphenated string).
    pub id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub color_mode: ColorMode,
    pub active_frame: u32,
    pub active_layer: u32,
    pub layer_count: u32,
    pub frame_count: u32,
    pub revision: Revision,
}

/// Layer metadata snapshot.  Canon §3 `LayerInfo`.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LayerInfo {
    /// UUID of the layer (hyphenated string).
    pub id: String,
    pub z_order: i32,
    pub name: String,
    /// Opacity in \[0.0, 1.0\].
    pub opacity: f32,
    pub blend_mode: BlendMode,
    pub visible: bool,
    pub locked: bool,
    /// UUID of the parent group layer, or `null` if top-level.
    pub group_id: Option<String>,
}

/// Frame metadata snapshot.  Canon §3 `FrameInfo`.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct FrameInfo {
    /// UUID of the frame (hyphenated string).
    pub id: String,
    pub index: u32,
    pub duration_ms: u32,
}

/// Frame-tag (animation range) snapshot.  Canon §3 `TagInfo`.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TagInfo {
    /// UUID of the tag (hyphenated string).
    pub id: String,
    pub name: String,
    pub from_frame: u32,
    pub to_frame: u32,
    pub direction: TagDirection,
}

/// Palette snapshot.  Canon §3 `PaletteInfo`.
///
/// `colors` is a list of raw RGBA quads (matches TS `[number,number,number,number][]`).
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PaletteInfo {
    /// UUID of the palette (hyphenated string).
    pub id: String,
    pub name: String,
    pub indexed: bool,
    /// RGBA quads; position in the list is the palette index.
    pub colors: Vec<[u8; 4]>,
}

/// One undoable history entry, summarised for the AI's `get_history` tool.
///
/// Carries the stable `id` (pass to `undo_command` to surgically remove the
/// entry) plus enough context for the AI to recognise which past stroke it is.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct HistorySummary {
    /// History entry id (UUID string) — pass to `undo_command` to remove it.
    pub id: String,
    /// Who created the entry: `"human"` or `"ai:<client_id>"`.
    pub actor: String,
    /// Command label (snake_case, identical to the command's serde `type` tag,
    /// e.g. `"draw_line"`).
    pub label: String,
    /// Document revision after the command was applied.
    pub revision: Revision,
    /// Units affected: pixels for pixel commands, elements for structural ones.
    pub affected: u64,
    /// RFC-3339 timestamp of when the command was applied.
    pub ts: String,
}

/// Snapshot of the active selection, surfaced to the AI by `get_selection` and
/// attached to mutator tool responses.
///
/// Pixel draws are clipped to the active selection, so a draw landing entirely
/// outside it produces `affected: 0`. Carrying this block makes that
/// self-explaining: the selection is stale/misplaced — `clear_selection` or
/// re-select to fix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SelectionInfo {
    /// Layer index the selection is bound to.
    pub layer: usize,
    /// Number of selected pixels (always ≥ 1; an empty selection reads as none).
    pub pixel_count: u64,
    /// Inclusive bounding box `[x0, y0, x1, y1]` of the selected pixels.
    pub bounds: [u32; 4],
}

/// The full active-selection pixel mask — every selected canvas pixel.
///
/// Served to the Tauri shell (`get_selection` IPC command) so the human's
/// selection overlay can be reconciled to the authoritative backend selection
/// after MCP-driven or undo/redo-restored changes. Not exposed over MCP (the
/// compact [`SelectionInfo`] covers that), so it needs no `JsonSchema`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectionMask {
    /// Layer index the selection is bound to.
    pub layer: usize,
    /// Every selected canvas pixel `(x, y)`.
    pub pixels: Vec<Coord>,
}

// ─── Conversions ───────────────────────────────────────────────────────────

impl DocInfo {
    /// Build from a live `Document` and its current revision.
    pub fn from_document(doc: &Document, revision: Revision) -> Self {
        DocInfo {
            id: doc.id.to_string(),
            name: doc.name.clone(),
            width: doc.width,
            height: doc.height,
            color_mode: doc.color_mode,
            active_frame: doc.active_frame as u32,
            active_layer: doc.active_layer as u32,
            layer_count: doc.layers.len() as u32,
            frame_count: doc.frames.len() as u32,
            revision,
        }
    }
}

impl LayerInfo {
    pub fn from_layer(layer: &crate::model::Layer) -> Self {
        LayerInfo {
            id: layer.id.to_string(),
            z_order: layer.z_order,
            name: layer.name.clone(),
            opacity: layer.opacity,
            blend_mode: layer.blend_mode,
            visible: layer.visible,
            locked: layer.locked,
            group_id: layer.group_id.map(|u| u.to_string()),
        }
    }
}

impl FrameInfo {
    pub fn from_frame(frame: &crate::model::Frame) -> Self {
        FrameInfo {
            id: frame.id.to_string(),
            index: frame.index as u32,
            duration_ms: frame.duration_ms,
        }
    }
}

impl TagInfo {
    pub fn from_tag(tag: &crate::model::FrameTag) -> Self {
        TagInfo {
            id: tag.id.to_string(),
            name: tag.name.clone(),
            from_frame: tag.from_frame as u32,
            to_frame: tag.to_frame as u32,
            direction: tag.direction,
        }
    }
}

impl PaletteInfo {
    pub fn from_palette(palette: &crate::model::Palette) -> Self {
        PaletteInfo {
            id: palette.id.to_string(),
            name: palette.name.clone(),
            indexed: palette.indexed,
            colors: palette.colors.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn receipt_serde_round_trip() {
        let r = Receipt {
            revision: 42,
            affected: 100,
            history_id: Uuid::new_v4(),
        };
        let json = serde_json::to_string(&r).unwrap();
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["revision"], 42);
        assert_eq!(v["affected"], 100);
        assert!(v["history_id"].is_string());
    }

    #[test]
    fn doc_info_serde() {
        let info = DocInfo {
            id: Uuid::new_v4().to_string(),
            name: "test".into(),
            width: 32,
            height: 32,
            color_mode: ColorMode::Rgba,
            active_frame: 0,
            active_layer: 0,
            layer_count: 2,
            frame_count: 4,
            revision: 7,
        };
        let json = serde_json::to_string(&info).unwrap();
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["color_mode"], "rgba");
        assert_eq!(v["revision"], 7);
    }

    #[test]
    fn layer_info_serde_group_id_null() {
        let info = LayerInfo {
            id: Uuid::new_v4().to_string(),
            z_order: 0,
            name: "bg".into(),
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            visible: true,
            locked: false,
            group_id: None,
        };
        let json = serde_json::to_string(&info).unwrap();
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert!(v["group_id"].is_null());
        assert_eq!(v["blend_mode"], "normal");
    }

    #[test]
    fn tag_info_direction_wire() {
        let info = TagInfo {
            id: Uuid::new_v4().to_string(),
            name: "run".into(),
            from_frame: 0,
            to_frame: 7,
            direction: TagDirection::PingPong,
        };
        let json = serde_json::to_string(&info).unwrap();
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["direction"], "ping_pong");
    }

    #[test]
    fn palette_info_serde() {
        let info = PaletteInfo {
            id: Uuid::new_v4().to_string(),
            name: "default".into(),
            indexed: false,
            colors: vec![[255, 0, 0, 255], [0, 255, 0, 255]],
        };
        let json = serde_json::to_string(&info).unwrap();
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["colors"][0], serde_json::json!([255, 0, 0, 255]));
    }
}
