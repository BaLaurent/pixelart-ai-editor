//! Selection tools: define / move / copy / paste / transform the active selection.
//!
//! These mirror the selection commands the human user drives from the UI, exposed
//! to the AI so it can blit (copy/paste/move), delete, flip/rotate, and resample
//! regions instead of re-emitting every pixel through `set_pixels`. The active
//! selection and clipboard live in the shared engine state, so AI and human
//! operate on the same selection.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use drawkov_model::{Actor, Command, Coord, TransformOp};
use rmcp::{
    handler::server::wrapper::Parameters,
    model::{CallToolResult, Content},
    tool, tool_router, Peer, RoleServer,
};

use crate::{error::core_to_mcp, server::DrawkovMcp};

// ─── Extension marker ────────────────────────────────────────────────────────

/// Marker trait bringing `DrawkovMcp::selection_router()` into scope.
pub trait DrawkovMcpSelectionExt {
    fn selection_router() -> rmcp::handler::server::router::tool::ToolRouter<DrawkovMcp>;
}

// ─── Parameter types ─────────────────────────────────────────────────────────

/// A single canvas coordinate (used by mask and paste params).
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct CoordParam {
    pub x: u32,
    pub y: u32,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct SelectRegionParams {
    /// Target layer by UUID (from get_layers); the z-index is NOT accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    /// Target layer by name (error if ambiguous).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_name: Option<String>,
    pub from_x: u32,
    pub from_y: u32,
    /// Opposite corner (inclusive).
    pub to_x: u32,
    pub to_y: u32,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct SelectMaskParams {
    /// Target layer by UUID (from get_layers); the z-index is NOT accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    /// Target layer by name (error if ambiguous).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_name: Option<String>,
    /// Explicit list of selected canvas pixels (lasso / wand).
    pub pixels: Vec<CoordParam>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct MoveSelectionParams {
    /// Horizontal translation in pixels (negative = left).
    pub dx: i32,
    /// Vertical translation in pixels (negative = up).
    pub dy: i32,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct PasteParams {
    /// Paste top-left; `None` = centre of canvas.
    pub at: Option<CoordParam>,
    /// Target layer by UUID (from get_layers); the z-index is NOT accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    /// Target layer by name (error if ambiguous).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_name: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct TransformSelectionParams {
    /// Flip/rotate op: `flip_h`, `flip_v`, `rotate_cw`, `rotate_ccw`, `rotate180`.
    pub op: TransformOp,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct ScaleSelectionParams {
    /// Top-left of the destination rect.
    pub origin_x: u32,
    pub origin_y: u32,
    /// Destination width in pixels.
    pub width: u32,
    /// Destination height in pixels.
    pub height: u32,
}

// ─── Helper ──────────────────────────────────────────────────────────────────

fn ok_json<T: serde::Serialize>(v: &T) -> Result<CallToolResult, rmcp::ErrorData> {
    let text = serde_json::to_string(v)
        .map_err(|e| rmcp::ErrorData::internal_error(e.to_string(), None))?;
    Ok(CallToolResult::success(vec![Content::text(text)]))
}

// ─── Tool router ─────────────────────────────────────────────────────────────

#[tool_router(router = selection_router, vis = "pub(crate)")]
impl DrawkovMcp {
    /// Read the active selection (read-only).
    #[tool(
        name = "get_selection",
        description = "Return the active selection — { layer, pixel_count, bounds:[x0,y0,x1,y1] } — or null when nothing is selected. \
                       Pixel draws are CLIPPED to the active selection, so an unexpected affected:0 usually means a stale selection \
                       is masking your draw; clear_selection (or re-select) to fix."
    )]
    pub async fn get_selection_tool(
        &self,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(&client_id, "get_selection", serde_json::Value::Null);
        ok_json(&self.selection.selection())
    }

    /// Define a rectangular selection.
    #[tool(
        name = "select_region",
        description = "Select a rectangular region (inclusive corners) for subsequent move/copy/transform."
    )]
    pub async fn select_region_tool(
        &self,
        params: Parameters<SelectRegionParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "select_region",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::SelectRegion {
            layer: None,
            layer_id: p.layer_id.clone(),
            layer_name: p.layer_name.clone(),
            from: Coord {
                x: p.from_x,
                y: p.from_y,
            },
            to: Coord {
                x: p.to_x,
                y: p.to_y,
            },
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        ok_json(&receipt)
    }

    /// Define a freeform selection from an explicit pixel mask.
    #[tool(
        name = "select_mask",
        description = "Select a freeform region from an explicit list of pixels (lasso / wand)."
    )]
    pub async fn select_mask_tool(
        &self,
        params: Parameters<SelectMaskParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "select_mask",
            serde_json::json!({ "layer_id": p.layer_id, "layer_name": p.layer_name, "count": p.pixels.len() }),
        );
        if p.pixels.is_empty() {
            return Err(rmcp::ErrorData::invalid_params(
                "select_mask requires at least one pixel",
                None,
            ));
        }
        let pixels = p.pixels.iter().map(|c| Coord { x: c.x, y: c.y }).collect();
        let cmd = Command::SelectMask {
            layer: None,
            layer_id: p.layer_id.clone(),
            layer_name: p.layer_name.clone(),
            pixels,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        ok_json(&receipt)
    }

    /// Translate the active selection by `(dx, dy)`.
    #[tool(
        name = "move_selection",
        description = "Translate the active selection (and its pixels) by (dx, dy)."
    )]
    pub async fn move_selection_tool(
        &self,
        params: Parameters<MoveSelectionParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "move_selection",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::MoveSelection { dx: p.dx, dy: p.dy };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        ok_json(&receipt)
    }

    /// Copy the active selection to the internal clipboard.
    #[tool(
        name = "copy",
        description = "Copy the active selection to the internal clipboard."
    )]
    pub async fn copy_tool(
        &self,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(&client_id, "copy", serde_json::Value::Null);
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), Command::Copy, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        ok_json(&receipt)
    }

    /// Paste the clipboard contents.
    #[tool(
        name = "paste",
        description = "Paste the internal clipboard contents at `at` (or centre when omitted)."
    )]
    pub async fn paste_tool(
        &self,
        params: Parameters<PasteParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "paste",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let at = p.at.as_ref().map(|c| Coord { x: c.x, y: c.y });
        let cmd = Command::Paste {
            at,
            layer: None,
            layer_id: p.layer_id.clone(),
            layer_name: p.layer_name.clone(),
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        ok_json(&receipt)
    }

    /// Delete pixels within the active selection.
    #[tool(
        name = "delete_selection",
        description = "Delete (clear) the pixels within the active selection."
    )]
    pub async fn delete_selection_tool(
        &self,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(&client_id, "delete_selection", serde_json::Value::Null);
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), Command::DeleteSelection, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        ok_json(&receipt)
    }

    /// Clear the active selection (deselect); pixels are untouched.
    #[tool(
        name = "clear_selection",
        description = "Clear the active selection (deselect); pixels are untouched."
    )]
    pub async fn clear_selection_tool(
        &self,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(&client_id, "clear_selection", serde_json::Value::Null);
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), Command::ClearSelection, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        ok_json(&receipt)
    }

    /// Flip or rotate the active selection in place.
    #[tool(
        name = "transform_selection",
        description = "Flip or rotate the active selection in place (flip_h/flip_v/rotate_cw/rotate_ccw/rotate180)."
    )]
    pub async fn transform_selection_tool(
        &self,
        params: Parameters<TransformSelectionParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "transform_selection",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::TransformSelection { op: p.op };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        ok_json(&receipt)
    }

    /// Nearest-neighbour resample the selection's bbox into a `width`×`height` rect.
    #[tool(
        name = "scale_selection",
        description = "Destructive: clears ALL currently selected pixels, then stamps the resampled result into the width x height rect at origin. A rectangular selection includes EVERY pixel in the rect (including neighbours), so use copy+paste first if you need to preserve the source."
    )]
    pub async fn scale_selection_tool(
        &self,
        params: Parameters<ScaleSelectionParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "scale_selection",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::ScaleSelection {
            origin: Coord {
                x: p.origin_x,
                y: p.origin_y,
            },
            width: p.width,
            height: p.height,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        ok_json(&receipt)
    }
}

// ─── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn select_region_params_deser() {
        let p: SelectRegionParams =
            serde_json::from_value(json!({"from_x":1,"from_y":2,"to_x":5,"to_y":6})).unwrap();
        assert_eq!((p.from_x, p.from_y, p.to_x, p.to_y), (1, 2, 5, 6));
        assert!(p.layer_id.is_none() && p.layer_name.is_none());
        let p2: SelectRegionParams = serde_json::from_value(
            json!({"layer_id":"abc","from_x":0,"from_y":0,"to_x":0,"to_y":0}),
        )
        .unwrap();
        assert_eq!(p2.layer_id.as_deref(), Some("abc"));
    }

    #[test]
    fn select_mask_params_deser() {
        let p: SelectMaskParams =
            serde_json::from_value(json!({"pixels":[{"x":1,"y":1},{"x":2,"y":3}]})).unwrap();
        assert_eq!(p.pixels.len(), 2);
        assert_eq!((p.pixels[1].x, p.pixels[1].y), (2, 3));
    }

    #[test]
    fn move_selection_accepts_negative_deltas() {
        let p: MoveSelectionParams = serde_json::from_value(json!({"dx":-4,"dy":7})).unwrap();
        assert_eq!((p.dx, p.dy), (-4, 7));
    }

    #[test]
    fn paste_at_is_optional() {
        let with: PasteParams = serde_json::from_value(json!({"at":{"x":8,"y":9}})).unwrap();
        let coord = with.at.expect("at present");
        assert_eq!((coord.x, coord.y), (8, 9));
        let without: PasteParams = serde_json::from_value(json!({})).unwrap();
        assert!(without.at.is_none());
    }

    #[test]
    fn transform_op_deserializes_snake_case() {
        for (wire, expect) in [
            ("flip_h", TransformOp::FlipH),
            ("flip_v", TransformOp::FlipV),
            ("rotate_cw", TransformOp::RotateCw),
            ("rotate_ccw", TransformOp::RotateCcw),
            ("rotate180", TransformOp::Rotate180),
        ] {
            let p: TransformSelectionParams =
                serde_json::from_value(json!({ "op": wire })).unwrap();
            assert_eq!(p.op, expect);
        }
    }

    #[test]
    fn scale_selection_params_deser() {
        let p: ScaleSelectionParams =
            serde_json::from_value(json!({"origin_x":2,"origin_y":3,"width":16,"height":24}))
                .unwrap();
        assert_eq!((p.origin_x, p.origin_y, p.width, p.height), (2, 3, 16, 24));
    }

    #[test]
    fn select_region_command_uses_snake_case_tag() {
        let cmd = Command::SelectRegion {
            layer: None,
            layer_id: None,
            layer_name: None,
            from: Coord { x: 0, y: 0 },
            to: Coord { x: 1, y: 1 },
        };
        let v = serde_json::to_value(&cmd).unwrap();
        assert_eq!(v["type"], "select_region");
    }
}
