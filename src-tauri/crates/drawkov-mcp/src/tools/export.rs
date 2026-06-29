//! Export tools: write PNG frames, animated GIF, or spritesheets to disk.
//!
//! Byte generation is fully FS-free and lives in `drawkov-render`.
//! This module owns the filesystem write and path validation.

use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use rmcp::{
    handler::server::wrapper::Parameters,
    model::{CallToolResult, Content},
    tool, tool_router, Peer, RoleServer,
};

use crate::server::DrawkovMcp;

// ─── Extension marker ────────────────────────────────────────────────────────

/// Marker trait bringing `DrawkovMcp::export_router()` into scope.
pub trait DrawkovMcpExportExt {
    fn export_router() -> rmcp::handler::server::router::tool::ToolRouter<DrawkovMcp>;
}

// ─── Parameter types ─────────────────────────────────────────────────────────

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct ExportPngParams {
    /// Output file path (must end with `.png`; parent directory is created if it does not exist).
    pub path: String,
    /// Frame index to export (doc-Vec index).  Defaults to the document's
    /// `active_frame` when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<usize>,
    /// Integer nearest-neighbour scale factor (≥ 1, default 1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<u32>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct ExportGifParams {
    /// Output file path (must end with `.gif`; parent directory is created if it does not exist).
    pub path: String,
    /// Integer nearest-neighbour scale factor (≥ 1, default 1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<u32>,
    /// Frames per second for uniform timing (1–100, default 10).
    /// Per-frame `duration_ms` takes precedence when non-zero.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps: Option<u16>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct ExportSpritesheetParams {
    /// Output file path (must end with `.png`; parent directory is created if it does not exist).
    pub path: String,
    /// Integer nearest-neighbour scale factor (≥ 1, default 1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<u32>,
}

// ─── Helpers ─────────────────────────────────────────────────────────────────

fn ok_json<T: serde::Serialize>(v: &T) -> Result<CallToolResult, rmcp::ErrorData> {
    let text = serde_json::to_string(v)
        .map_err(|e| rmcp::ErrorData::internal_error(e.to_string(), None))?;
    Ok(CallToolResult::success(vec![Content::text(text)]))
}

/// Validate the extension of `path` (case-insensitive, must match `expected_ext` e.g. `"png"`)
/// and create the parent directory if it does not already exist.
///
/// Returns an `InvalidParams` error on failure.
fn validate_path(path: &str, expected_ext: &str) -> Result<std::path::PathBuf, rmcp::ErrorData> {
    let p = Path::new(path);

    // Extension check.
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext != expected_ext {
        return Err(rmcp::ErrorData::invalid_params(
            format!(
                "path {:?} must have a .{} extension (got {:?})",
                path, expected_ext, ext
            ),
            None,
        ));
    }

    // Create the parent directory (and any missing ancestors) if it does not exist.
    let parent = p.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent).map_err(|e| {
        rmcp::ErrorData::invalid_params(
            format!("cannot create parent directory {:?}: {}", parent, e),
            None,
        )
    })?;

    // Normalise to absolute by canonicalizing the (existing) parent, then
    // appending the file name.  Canonicalizing the full path would fail
    // because the target file does not exist yet.
    let abs_parent = parent.canonicalize().map_err(|e| {
        rmcp::ErrorData::invalid_params(
            format!("cannot resolve parent directory {:?}: {}", parent, e),
            None,
        )
    })?;
    let abs = abs_parent.join(p.file_name().unwrap_or_default());
    Ok(abs)
}

/// Write `bytes` to `abs_path`, return the JSON success response.
fn write_and_respond(
    abs_path: std::path::PathBuf,
    bytes: Vec<u8>,
) -> Result<CallToolResult, rmcp::ErrorData> {
    let len = bytes.len();
    std::fs::write(&abs_path, bytes).map_err(|e| {
        rmcp::ErrorData::internal_error(format!("failed to write {:?}: {}", abs_path, e), None)
    })?;
    ok_json(&serde_json::json!({
        "path": abs_path.display().to_string(),
        "bytes_written": len,
    }))
}

// ─── Tool router ─────────────────────────────────────────────────────────────

#[tool_router(router = export_router, vis = "pub(crate)")]
impl DrawkovMcp {
    /// Export a single frame as a PNG file.
    #[tool(
        name = "export_png",
        description = "Export a single animation frame to a PNG file on disk."
    )]
    pub async fn export_png_tool(
        &self,
        params: Parameters<ExportPngParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "export_png",
            serde_json::to_value(p).unwrap_or_default(),
        );

        let abs_path = validate_path(&p.path, "png")?;
        let doc = self.doc.document_owned();

        let frame = p.frame.unwrap_or(doc.active_frame);
        let scale = p.scale.unwrap_or(1);

        let bytes = drawkov_render::png_bytes(&doc, frame, scale);
        write_and_respond(abs_path, bytes)
    }

    /// Export all frames as an animated GIF file.
    #[tool(
        name = "export_gif",
        description = "Export all animation frames to an animated GIF file on disk."
    )]
    pub async fn export_gif_tool(
        &self,
        params: Parameters<ExportGifParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "export_gif",
            serde_json::to_value(p).unwrap_or_default(),
        );

        let abs_path = validate_path(&p.path, "gif")?;
        let doc = self.doc.document_owned();

        let scale = p.scale.unwrap_or(1);
        let fps = p.fps.unwrap_or(10);

        let bytes = drawkov_render::gif_bytes(&doc, scale, fps);
        write_and_respond(abs_path, bytes)
    }

    /// Export all frames as a horizontal-strip spritesheet PNG.
    #[tool(
        name = "export_spritesheet",
        description = "Export all animation frames as a horizontal-strip spritesheet PNG."
    )]
    pub async fn export_spritesheet_tool(
        &self,
        params: Parameters<ExportSpritesheetParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "export_spritesheet",
            serde_json::to_value(p).unwrap_or_default(),
        );

        let abs_path = validate_path(&p.path, "png")?;
        let doc = self.doc.document_owned();

        let scale = p.scale.unwrap_or(1);

        let bytes = drawkov_render::spritesheet_png_bytes(&doc, scale);
        write_and_respond(abs_path, bytes)
    }
}

// ─── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::validate_path;

    #[test]
    fn validate_path_creates_missing_parent_dir() {
        let tmp = std::env::temp_dir();
        let sub = tmp.join(format!("drawkov_export_test_{}", uuid::Uuid::new_v4()));
        let path_str = sub.join("out.png");

        assert!(!sub.exists(), "test subdir must not pre-exist");

        let result = validate_path(path_str.to_str().unwrap(), "png");
        assert!(
            result.is_ok(),
            "validate_path must create the missing parent dir: {:?}",
            result.err()
        );
        assert!(sub.exists(), "parent directory must now exist on disk");

        let _ = std::fs::remove_dir_all(&sub);
    }

    #[test]
    fn validate_path_rejects_wrong_extension() {
        // Use an existing dir (temp_dir) so the extension check is the only failure path.
        let tmp = std::env::temp_dir();
        let path = tmp.join("drawkov_bad_ext_test.gif");
        let result = validate_path(path.to_str().unwrap(), "png");
        assert!(result.is_err(), "must reject wrong extension");
        let msg = result.unwrap_err().message;
        assert!(
            msg.to_lowercase().contains("png"),
            "error message must mention the expected ext: {msg}"
        );
    }
}
