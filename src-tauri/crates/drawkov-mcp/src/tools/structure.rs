//! Structure tools: undo/redo + layer CRUD/visibility/locking/group/merge + image import (M-10..M-12).

use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use drawkov_format_native::import_image_layer_buffer;
use drawkov_model::{Actor, BlendMode, Command, CoreError};
use rmcp::{
    handler::server::wrapper::Parameters,
    model::{CallToolResult, Content},
    tool, tool_router, Peer, RoleServer,
};
use uuid::Uuid;

use crate::{error::core_to_mcp, server::DrawkovMcp};

// ─── Extension marker ────────────────────────────────────────────────────────

pub trait DrawkovMcpStructureExt {
    fn structure_router() -> rmcp::handler::server::router::tool::ToolRouter<DrawkovMcp>;
}

// ─── Parameter types ─────────────────────────────────────────────────────────

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct NewLayerParams {
    pub name: Option<String>,
    pub above: Option<usize>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct DeleteLayerParams {
    /// Target layer by UUID (from get_layers); the z-index is NOT accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    /// Target layer by name (error if ambiguous).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_name: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct RenameLayerParams {
    /// Target layer by UUID (from get_layers); the z-index is NOT accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    /// Target layer by name (error if ambiguous).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_name: Option<String>,
    pub name: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct ReorderLayerParams {
    /// Target layer by UUID (from get_layers); the z-index is NOT accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    /// Target layer by name (error if ambiguous).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_name: Option<String>,
    pub z_order: i32,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetActiveLayerParams {
    /// Target layer by UUID (from get_layers); the z-index is NOT accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    /// Target layer by name (error if ambiguous).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_name: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetLayerOpacityParams {
    /// Target layer by UUID (from get_layers); the z-index is NOT accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    /// Target layer by name (error if ambiguous).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_name: Option<String>,
    /// Opacity in [0.0, 1.0].
    pub opacity: f32,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetBlendModeParams {
    /// Target layer by UUID (from get_layers); the z-index is NOT accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    /// Target layer by name (error if ambiguous).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_name: Option<String>,
    pub blend_mode: BlendMode,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct MergeLayerParams {
    /// Target layer by UUID (from get_layers); the z-index is NOT accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    /// Target layer by name (error if ambiguous).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_name: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetLayerVisibleParams {
    /// Target layer by UUID (from get_layers); the z-index is NOT accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    /// Target layer by name (error if ambiguous).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_name: Option<String>,
    pub visible: bool,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetLayerLockedParams {
    /// Target layer by UUID (from get_layers); the z-index is NOT accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    /// Target layer by name (error if ambiguous).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_name: Option<String>,
    pub locked: bool,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct DuplicateLayerParams {
    /// Target layer by UUID (from get_layers); the z-index is NOT accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    /// Target layer by name (error if ambiguous).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_name: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetLayerGroupParams {
    /// Target layer by UUID (from get_layers); the z-index is NOT accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    /// Target layer by name (error if ambiguous).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_name: Option<String>,
    /// UUID string of the group parent layer, or null to remove from group.
    pub group_id: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct ImportImageParams {
    /// Path to a raster image file (PNG, JPEG, BMP, GIF, WebP, …).
    pub path: String,
    /// New layer name; defaults to the file stem when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Insert above this layer index; `None` = top of the stack.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub above: Option<usize>,
    /// Target frame index; defaults to the active frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<usize>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct UndoCommandParams {
    /// The `history_id` (UUID string) returned in a previous tool receipt.
    pub history_id: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct GetHistoryParams {
    /// Max entries to return (newest first). Defaults to 20, capped at 100.
    #[serde(default)]
    pub limit: Option<usize>,
    /// Skip this many newest entries before returning (pagination). Defaults to 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<usize>,
}

// ─── Helper ──────────────────────────────────────────────────────────────────

fn ok_json<T: serde::Serialize>(v: &T) -> Result<CallToolResult, rmcp::ErrorData> {
    let text = serde_json::to_string(v)
        .map_err(|e| rmcp::ErrorData::internal_error(e.to_string(), None))?;
    Ok(CallToolResult::success(vec![Content::text(text)]))
}

/// Derive the import layer name: explicit override wins, else the source file stem.
fn layer_name_from(path: &str, override_name: Option<&str>) -> Option<String> {
    override_name.map(str::to_owned).or_else(|| {
        Path::new(path)
            .file_stem()
            .and_then(|s| s.to_str())
            .map(str::to_owned)
    })
}

// ─── Tool router ─────────────────────────────────────────────────────────────

#[tool_router(router = structure_router, vis = "pub(crate)")]
impl DrawkovMcp {
    /// Undo the last command submitted by this AI client.
    #[tool(
        name = "undo",
        description = "Undo the last command submitted by this AI client."
    )]
    pub async fn undo_tool(
        &self,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(&client_id, "undo", serde_json::Value::Null);
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), Command::Undo, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        ok_json(&receipt)
    }

    /// Redo the last undone command for this AI client.
    #[tool(
        name = "redo",
        description = "Redo the last undone command for this AI client."
    )]
    pub async fn redo_tool(
        &self,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(&client_id, "redo", serde_json::Value::Null);
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), Command::Redo, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        ok_json(&receipt)
    }

    /// Surgically undo a SPECIFIC past command of this AI client by history id.
    #[tool(
        name = "undo_command",
        description = "Surgically undo ONE specific past command of yours by its history_id (returned in a prior receipt), restoring whatever was underneath — no need to redraw over a mistake. The target need not be your most recent command."
    )]
    pub async fn undo_command_tool(
        &self,
        params: Parameters<UndoCommandParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "undo_command",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let id = Uuid::parse_str(&p.history_id).map_err(|_| {
            core_to_mcp(&CoreError::InvalidParams(format!(
                "history_id is not a valid UUID: {}",
                p.history_id
            )))
        })?;
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), Command::UndoEntry { id }, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        ok_json(&receipt)
    }

    /// List this AI client's recent undoable commands (newest first).
    #[tool(
        name = "get_history",
        description = "List your recent undoable commands (newest first): each entry's history_id, label, revision, and affected count. Use offset to paginate past the newest window (skips offset entries). Pass a history_id to undo_command to surgically remove that stroke."
    )]
    pub async fn get_history_tool(
        &self,
        params: Parameters<GetHistoryParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "get_history",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let limit = p.limit.unwrap_or(20).min(100);
        let offset = p.offset.unwrap_or(0);
        let entries = self
            .history
            .history(Some(Actor::Ai(client_id)), offset, limit);
        ok_json(&entries)
    }

    /// Create a new layer.
    #[tool(
        name = "new_layer",
        description = "Create a new layer above an optional index."
    )]
    pub async fn new_layer_tool(
        &self,
        params: Parameters<NewLayerParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "new_layer",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::NewLayer {
            name: p.name.clone(),
            above: p.above,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_subscribers("canvas://layers");
        ok_json(&receipt)
    }

    /// Delete a layer.
    #[tool(
        name = "delete_layer",
        description = "Delete a layer and all its cels. Target the layer by layer_id (UUID from get_layers) or layer_name; the z-index is not accepted; management ops require an explicit target."
    )]
    pub async fn delete_layer_tool(
        &self,
        params: Parameters<DeleteLayerParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "delete_layer",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::DeleteLayer {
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

    /// Rename a layer.
    #[tool(
        name = "rename_layer",
        description = "Rename a layer. Target the layer by layer_id (UUID from get_layers) or layer_name; the z-index is not accepted; management ops require an explicit target."
    )]
    pub async fn rename_layer_tool(
        &self,
        params: Parameters<RenameLayerParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "rename_layer",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::RenameLayer {
            layer: None,
            layer_id: p.layer_id.clone(),
            layer_name: p.layer_name.clone(),
            name: p.name.clone(),
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_subscribers("canvas://layers");
        ok_json(&receipt)
    }

    /// Change a layer's z-order.
    #[tool(
        name = "reorder_layer",
        description = "Change a layer's z-order (z_order = destination position). Target the layer by layer_id (UUID from get_layers) or layer_name; the z-index is not accepted as a target; management ops require an explicit target."
    )]
    pub async fn reorder_layer_tool(
        &self,
        params: Parameters<ReorderLayerParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "reorder_layer",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::ReorderLayer {
            layer: None,
            layer_id: p.layer_id.clone(),
            layer_name: p.layer_name.clone(),
            z_order: p.z_order,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_subscribers("canvas://layers");
        ok_json(&receipt)
    }

    /// Set the active layer index.
    #[tool(
        name = "set_active_layer",
        description = "Set the active layer. Target the layer by layer_id (UUID from get_layers) or layer_name; the z-index is not accepted; management ops require an explicit target."
    )]
    pub async fn set_active_layer_tool(
        &self,
        params: Parameters<SetActiveLayerParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "set_active_layer",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::SetActiveLayer {
            layer: None,
            layer_id: p.layer_id.clone(),
            layer_name: p.layer_name.clone(),
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        ok_json(&receipt)
    }

    /// Set layer opacity [0.0, 1.0].
    #[tool(
        name = "set_layer_opacity",
        description = "Set layer opacity [0.0, 1.0]. Target the layer by layer_id (UUID from get_layers) or layer_name; the z-index is not accepted; management ops require an explicit target."
    )]
    pub async fn set_layer_opacity_tool(
        &self,
        params: Parameters<SetLayerOpacityParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "set_layer_opacity",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::SetLayerOpacity {
            layer: None,
            layer_id: p.layer_id.clone(),
            layer_name: p.layer_name.clone(),
            opacity: p.opacity,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        ok_json(&receipt)
    }

    /// Set a layer's blend mode.
    #[tool(
        name = "set_blend_mode",
        description = "Set a layer's blend mode. Target the layer by layer_id (UUID from get_layers) or layer_name; the z-index is not accepted; management ops require an explicit target."
    )]
    pub async fn set_blend_mode_tool(
        &self,
        params: Parameters<SetBlendModeParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "set_blend_mode",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::SetBlendMode {
            layer: None,
            layer_id: p.layer_id.clone(),
            layer_name: p.layer_name.clone(),
            blend_mode: p.blend_mode,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        ok_json(&receipt)
    }

    /// Merge a layer down into the layer below.
    #[tool(
        name = "merge_layer",
        description = "Merge a layer down into the layer below. Target the layer by layer_id (UUID from get_layers) or layer_name; the z-index is not accepted; management ops require an explicit target."
    )]
    pub async fn merge_layer_tool(
        &self,
        params: Parameters<MergeLayerParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "merge_layer",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::MergeLayer {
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

    /// Show or hide a layer.
    #[tool(
        name = "set_layer_visible",
        description = "Show or hide a layer. Target the layer by layer_id (UUID from get_layers) or layer_name; the z-index is not accepted; management ops require an explicit target."
    )]
    pub async fn set_layer_visible_tool(
        &self,
        params: Parameters<SetLayerVisibleParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "set_layer_visible",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::SetLayerVisible {
            layer: None,
            layer_id: p.layer_id.clone(),
            layer_name: p.layer_name.clone(),
            visible: p.visible,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        ok_json(&receipt)
    }

    /// Lock or unlock a layer.
    #[tool(
        name = "set_layer_locked",
        description = "Lock or unlock a layer. Target the layer by layer_id (UUID from get_layers) or layer_name; the z-index is not accepted; management ops require an explicit target."
    )]
    pub async fn set_layer_locked_tool(
        &self,
        params: Parameters<SetLayerLockedParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "set_layer_locked",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::SetLayerLocked {
            layer: None,
            layer_id: p.layer_id.clone(),
            layer_name: p.layer_name.clone(),
            locked: p.locked,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_subscribers("canvas://layers");
        ok_json(&receipt)
    }

    /// Duplicate a layer.
    #[tool(
        name = "duplicate_layer",
        description = "Duplicate a layer. Target the layer by layer_id (UUID from get_layers) or layer_name; the z-index is not accepted; management ops require an explicit target."
    )]
    pub async fn duplicate_layer_tool(
        &self,
        params: Parameters<DuplicateLayerParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "duplicate_layer",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::DuplicateLayer {
            layer: None,
            layer_id: p.layer_id.clone(),
            layer_name: p.layer_name.clone(),
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_subscribers("canvas://layers");
        ok_json(&receipt)
    }

    /// Assign a layer to a group (UUID) or remove from group (null).
    #[tool(
        name = "set_layer_group",
        description = "Assign a layer to a group (UUID) or remove from group (null). Target the layer by layer_id (UUID from get_layers) or layer_name; the z-index is not accepted; management ops require an explicit target."
    )]
    pub async fn set_layer_group_tool(
        &self,
        params: Parameters<SetLayerGroupParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "set_layer_group",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::SetLayerGroup {
            layer: None,
            layer_id: p.layer_id.clone(),
            layer_name: p.layer_name.clone(),
            group_id: p.group_id.clone(),
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_subscribers("canvas://layers");
        ok_json(&receipt)
    }

    /// Import a raster image file as a new layer, fitted to the canvas.
    #[tool(
        name = "import_image",
        description = "Import an image file (PNG/JPEG/BMP/GIF/WebP) as a new layer, fitted to the canvas. \
                       Decodes server-side — avoids per-pixel set_pixels for photographic or pre-rendered content."
    )]
    pub async fn import_image_tool(
        &self,
        params: Parameters<ImportImageParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "import_image",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let info = self.doc.info();
        let palette = self.doc.palette();
        let buffer = import_image_layer_buffer(
            Path::new(&p.path),
            info.width,
            info.height,
            info.color_mode,
            &palette.colors,
        )
        .map_err(|e| rmcp::ErrorData::invalid_params(format!("import_image: {e}"), None))?;
        let name = layer_name_from(&p.path, p.name.as_deref());
        let cmd = Command::ImportLayer {
            name,
            above: p.above,
            frame: p.frame,
            buffer,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        ok_json(&receipt)
    }

    /// List all layers (metadata only, read-only).
    #[tool(name = "get_layers", description = "List all layers (metadata only).")]
    pub async fn get_layers_tool(
        &self,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(&client_id, "get_layers", serde_json::Value::Null);
        let layers = self.doc.layers();
        let result = serde_json::json!({
            "revision": self.doc.revision(),
            "layers": layers,
        });
        Ok(CallToolResult::success(vec![Content::text(
            result.to_string(),
        )]))
    }
}

// ─── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use drawkov_model::{Actor, Command, CommandSink, CoreError, Receipt, Revision};
    use parking_lot::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;
    use uuid::Uuid;

    struct RecordingSink {
        submitted: Mutex<Vec<(Actor, Command)>>,
        revision: AtomicU64,
    }
    impl RecordingSink {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                submitted: Mutex::new(Vec::new()),
                revision: AtomicU64::new(0),
            })
        }
        fn commands(&self) -> Vec<Command> {
            self.submitted
                .lock()
                .iter()
                .map(|(_, c)| c.clone())
                .collect()
        }
    }
    impl drawkov_model::CommandSink for RecordingSink {
        fn submit(
            &self,
            actor: Actor,
            cmd: Command,
            _rev: Option<Revision>,
        ) -> Result<Receipt, CoreError> {
            let rev = self.revision.fetch_add(1, Ordering::SeqCst);
            self.submitted.lock().push((actor.clone(), cmd));
            Ok(Receipt {
                revision: rev + 1,
                affected: 0,
                history_id: Uuid::new_v4(),
            })
        }
    }

    #[test]
    fn undo_uses_ai_actor() {
        let sink = RecordingSink::new();
        sink.submit(Actor::Ai("client-abc".into()), Command::Undo, None)
            .unwrap();
        let locked = sink.submitted.lock();
        let (actor, cmd) = &locked[0];
        match (actor, cmd) {
            (Actor::Ai(id), Command::Undo) => assert_eq!(id, "client-abc"),
            _ => panic!("wrong actor/command"),
        }
    }

    #[test]
    fn new_layer_builds_correct_command() {
        let sink = RecordingSink::new();
        let cmd = Command::NewLayer {
            name: Some("bg".into()),
            above: Some(0),
        };
        sink.submit(Actor::Ai("t".into()), cmd, None).unwrap();
        match sink.commands().into_iter().next().unwrap() {
            Command::NewLayer {
                name: Some(n),
                above: Some(0),
            } => assert_eq!(n, "bg"),
            other => panic!("wrong command: {other:?}"),
        }
    }

    #[test]
    fn set_layer_locked_correct() {
        let sink = RecordingSink::new();
        sink.submit(
            Actor::Ai("t".into()),
            Command::SetLayerLocked {
                layer: None,
                layer_id: Some("layer-uuid".into()),
                layer_name: None,
                locked: true,
            },
            None,
        )
        .unwrap();
        match sink.commands().into_iter().next().unwrap() {
            Command::SetLayerLocked {
                layer: None,
                layer_id: Some(id),
                locked: true,
                ..
            } => assert_eq!(id, "layer-uuid"),
            other => panic!("wrong: {other:?}"),
        }
    }

    #[test]
    fn import_image_params_default_optionals() {
        let p: super::ImportImageParams =
            serde_json::from_value(serde_json::json!({ "path": "/tmp/a.png" })).unwrap();
        assert_eq!(p.path, "/tmp/a.png");
        assert!(p.name.is_none() && p.above.is_none() && p.frame.is_none());
    }

    #[test]
    fn layer_name_defaults_to_file_stem() {
        assert_eq!(
            super::layer_name_from("/imgs/sprite.png", None).as_deref(),
            Some("sprite")
        );
        assert_eq!(
            super::layer_name_from("/imgs/sprite.png", Some("hero")).as_deref(),
            Some("hero")
        );
    }

    #[test]
    fn import_layer_builds_correct_command() {
        use drawkov_model::PixelBuffer;
        let sink = RecordingSink::new();
        let cmd = Command::ImportLayer {
            name: Some("photo".into()),
            above: None,
            frame: Some(1),
            buffer: PixelBuffer::new(2, 2),
        };
        sink.submit(Actor::Ai("t".into()), cmd, None).unwrap();
        match sink.commands().into_iter().next().unwrap() {
            Command::ImportLayer {
                name: Some(n),
                frame: Some(1),
                ..
            } => assert_eq!(n, "photo"),
            other => panic!("wrong: {other:?}"),
        }
    }

    #[test]
    fn undo_command_params_deserialize() {
        let p: super::UndoCommandParams = serde_json::from_value(
            serde_json::json!({ "history_id": "11111111-2222-3333-4444-555555555555" }),
        )
        .unwrap();
        assert_eq!(p.history_id, "11111111-2222-3333-4444-555555555555");
    }

    #[test]
    fn get_history_params_deserialize() {
        let p: super::GetHistoryParams = serde_json::from_value(serde_json::json!({})).unwrap();
        assert!(p.limit.is_none());
        assert!(p.offset.is_none());
        let p2: super::GetHistoryParams =
            serde_json::from_value(serde_json::json!({ "limit": 5, "offset": 10 })).unwrap();
        assert_eq!(p2.limit, Some(5));
        assert_eq!(p2.offset, Some(10));
    }

    #[test]
    fn undo_command_builds_undo_entry() {
        let sink = RecordingSink::new();
        let id = Uuid::new_v4();
        sink.submit(Actor::Ai("c".into()), Command::UndoEntry { id }, None)
            .unwrap();
        match sink.commands().into_iter().next().unwrap() {
            Command::UndoEntry { id: got } => assert_eq!(got, id),
            other => panic!("wrong: {other:?}"),
        }
        let v = serde_json::to_value(Command::UndoEntry { id }).unwrap();
        assert_eq!(v["type"], "undo_entry");
    }
}
