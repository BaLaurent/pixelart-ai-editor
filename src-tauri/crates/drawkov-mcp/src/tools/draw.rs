//! Draw & read tools (M-00..M-07).

use base64::Engine as _;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use drawkov_model::{
    Actor, Color, ColorMode, Command, Coord, CoreError, DocRead, PixelEntry, Receipt, Revision,
};
use rmcp::{
    handler::server::wrapper::Parameters,
    model::{CallToolResult, Content},
    tool, tool_router, Peer, RoleServer,
};

use crate::tools::brush::{self, BrushPattern, DitherOpts};
use crate::tools::font;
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
    /// Target layer by UUID (from get_layers); the z-index is NOT accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    /// Target layer by name (error if ambiguous).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_name: Option<String>,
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
    /// Target layer by UUID (from get_layers); the z-index is NOT accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    /// Target layer by name (error if ambiguous).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_name: Option<String>,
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
    /// Target layer by UUID (from get_layers); the z-index is NOT accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    /// Target layer by name (error if ambiguous).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_name: Option<String>,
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
    /// Target layer by UUID (from get_layers); the z-index is NOT accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    /// Target layer by name (error if ambiguous).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_name: Option<String>,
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
    /// Target layer by UUID (from get_layers); the z-index is NOT accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    /// Target layer by name (error if ambiguous).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_name: Option<String>,
    /// Target frame index; defaults to the active frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<usize>,
    /// At least two control points.
    pub points: Vec<PointParam>,
    pub color: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct FillBucketParams {
    /// Target layer by UUID (from get_layers); the z-index is NOT accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    /// Target layer by name (error if ambiguous).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_name: Option<String>,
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
    /// Target layer by UUID (from get_layers); the z-index is NOT accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    /// Target layer by name (error if ambiguous).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_name: Option<String>,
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
    /// Target layer by UUID (from get_layers); the z-index is NOT accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    /// Target layer by name (error if ambiguous).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_name: Option<String>,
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
    /// Target layer by UUID (from get_layers); the z-index is NOT accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    /// Target layer by name (error if ambiguous).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_name: Option<String>,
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
    /// Read one isolated layer by UUID (from get_layers) instead of the composite.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    /// Read one isolated layer by name (error if ambiguous) instead of the composite.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_name: Option<String>,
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
pub struct RenderPreviewParams {
    /// Frame index; defaults to the active frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<usize>,
    /// Integer upscale factor (nearest-neighbor), clamped to 1..=16. Default 1.
    #[serde(
        default,
        deserialize_with = "crate::tools::coords::de_opt_u32",
        skip_serializing_if = "Option::is_none"
    )]
    pub scale: Option<u32>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct DrawTextParams {
    /// Target layer by UUID (from get_layers); the z-index is NOT accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    /// Target layer by name (error if ambiguous).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_name: Option<String>,
    /// Target frame index; defaults to the active frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<usize>,
    /// The string to render (printable ASCII; other chars render as spaces).
    pub text: String,
    /// Top-left x of the first glyph.
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub x: u32,
    /// Top-left y of the first glyph.
    #[serde(deserialize_with = "crate::tools::coords::de_u32")]
    pub y: u32,
    /// Text color: "#rrggbbaa" (RGBA) or decimal index (indexed).
    pub color: String,
    /// Integer scale (block size per glyph pixel), clamped to 1..=16. Default 1.
    #[serde(
        default,
        deserialize_with = "crate::tools::coords::de_opt_u32",
        skip_serializing_if = "Option::is_none"
    )]
    pub scale: Option<u32>,
    /// Extra transparent columns between glyphs. Default 1.
    #[serde(
        default,
        deserialize_with = "crate::tools::coords::de_opt_u32",
        skip_serializing_if = "Option::is_none"
    )]
    pub letter_spacing: Option<u32>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct BrushStrokeParams {
    /// Target layer by UUID (from get_layers); the z-index is NOT accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    /// Target layer by name (error if ambiguous).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_name: Option<String>,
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

/// Build a mutator tool response: the receipt fields plus, when a selection is
/// active, a `selection` block. Pixel draws are clipped to the active selection,
/// so attaching it makes an unexpectedly low/zero `affected` self-explaining —
/// the draw fell (partly or wholly) outside the selection.
fn draw_result(mcp: &DrawkovMcp, receipt: &Receipt) -> Result<CallToolResult, rmcp::ErrorData> {
    match mcp.selection.selection() {
        Some(sel) => {
            let selection = serde_json::to_value(&sel)
                .map_err(|e| rmcp::ErrorData::internal_error(e.to_string(), None))?;
            ok_json(&serde_json::json!({
                "revision": receipt.revision,
                "affected": receipt.affected,
                "history_id": receipt.history_id,
                "selection": selection,
            }))
        }
        None => ok_json(receipt),
    }
}

/// Read a rectangular pixel region — composite by default, or a single
/// isolated layer when `layer_id`/`layer_name` is set (Step 3d).
fn get_pixels_impl(
    mcp: &DrawkovMcp,
    p: &GetPixelsParams,
) -> Result<CallToolResult, rmcp::ErrorData> {
    let colors = if p.layer_id.is_some() || p.layer_name.is_some() {
        mcp.doc.get_layer_pixels_at(
            p.layer_id.as_deref(),
            p.layer_name.as_deref(),
            p.frame,
            p.x,
            p.y,
            p.w,
            p.h,
        )
    } else {
        mcp.doc.get_pixels_at(p.frame, p.x, p.y, p.w, p.h)
    }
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
        "revision": mcp.doc.revision(),
        "pixels": color_strings,
    });
    Ok(CallToolResult::success(vec![Content::text(
        result.to_string(),
    )]))
}

/// Render the canvas (optionally a frame) to an inline PNG, upscaled
/// nearest-neighbor by `scale` (Step 2).
fn render_preview_impl(
    mcp: &DrawkovMcp,
    p: &RenderPreviewParams,
) -> Result<CallToolResult, rmcp::ErrorData> {
    let doc = mcp.doc.document_owned();
    let frame_idx = p.frame.unwrap_or(doc.active_frame);
    if frame_idx >= doc.frames.len() {
        return Err(core_to_mcp(&CoreError::NotFound(format!(
            "frame index {frame_idx} out of range ({} frames)",
            doc.frames.len()
        ))));
    }
    let scale = p.scale.unwrap_or(1).clamp(1, 16);
    let (w, h) = (doc.width, doc.height);
    if (w as u64 * scale as u64) * (h as u64 * scale as u64) > 4_000_000 {
        return Err(core_to_mcp(&CoreError::InvalidParams(
            "preview too large after scale".into(),
        )));
    }
    let base_png = drawkov_render::preview_png(&doc, frame_idx);
    let png_bytes = if scale == 1 {
        base_png
    } else {
        let img = image::load_from_memory(&base_png)
            .map_err(|e| rmcp::ErrorData::internal_error(e.to_string(), None))?
            .into_rgba8();
        let scaled = image::imageops::resize(
            &img,
            w.saturating_mul(scale),
            h.saturating_mul(scale),
            image::imageops::FilterType::Nearest,
        );
        let mut buf = Vec::new();
        image::DynamicImage::ImageRgba8(scaled)
            .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
            .map_err(|e| rmcp::ErrorData::internal_error(e.to_string(), None))?;
        buf
    };
    let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
    Ok(CallToolResult::success(vec![Content::image(
        b64,
        "image/png".to_string(),
    )]))
}

/// Rasterise `text` with the built-in 5×7 font and commit it as one
/// `SetPixels` (Step 4). Layer resolution happens atomically in the applier.
fn draw_text_impl(
    mcp: &DrawkovMcp,
    p: &DrawTextParams,
    actor: Actor,
) -> Result<CallToolResult, rmcp::ErrorData> {
    let color = parse_color_for(&*mcp.doc, &p.color)?;
    let (w, h) = {
        let i = mcp.doc.info();
        (i.width, i.height)
    };
    let scale = p.scale.unwrap_or(1).clamp(1, 16);
    let letter_spacing = p.letter_spacing.unwrap_or(1);
    let pixels: Vec<PixelEntry> = font::layout_text(&p.text, p.x, p.y, scale, letter_spacing)
        .into_iter()
        .filter(|(x, y)| *x < w && *y < h)
        .map(|(x, y)| PixelEntry {
            at: Coord { x, y },
            color,
        })
        .collect();
    if pixels.len() > 100_000 {
        return Err(rmcp::ErrorData::invalid_params(
            format!(
                "draw_text covers {} pixels (max 100000); reduce scale or text length",
                pixels.len()
            ),
            None,
        ));
    }
    let cmd = Command::SetPixels {
        layer: None,
        layer_id: p.layer_id.clone(),
        layer_name: p.layer_name.clone(),
        frame: p.frame,
        pixels,
    };
    let receipt = mcp
        .sink
        .submit(actor, cmd, None)
        .map_err(|e| core_to_mcp(&e))?;
    mcp.notify_all_canvas();
    draw_result(mcp, &receipt)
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
        description = "Set a single pixel to the given color. Target the layer by layer_id (UUID from get_layers) or layer_name; the z-index is not accepted."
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
            layer: None,
            layer_id: p.layer_id.clone(),
            layer_name: p.layer_name.clone(),
            frame: p.frame,
            at: Coord { x: p.x, y: p.y },
            color,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        draw_result(self, &receipt)
    }

    /// Draw a straight line (Bresenham).
    #[tool(
        name = "draw_line",
        description = "Draw a straight line between two points. Target the layer by layer_id (UUID from get_layers) or layer_name; the z-index is not accepted."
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
            layer: None,
            layer_id: p.layer_id.clone(),
            layer_name: p.layer_name.clone(),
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
        draw_result(self, &receipt)
    }

    /// Draw a rectangle outline or filled rectangle.
    #[tool(
        name = "draw_rect",
        description = "Draw a rectangle (outline or filled). Target the layer by layer_id (UUID from get_layers) or layer_name; the z-index is not accepted."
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
            layer: None,
            layer_id: p.layer_id.clone(),
            layer_name: p.layer_name.clone(),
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
        draw_result(self, &receipt)
    }

    /// Draw an axis-aligned ellipse.
    #[tool(
        name = "draw_ellipse",
        description = "Draw an ellipse (outline or filled). Target the layer by layer_id (UUID from get_layers) or layer_name; the z-index is not accepted."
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
            layer: None,
            layer_id: p.layer_id.clone(),
            layer_name: p.layer_name.clone(),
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
        draw_result(self, &receipt)
    }

    /// Draw a smooth curve through control points.
    #[tool(
        name = "draw_curve",
        description = "Draw a smooth curve through control points. Target the layer by layer_id (UUID from get_layers) or layer_name; the z-index is not accepted."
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
            layer: None,
            layer_id: p.layer_id.clone(),
            layer_name: p.layer_name.clone(),
            frame: p.frame,
            points,
            color,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        draw_result(self, &receipt)
    }

    /// Flood-fill starting at a coordinate.
    #[tool(
        name = "fill_bucket",
        description = "Flood-fill from a coordinate with a color. Target the layer by layer_id (UUID from get_layers) or layer_name; the z-index is not accepted."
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
            layer: None,
            layer_id: p.layer_id.clone(),
            layer_name: p.layer_name.clone(),
            frame: p.frame,
            at: Coord { x: p.x, y: p.y },
            color,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        draw_result(self, &receipt)
    }

    /// Erase a single pixel (set transparent).
    #[tool(
        name = "erase",
        description = "Erase a pixel (set to transparent). Target the layer by layer_id (UUID from get_layers) or layer_name; the z-index is not accepted."
    )]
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
            layer: None,
            layer_id: p.layer_id.clone(),
            layer_name: p.layer_name.clone(),
            frame: p.frame,
            at: Coord { x: p.x, y: p.y },
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        draw_result(self, &receipt)
    }

    /// Erase all pixels on a layer.
    #[tool(
        name = "clear_layer",
        description = "Clear all pixels on a layer. Target the layer by layer_id (UUID from get_layers) or layer_name; the z-index is not accepted."
    )]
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
            layer: None,
            layer_id: p.layer_id.clone(),
            layer_name: p.layer_name.clone(),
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
        description = "Set up to 100 000 pixels atomically. Target the layer by layer_id (UUID from get_layers) or layer_name; the z-index is not accepted."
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
            layer: None,
            layer_id: p.layer_id.clone(),
            layer_name: p.layer_name.clone(),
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
        let mut obj = serde_json::json!({
            "revision": receipt.revision,
            "affected": receipt.affected,
            "history_id": receipt.history_id,
            "requested": requested,
            "clipped": clipped,
        });
        if let Some(sel) = self.selection.selection() {
            obj["selection"] = serde_json::to_value(&sel)
                .map_err(|e| rmcp::ErrorData::internal_error(e.to_string(), None))?;
        }
        ok_json(&obj)
    }

    /// Read a rectangular region of the composited canvas (read-only).
    #[tool(
        name = "get_pixels",
        description = "Read a rectangular pixel region. layer_id/layer_name → reads one isolated layer; without a target → the composited canvas."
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
        get_pixels_impl(self, p)
    }

    /// Paint a freehand / poly-line brush stroke — the AI's pencil.
    #[tool(
        name = "brush_stroke",
        description = "Paint a freehand/poly-line brush stroke with a size and optional dither pattern — \
                       the canvas pencil. Stamps a circular brush along the path and commits one set_pixels \
                       (one undo step). Draw directly here instead of computing pixels externally. Target the \
                       layer by layer_id (UUID from get_layers) or layer_name; the z-index is not accepted."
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
                "layer_id": p.layer_id,
                "layer_name": p.layer_name,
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
            layer: None,
            layer_id: p.layer_id.clone(),
            layer_name: p.layer_name.clone(),
            frame: p.frame,
            pixels,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        draw_result(self, &receipt)
    }

    /// Render the current canvas as an inline PNG image.
    #[tool(
        name = "render_preview",
        description = "Render the current canvas (optionally a frame, upscaled) as an inline PNG image you can view directly."
    )]
    pub async fn render_preview_tool(
        &self,
        params: Parameters<RenderPreviewParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "render_preview",
            serde_json::to_value(p).unwrap_or_default(),
        );
        render_preview_impl(self, p)
    }

    /// Draw a string with the built-in 5×7 pixel font.
    #[tool(
        name = "draw_text",
        description = "Draw a string with a built-in 5x7 pixel font at (x,y), optionally scaled. Target via layer_id/layer_name (defaults to active layer)."
    )]
    pub async fn draw_text_tool(
        &self,
        params: Parameters<DrawTextParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "draw_text",
            serde_json::to_value(p).unwrap_or_default(),
        );
        draw_text_impl(self, p, Actor::Ai(client_id))
    }
}

// ─── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use drawkov_model::{
        AuditEntry, AuditSink, BlendMode, Cel, DocInfo, DocRead, Document, Frame, FrameInfo,
        HistoryRead, HistorySummary, Layer, LayerInfo, Palette, PaletteInfo, PixelBuffer,
        SelectionRead,
    };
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
            layer_id: None,
            layer_name: None,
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
                layer_id: None,
                layer_name: None,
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
            layer_id: None,
            layer_name: None,
            frame: None,
            pixels: entries,
        };
        sink.submit(Actor::Ai("t".into()), cmd, None).unwrap();
        match sink.last().unwrap() {
            Command::SetPixels {
                pixels,
                layer: None,
                layer_id: None,
                layer_name: None,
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
            layer_id: None,
            layer_name: None,
            frame: None,
            pixels: vec![],
        };
        sink.submit(Actor::Ai("t".into()), cmd, Some(42)).unwrap();
        assert_eq!(sink.last_rev(), Some(Some(42)));
    }

    // ── Real-server harness for tools that read/mutate through DrawkovMcp ──

    struct NullAudit;
    impl AuditSink for NullAudit {
        fn record(&self, _entry: AuditEntry) {}
    }

    struct NullHistory;
    impl HistoryRead for NullHistory {
        fn history(&self, _: Option<Actor>, _: usize, _: usize) -> Vec<HistorySummary> {
            Vec::new()
        }
    }

    struct NullSelection;
    impl SelectionRead for NullSelection {
        fn selection(&self) -> Option<drawkov_model::SelectionInfo> {
            None
        }
        fn selection_mask(&self) -> Option<drawkov_model::SelectionMask> {
            None
        }
    }

    /// A `DocRead` whose composite and per-layer reads return distinct, known
    /// colors so tool routing (composite vs isolated layer) can be asserted.
    struct TestDoc {
        doc: Document,
        composite: Color,
        layer_a_id: String,
        layer_a_color: Color,
    }

    impl DocRead for TestDoc {
        fn info(&self) -> DocInfo {
            DocInfo {
                id: "test".into(),
                name: self.doc.name.clone(),
                width: self.doc.width,
                height: self.doc.height,
                color_mode: self.doc.color_mode,
                active_frame: self.doc.active_frame as u32,
                active_layer: self.doc.active_layer as u32,
                layer_count: self.doc.layers.len() as u32,
                frame_count: self.doc.frames.len() as u32,
                revision: 1,
            }
        }
        fn revision(&self) -> Revision {
            1
        }
        fn layers(&self) -> Vec<LayerInfo> {
            Vec::new()
        }
        fn frames(&self) -> Vec<FrameInfo> {
            Vec::new()
        }
        fn palette(&self) -> PaletteInfo {
            PaletteInfo {
                id: "p".into(),
                name: String::new(),
                indexed: false,
                colors: Vec::new(),
            }
        }
        fn tags(&self) -> Vec<drawkov_model::TagInfo> {
            Vec::new()
        }
        fn get_pixels(&self, _x: u32, _y: u32, w: u32, h: u32) -> Result<Vec<Color>, CoreError> {
            Ok(vec![self.composite; (w * h) as usize])
        }
        fn get_pixels_at(
            &self,
            _frame: Option<usize>,
            _x: u32,
            _y: u32,
            w: u32,
            h: u32,
        ) -> Result<Vec<Color>, CoreError> {
            Ok(vec![self.composite; (w * h) as usize])
        }
        fn get_layer_pixels_at(
            &self,
            layer_id: Option<&str>,
            _layer_name: Option<&str>,
            _frame: Option<usize>,
            _x: u32,
            _y: u32,
            w: u32,
            h: u32,
        ) -> Result<Vec<Color>, CoreError> {
            let c = if layer_id == Some(self.layer_a_id.as_str()) {
                self.layer_a_color
            } else {
                Color::Rgba(0, 0, 0, 0)
            };
            Ok(vec![c; (w * h) as usize])
        }
        fn document_owned(&self) -> Document {
            self.doc.clone()
        }
    }

    fn small_doc(w: u32, h: u32, fill: [u8; 4]) -> Document {
        let layer_id = Uuid::new_v4();
        let frame_id = Uuid::new_v4();
        let mut buf = PixelBuffer::new(w, h);
        buf.set(0, 0, fill);
        Document {
            id: Uuid::new_v4(),
            name: "test".into(),
            width: w,
            height: h,
            color_mode: ColorMode::Rgba,
            active_frame: 0,
            active_layer: 0,
            layers: vec![Layer {
                id: layer_id,
                z_order: 0,
                name: "L".into(),
                opacity: 1.0,
                blend_mode: BlendMode::Normal,
                visible: true,
                locked: false,
                group_id: None,
            }],
            frames: vec![Frame {
                id: frame_id,
                index: 0,
                duration_ms: 100,
            }],
            tags: vec![],
            cels: vec![Cel {
                id: Uuid::new_v4(),
                frame_id,
                layer_id,
                linked_cel_id: None,
                buffer: buf,
            }],
            palette: Palette {
                id: Uuid::new_v4(),
                name: "p".into(),
                indexed: false,
                colors: vec![],
            },
        }
    }

    fn make_state(doc: Arc<dyn DocRead>, sink: Arc<dyn CommandSink>) -> DrawkovMcp {
        let token = drawkov_security::generate_token().expect("token");
        DrawkovMcp::new(
            sink,
            doc,
            Arc::new(NullHistory),
            Arc::new(NullSelection),
            Arc::new(NullAudit),
            Arc::new(drawkov_security::ConsentStore::new()),
            Arc::new(drawkov_security::RateLimiter::new()),
            Arc::new(parking_lot::RwLock::new(token)),
        )
    }

    fn test_state() -> (DrawkovMcp, Arc<RecordingSink>) {
        let sink = RecordingSink::new();
        let doc = TestDoc {
            doc: small_doc(64, 16, [200, 100, 50, 255]),
            composite: Color::Rgba(0, 0, 255, 255),
            layer_a_id: "layer-a-uuid".into(),
            layer_a_color: Color::Rgba(255, 0, 0, 255),
        };
        let state = make_state(Arc::new(doc), sink.clone());
        (state, sink)
    }

    fn text_of(result: &CallToolResult) -> serde_json::Value {
        let text = result.content[0].raw.as_text().expect("text content");
        serde_json::from_str(&text.text).expect("valid json")
    }

    #[test]
    fn render_preview_returns_inline_png() {
        let (state, _sink) = test_state();
        let result = render_preview_impl(
            &state,
            &RenderPreviewParams {
                frame: None,
                scale: Some(4),
            },
        )
        .expect("render_preview ok");
        assert_eq!(result.content.len(), 1);
        let img = result.content[0].raw.as_image().expect("image content");
        assert_eq!(img.mime_type, "image/png");
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(&img.data)
            .expect("valid base64");
        assert_eq!(&bytes[..4], b"\x89PNG", "decoded blob must be a PNG");
    }

    #[test]
    fn render_preview_rejects_oob_frame() {
        let (state, _sink) = test_state();
        let err = render_preview_impl(
            &state,
            &RenderPreviewParams {
                frame: Some(99),
                scale: None,
            },
        )
        .unwrap_err();
        assert_eq!(err.code.0, -32006); // NotFound
    }

    #[test]
    fn render_preview_rejects_too_large_after_scale() {
        let sink = RecordingSink::new();
        let doc = TestDoc {
            doc: small_doc(600, 600, [0, 0, 0, 255]),
            composite: Color::Rgba(0, 0, 255, 255),
            layer_a_id: "a".into(),
            layer_a_color: Color::Rgba(255, 0, 0, 255),
        };
        let state = make_state(Arc::new(doc), sink);
        // 600*4 * 600*4 = 5_760_000 > 4_000_000.
        let err = render_preview_impl(
            &state,
            &RenderPreviewParams {
                frame: None,
                scale: Some(4),
            },
        )
        .unwrap_err();
        assert_eq!(err.code.0, -32602); // InvalidParams
    }

    #[test]
    fn get_pixels_composite_vs_layer_scoped() {
        let (state, _sink) = test_state();
        let comp = get_pixels_impl(
            &state,
            &GetPixelsParams {
                frame: None,
                x: 0,
                y: 0,
                w: 1,
                h: 1,
                layer_id: None,
                layer_name: None,
            },
        )
        .unwrap();
        assert_eq!(text_of(&comp)["pixels"][0], "#0000ffff");
        let scoped = get_pixels_impl(
            &state,
            &GetPixelsParams {
                frame: None,
                x: 0,
                y: 0,
                w: 1,
                h: 1,
                layer_id: Some("layer-a-uuid".into()),
                layer_name: None,
            },
        )
        .unwrap();
        assert_eq!(text_of(&scoped)["pixels"][0], "#ff0000ff");
    }

    #[test]
    fn draw_text_affected_and_command() {
        let (state, sink) = test_state();
        let result = draw_text_impl(
            &state,
            &DrawTextParams {
                layer_id: None,
                layer_name: None,
                frame: None,
                text: "AB".into(),
                x: 0,
                y: 0,
                color: "#ffffffff".into(),
                scale: None,
                letter_spacing: None,
            },
            Actor::Ai("t".into()),
        )
        .unwrap();
        assert!(text_of(&result)["affected"].as_u64().unwrap() > 0);
        match sink.last().unwrap() {
            Command::SetPixels {
                pixels,
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
            } => {
                assert!(!pixels.is_empty(), "\"AB\" must produce pixels");
                assert!(pixels
                    .iter()
                    .all(|pe| pe.color == Color::Rgba(255, 255, 255, 255)));
            }
            other => panic!("expected SetPixels, got {other:?}"),
        }
    }

    #[test]
    fn draw_text_passes_layer_target() {
        let (state, sink) = test_state();
        draw_text_impl(
            &state,
            &DrawTextParams {
                layer_id: Some("layer-a-uuid".into()),
                layer_name: None,
                frame: None,
                text: "X".into(),
                x: 0,
                y: 0,
                color: "#ffffffff".into(),
                scale: None,
                letter_spacing: None,
            },
            Actor::Ai("t".into()),
        )
        .unwrap();
        match sink.last().unwrap() {
            Command::SetPixels {
                layer: None,
                layer_id: Some(id),
                ..
            } => assert_eq!(id, "layer-a-uuid"),
            other => panic!("expected SetPixels with layer_id, got {other:?}"),
        }
    }

    #[test]
    fn draw_text_empty_produces_no_pixels() {
        let (state, sink) = test_state();
        draw_text_impl(
            &state,
            &DrawTextParams {
                layer_id: None,
                layer_name: None,
                frame: None,
                text: String::new(),
                x: 0,
                y: 0,
                color: "#ffffffff".into(),
                scale: None,
                letter_spacing: None,
            },
            Actor::Ai("t".into()),
        )
        .unwrap();
        match sink.last().unwrap() {
            Command::SetPixels { pixels, .. } => assert!(pixels.is_empty()),
            other => panic!("expected SetPixels, got {other:?}"),
        }
    }

    #[test]
    fn draw_text_clips_out_of_canvas() {
        let (state, sink) = test_state(); // 64x16 canvas
        draw_text_impl(
            &state,
            &DrawTextParams {
                layer_id: None,
                layer_name: None,
                frame: None,
                text: "HELLO".into(),
                x: 1000,
                y: 1000,
                color: "#ffffffff".into(),
                scale: None,
                letter_spacing: None,
            },
            Actor::Ai("t".into()),
        )
        .unwrap();
        match sink.last().unwrap() {
            Command::SetPixels { pixels, .. } => assert!(pixels.is_empty()),
            other => panic!("expected SetPixels, got {other:?}"),
        }
    }
}
