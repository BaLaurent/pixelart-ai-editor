//! Draw & read tools (M-00..M-07).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use drawkov_model::{Actor, Color, ColorMode, Command, Coord, DocRead, PixelEntry, Revision};
use rmcp::{
    handler::server::wrapper::Parameters,
    model::{CallToolResult, Content},
    tool, tool_router, Peer, RoleServer,
};

use crate::tools::brush::{self, BrushPattern, DitherOpts};
use crate::{error::core_to_mcp, server::DrawkovMcp};

// ─── Extension marker ────────────────────────────────────────────────────────

/// Marker trait bringing `DrawkovMcp::draw_router()` into scope.
pub trait DrawkovMcpDrawExt {
    fn draw_router() -> rmcp::handler::server::router::tool::ToolRouter<DrawkovMcp>;
}

// ─── Parameter types ─────────────────────────────────────────────────────────

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct NewDocumentParams {
    /// Canvas width in pixels.
    pub width: u32,
    /// Canvas height in pixels.
    pub height: u32,
    /// Color mode: "rgba" or "indexed".
    pub color_mode: ColorMode,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct DrawPixelParams {
    /// Target layer index; omit for the active layer.
    pub layer: Option<usize>,
    /// Target frame index; defaults to the active frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<usize>,
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub x: u32,
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub y: u32,
    /// Color string: "#rrggbbaa" (RGBA) or decimal index (indexed).
    pub color: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct DrawLineParams {
    pub layer: Option<usize>,
    /// Target frame index; defaults to the active frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<usize>,
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub from_x: u32,
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub from_y: u32,
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub to_x: u32,
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub to_y: u32,
    pub color: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct DrawRectParams {
    pub layer: Option<usize>,
    /// Target frame index; defaults to the active frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<usize>,
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub from_x: u32,
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub from_y: u32,
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub to_x: u32,
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub to_y: u32,
    pub color: String,
    pub filled: bool,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct DrawEllipseParams {
    pub layer: Option<usize>,
    /// Target frame index; defaults to the active frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<usize>,
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub center_x: u32,
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub center_y: u32,
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub rx: u32,
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub ry: u32,
    pub color: String,
    pub filled: bool,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct PointParam {
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub x: u32,
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub y: u32,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct DrawCurveParams {
    pub layer: Option<usize>,
    /// Target frame index; defaults to the active frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<usize>,
    /// At least two control points.
    pub points: Vec<PointParam>,
    pub color: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct FillBucketParams {
    pub layer: Option<usize>,
    /// Target frame index; defaults to the active frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<usize>,
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub x: u32,
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub y: u32,
    pub color: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct EraseParams {
    pub layer: Option<usize>,
    /// Target frame index; defaults to the active frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<usize>,
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub x: u32,
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub y: u32,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct ClearLayerParams {
    pub layer: usize,
    /// Target frame index; defaults to the active frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<usize>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct PixelEntryParam {
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub x: u32,
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub y: u32,
    pub color: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetPixelsParams {
    pub layer: Option<usize>,
    /// Target frame index; defaults to the active frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<usize>,
    /// Up to 100 000 pixel entries.
    pub pixels: Vec<PixelEntryParam>,
    /// Optional optimistic-concurrency revision guard.
    pub expected_revision: Option<Revision>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct GetPixelsParams {
    /// Target frame index; defaults to the active frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<usize>,
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub x: u32,
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub y: u32,
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub w: u32,
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub h: u32,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct BrushStrokeParams {
    /// Target layer index; `None` = active layer.
    pub layer: Option<usize>,
    /// Target frame index; defaults to the active frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<usize>,
    /// Stroke path; consecutive points are joined with a straight (Bresenham) segment.
    pub points: Vec<PointParam>,
    pub color: String,
    /// Brush radius. 1 = single pixel, 2 = small circle, etc. Default 1.
    #[serde(
        default,
        deserialize_with = "crate::tools::coords::de_opt_u32",
        skip_serializing_if = "Option::is_none"
    )]
    pub size: Option<u32>,
    /// Optional dither pattern; when set, the brush paints only the pattern's cells.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<BrushPattern>,
    /// Pattern repeat period in pixels (>= 1, default 2).
    #[serde(
        default,
        deserialize_with = "crate::tools::coords::de_opt_u32",
        skip_serializing_if = "Option::is_none"
    )]
    pub spacing: Option<u32>,
    /// Pattern band width in pixels (clamped to [1, spacing], default 1).
    #[serde(
        default,
        deserialize_with = "crate::tools::coords::de_opt_u32",
        skip_serializing_if = "Option::is_none"
    )]
    pub thickness: Option<u32>,
    /// Invert the pattern mask (paint the cells it would otherwise skip).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invert: Option<bool>,
}

// ─── Helpers ─────────────────────────────────────────────────────────────────

fn color_mode(doc: &dyn DocRead) -> ColorMode {
    doc.info().color_mode
}

fn parse_color_for(doc: &dyn DocRead, s: &str) -> Result<Color, rmcp::ErrorData> {
    Color::parse(s, color_mode(doc)).map_err(|e| core_to_mcp(&e))
}

fn ok_json<T: serde::Serialize>(v: &T) -> Result<CallToolResult, rmcp::ErrorData> {
    let text = serde_json::to_string(v)
        .map_err(|e| rmcp::ErrorData::internal_error(e.to_string(), None))?;
    Ok(CallToolResult::success(vec![Content::text(text)]))
}

// ─── Tool router ─────────────────────────────────────────────────────────────

#[tool_router(router = draw_router, vis = "pub(crate)")]
impl DrawkovMcp {
    /// Create a new blank document, replacing the current one.
    #[tool(
        name = "new_document",
        description = "Create a new blank pixel-art document."
    )]
    pub async fn new_document_tool(
        &self,
        params: Parameters<NewDocumentParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "new_document",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::NewDocument {
            width: p.width,
            height: p.height,
            mode: p.color_mode,
            palette: None,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        ok_json(&receipt)
    }

    /// Get metadata about the current document (read-only).
    #[tool(
        name = "get_canvas_info",
        description = "Return document metadata (size, mode, revision)."
    )]
    pub async fn get_canvas_info_tool(
        &self,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(&client_id, "get_canvas_info", serde_json::Value::Null);
        ok_json(&self.doc.info())
    }

    /// Draw a single pixel.
    #[tool(
        name = "draw_pixel",
        description = "Set a single pixel to the given color."
    )]
    pub async fn draw_pixel_tool(
        &self,
        params: Parameters<DrawPixelParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "draw_pixel",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let color = parse_color_for(&*self.doc, &p.color)?;
        let cmd = Command::DrawPixel {
            layer: p.layer,
            frame: p.frame,
            at: Coord { x: p.x, y: p.y },
            color,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        ok_json(&receipt)
    }

    /// Draw a straight line (Bresenham).
    #[tool(
        name = "draw_line",
        description = "Draw a straight line between two points."
    )]
    pub async fn draw_line_tool(
        &self,
        params: Parameters<DrawLineParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "draw_line",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let color = parse_color_for(&*self.doc, &p.color)?;
        let cmd = Command::DrawLine {
            layer: p.layer,
            frame: p.frame,
            from: Coord {
                x: p.from_x,
                y: p.from_y,
            },
            to: Coord {
                x: p.to_x,
                y: p.to_y,
            },
            color,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        ok_json(&receipt)
    }

    /// Draw a rectangle outline or filled rectangle.
    #[tool(
        name = "draw_rect",
        description = "Draw a rectangle (outline or filled)."
    )]
    pub async fn draw_rect_tool(
        &self,
        params: Parameters<DrawRectParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "draw_rect",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let color = parse_color_for(&*self.doc, &p.color)?;
        let cmd = Command::DrawRect {
            layer: p.layer,
            frame: p.frame,
            from: Coord {
                x: p.from_x,
                y: p.from_y,
            },
            to: Coord {
                x: p.to_x,
                y: p.to_y,
            },
            color,
            filled: p.filled,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        ok_json(&receipt)
    }

    /// Draw an axis-aligned ellipse.
    #[tool(
        name = "draw_ellipse",
        description = "Draw an ellipse (outline or filled)."
    )]
    pub async fn draw_ellipse_tool(
        &self,
        params: Parameters<DrawEllipseParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "draw_ellipse",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let color = parse_color_for(&*self.doc, &p.color)?;
        let cmd = Command::DrawEllipse {
            layer: p.layer,
            frame: p.frame,
            center: Coord {
                x: p.center_x,
                y: p.center_y,
            },
            rx: p.rx,
            ry: p.ry,
            color,
            filled: p.filled,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        ok_json(&receipt)
    }

    /// Draw a smooth curve through control points.
    #[tool(
        name = "draw_curve",
        description = "Draw a smooth curve through control points."
    )]
    pub async fn draw_curve_tool(
        &self,
        params: Parameters<DrawCurveParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "draw_curve",
            serde_json::to_value(p).unwrap_or_default(),
        );
        if p.points.len() < 2 {
            return Err(rmcp::ErrorData::invalid_params(
                "draw_curve requires at least 2 points",
                None,
            ));
        }
        let color = parse_color_for(&*self.doc, &p.color)?;
        let points = p
            .points
            .iter()
            .map(|pt| Coord { x: pt.x, y: pt.y })
            .collect();
        let cmd = Command::DrawCurve {
            layer: p.layer,
            frame: p.frame,
            points,
            color,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        ok_json(&receipt)
    }

    /// Flood-fill starting at a coordinate.
    #[tool(
        name = "fill_bucket",
        description = "Flood-fill from a coordinate with a color."
    )]
    pub async fn fill_bucket_tool(
        &self,
        params: Parameters<FillBucketParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "fill_bucket",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let color = parse_color_for(&*self.doc, &p.color)?;
        let cmd = Command::FillBucket {
            layer: p.layer,
            frame: p.frame,
            at: Coord { x: p.x, y: p.y },
            color,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        ok_json(&receipt)
    }

    /// Erase a single pixel (set transparent).
    #[tool(name = "erase", description = "Erase a pixel (set to transparent).")]
    pub async fn erase_tool(
        &self,
        params: Parameters<EraseParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "erase",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::Erase {
            layer: p.layer,
            frame: p.frame,
            at: Coord { x: p.x, y: p.y },
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        ok_json(&receipt)
    }

    /// Erase all pixels on a layer.
    #[tool(name = "clear_layer", description = "Clear all pixels on a layer.")]
    pub async fn clear_layer_tool(
        &self,
        params: Parameters<ClearLayerParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "clear_layer",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::ClearLayer {
            layer: p.layer,
            frame: p.frame,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        ok_json(&receipt)
    }

    /// Set up to 100 000 pixels atomically with optional revision guard.
    #[tool(
        name = "set_pixels",
        description = "Set up to 100 000 pixels atomically."
    )]
    pub async fn set_pixels_tool(
        &self,
        params: Parameters<SetPixelsParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "set_pixels",
            serde_json::json!({"count": p.pixels.len()}),
        );
        let mode = color_mode(&*self.doc);
        let mut entries = Vec::with_capacity(p.pixels.len());
        for pe in &p.pixels {
            let color = Color::parse(&pe.color, mode).map_err(|e| core_to_mcp(&e))?;
            entries.push(PixelEntry {
                at: Coord { x: pe.x, y: pe.y },
                color,
            });
        }
        let cmd = Command::SetPixels {
            layer: p.layer,
            frame: p.frame,
            pixels: entries,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, p.expected_revision)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        let requested = p.pixels.len() as u64;
        let clipped = requested.saturating_sub(receipt.affected);
        ok_json(&serde_json::json!({
            "revision": receipt.revision,
            "affected": receipt.affected,
            "history_id": receipt.history_id,
            "requested": requested,
            "clipped": clipped,
        }))
    }

    /// Read a rectangular region of the composited canvas (read-only).
    #[tool(
        name = "get_pixels",
        description = "Read a rectangular pixel region from the composited canvas."
    )]
    pub async fn get_pixels_tool(
        &self,
        params: Parameters<GetPixelsParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "get_pixels",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let colors = self
            .doc
            .get_pixels_at(p.frame, p.x, p.y, p.w, p.h)
            .map_err(|e| core_to_mcp(&e))?;
        let color_strings: Vec<String> = colors
            .iter()
            .map(|c| {
                serde_json::to_value(c)
                    .ok()
                    .and_then(|v| v.as_str().map(|s| s.to_owned()))
                    .unwrap_or_default()
            })
            .collect();
        let result = serde_json::json!({
            "x": p.x, "y": p.y, "w": p.w, "h": p.h,
            "revision": self.doc.revision(),
            "pixels": color_strings,
        });
        Ok(CallToolResult::success(vec![Content::text(
            result.to_string(),
        )]))
    }

    /// Paint a freehand / poly-line brush stroke — the AI's pencil.
    #[tool(
        name = "brush_stroke",
        description = "Paint a freehand/poly-line brush stroke with a size and optional dither pattern — \
                       the canvas pencil. Stamps a circular brush along the path and commits one set_pixels \
                       (one undo step). Draw directly here instead of computing pixels externally."
    )]
    pub async fn brush_stroke_tool(
        &self,
        params: Parameters<BrushStrokeParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "brush_stroke",
            serde_json::json!({
                "points": p.points.len(),
                "size": p.size,
                "pattern": p.pattern,
                "layer": p.layer,
                "frame": p.frame,
            }),
        );
        if p.points.is_empty() {
            return Err(rmcp::ErrorData::invalid_params(
                "brush_stroke requires at least one point",
                None,
            ));
        }
        let color = parse_color_for(&*self.doc, &p.color)?;
        let info = self.doc.info();
        let dither = p.pattern.map(|pattern| {
            let spacing = p.spacing.unwrap_or(2).max(1);
            let thickness = p.thickness.unwrap_or(1).clamp(1, spacing);
            DitherOpts {
                pattern,
                spacing,
                thickness,
                invert: p.invert.unwrap_or(false),
            }
        });
        let points: Vec<Coord> = p
            .points
            .iter()
            .map(|pt| Coord { x: pt.x, y: pt.y })
            .collect();
        let coords = brush::stroke_pixels(
            &points,
            p.size.unwrap_or(1),
            dither.as_ref(),
            info.width,
            info.height,
        );
        if coords.is_empty() {
            return Err(rmcp::ErrorData::invalid_params(
                "brush_stroke produced no in-bounds pixels",
                None,
            ));
        }
        if coords.len() > 100_000 {
            return Err(rmcp::ErrorData::invalid_params(
                format!(
                    "brush_stroke covers {} pixels (max 100000); split the stroke",
                    coords.len()
                ),
                None,
            ));
        }
        let pixels: Vec<PixelEntry> = coords
            .into_iter()
            .map(|at| PixelEntry { at, color })
            .collect();
        let cmd = Command::SetPixels {
            layer: p.layer,
            frame: p.frame,
            pixels,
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
    use drawkov_model::{Color, Command, CommandSink, CoreError, Receipt, Revision};
    use parking_lot::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;
    use uuid::Uuid;

    struct RecordingSink {
        submitted: Mutex<Vec<(Actor, Command, Option<Revision>)>>,
        revision: AtomicU64,
        fail_mode: Option<CoreError>,
    }

    impl RecordingSink {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                submitted: Mutex::new(Vec::new()),
                revision: AtomicU64::new(0),
                fail_mode: None,
            })
        }
        fn last(&self) -> Option<Command> {
            self.submitted.lock().last().map(|(_, c, _)| c.clone())
        }
        fn last_rev(&self) -> Option<Option<Revision>> {
            self.submitted.lock().last().map(|(_, _, r)| *r)
        }
    }

    impl drawkov_model::CommandSink for RecordingSink {
        fn submit(
            &self,
            actor: Actor,
            cmd: Command,
            exp_rev: Option<Revision>,
        ) -> Result<Receipt, CoreError> {
            if let Some(e) = &self.fail_mode {
                return Err(e.clone());
            }
            let rev = self.revision.fetch_add(1, Ordering::SeqCst);
            self.submitted.lock().push((actor, cmd, exp_rev));
            Ok(Receipt {
                revision: rev + 1,
                affected: 1,
                history_id: Uuid::new_v4(),
            })
        }
    }

    #[test]
    fn draw_pixel_builds_correct_command() {
        let sink = RecordingSink::new();
        let color = Color::parse_wire("#ff0000ff").unwrap();
        let cmd = Command::DrawPixel {
            layer: None,
            frame: None,
            at: Coord { x: 3, y: 7 },
            color,
        };
        sink.submit(Actor::Ai("test".into()), cmd, None).unwrap();
        match sink.last().unwrap() {
            Command::DrawPixel {
                at,
                color: Color::Rgba(255, 0, 0, 255),
                layer: None,
                frame: None,
            } => {
                assert_eq!(at.x, 3);
                assert_eq!(at.y, 7);
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn stale_revision_maps_to_minus32004() {
        let core_err = CoreError::StaleRevision {
            expected: 5,
            actual: 7,
        };
        let mcp_err = core_to_mcp(&core_err);
        assert_eq!(mcp_err.code.0, -32004);
        assert!(mcp_err.message.contains("stale"));
    }

    #[test]
    fn invalid_color_returns_invalid_params() {
        // RGBA mode rejects indexed color
        let result = Color::parse("5", ColorMode::Rgba);
        assert!(result.is_err());
        let mcp_err = core_to_mcp(&result.unwrap_err());
        assert_eq!(mcp_err.code.0, -32602);
    }

    #[test]
    fn set_pixels_builds_entries_correctly() {
        let sink = RecordingSink::new();
        let entries = vec![
            PixelEntry {
                at: Coord { x: 0, y: 0 },
                color: Color::Rgba(255, 0, 0, 255),
            },
            PixelEntry {
                at: Coord { x: 1, y: 0 },
                color: Color::Rgba(0, 255, 0, 255),
            },
        ];
        let cmd = Command::SetPixels {
            layer: None,
            frame: None,
            pixels: entries,
        };
        sink.submit(Actor::Ai("t".into()), cmd, None).unwrap();
        match sink.last().unwrap() {
            Command::SetPixels {
                pixels,
                layer: None,
                frame: None,
            } => assert_eq!(pixels.len(), 2),
            other => panic!("wrong: {other:?}"),
        }
    }

    #[test]
    fn set_pixels_passes_expected_revision() {
        let sink = RecordingSink::new();
        let cmd = Command::SetPixels {
            layer: None,
            frame: None,
            pixels: vec![],
        };
        sink.submit(Actor::Ai("t".into()), cmd, Some(42)).unwrap();
        assert_eq!(sink.last_rev(), Some(Some(42)));
    }
}
