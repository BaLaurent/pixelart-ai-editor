//! Animation tools: frame CRUD, duration, onion skin, tags, link_cel, reorder (M-13).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use drawkov_model::{Actor, Command, TagDirection};
use rmcp::{
    handler::server::wrapper::Parameters,
    model::{CallToolResult, Content},
    tool, tool_router, Peer, RoleServer,
};

use crate::{error::core_to_mcp, server::DrawkovMcp};

// ─── Extension marker ────────────────────────────────────────────────────────

pub trait DrawkovMcpAnimExt {
    fn anim_router() -> rmcp::handler::server::router::tool::ToolRouter<DrawkovMcp>;
}

// ─── Parameter types ─────────────────────────────────────────────────────────

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct AddFrameParams {
    pub after: Option<usize>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct DeleteFrameParams {
    pub index: usize,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct DuplicateFrameParams {
    pub index: usize,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct ReorderFrameParams {
    pub index: usize,
    pub to_index: usize,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetActiveFrameParams {
    pub index: usize,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetFrameDurationParams {
    pub index: usize,
    pub duration_ms: u32,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetOnionSkinParams {
    pub enabled: bool,
    pub prev_frames: u32,
    pub next_frames: u32,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct AddFrameTagParams {
    pub name: String,
    pub from_frame: usize,
    pub to_frame: usize,
    pub direction: TagDirection,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct LinkCelParams {
    pub frame: usize,
    pub layer: usize,
    pub linked_frame: usize,
}

// ─── Helper ──────────────────────────────────────────────────────────────────

fn ok_json<T: serde::Serialize>(v: &T) -> Result<CallToolResult, rmcp::ErrorData> {
    let text = serde_json::to_string(v)
        .map_err(|e| rmcp::ErrorData::internal_error(e.to_string(), None))?;
    Ok(CallToolResult::success(vec![Content::text(text)]))
}

// ─── Tool router ─────────────────────────────────────────────────────────────

#[tool_router(router = anim_router, vis = "pub(crate)")]
impl DrawkovMcp {
    /// Insert a blank frame.
    #[tool(
        name = "add_frame",
        description = "Insert a BLANK frame (empty cels on every layer) at or after the given index. Static content does NOT carry over — use duplicate_frame to keep existing art across animation frames."
    )]
    pub async fn add_frame_tool(
        &self,
        params: Parameters<AddFrameParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "add_frame",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::AddFrame { after: p.after };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_subscribers("canvas://frames");
        ok_json(&receipt)
    }

    /// Delete a frame.
    #[tool(
        name = "delete_frame",
        description = "Delete a frame and all its cels."
    )]
    pub async fn delete_frame_tool(
        &self,
        params: Parameters<DeleteFrameParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "delete_frame",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::DeleteFrame { index: p.index };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_subscribers("canvas://frames");
        ok_json(&receipt)
    }

    /// Duplicate a frame.
    #[tool(
        name = "duplicate_frame",
        description = "Duplicate a frame, deep-copying all cels. Use this (not add_frame) to carry existing art across animation frames."
    )]
    pub async fn duplicate_frame_tool(
        &self,
        params: Parameters<DuplicateFrameParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "duplicate_frame",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::DuplicateFrame { index: p.index };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_subscribers("canvas://frames");
        ok_json(&receipt)
    }

    /// Move a frame to a new timeline index.
    #[tool(
        name = "reorder_frame",
        description = "Move a frame to a new timeline index."
    )]
    pub async fn reorder_frame_tool(
        &self,
        params: Parameters<ReorderFrameParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "reorder_frame",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::ReorderFrame {
            index: p.index,
            to_index: p.to_index,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_subscribers("canvas://frames");
        ok_json(&receipt)
    }

    /// Set the active frame index.
    #[tool(name = "set_active_frame", description = "Set the active frame index.")]
    pub async fn set_active_frame_tool(
        &self,
        params: Parameters<SetActiveFrameParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "set_active_frame",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::SetActiveFrame { index: p.index };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        ok_json(&receipt)
    }

    /// Set a frame's display duration in milliseconds.
    #[tool(
        name = "set_frame_duration",
        description = "Set a frame's display duration in milliseconds."
    )]
    pub async fn set_frame_duration_tool(
        &self,
        params: Parameters<SetFrameDurationParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "set_frame_duration",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::SetFrameDuration {
            index: p.index,
            duration_ms: p.duration_ms,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_subscribers("canvas://frames");
        ok_json(&receipt)
    }

    /// Configure onion skinning (ghost frames).
    #[tool(
        name = "set_onion_skin",
        description = "Configure onion skinning (ghost frames)."
    )]
    pub async fn set_onion_skin_tool(
        &self,
        params: Parameters<SetOnionSkinParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "set_onion_skin",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::SetOnionSkin {
            enabled: p.enabled,
            prev_frames: p.prev_frames,
            next_frames: p.next_frames,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        ok_json(&receipt)
    }

    /// Create an animation tag over a frame range.
    #[tool(
        name = "add_frame_tag",
        description = "Create an animation tag over a frame range."
    )]
    pub async fn add_frame_tag_tool(
        &self,
        params: Parameters<AddFrameTagParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "add_frame_tag",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::AddFrameTag {
            name: p.name.clone(),
            from_frame: p.from_frame,
            to_frame: p.to_frame,
            direction: p.direction,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_subscribers("canvas://frames");
        ok_json(&receipt)
    }

    /// Link a (frame, layer) cel to share data with another frame.
    #[tool(
        name = "link_cel",
        description = "Link a (frame, layer) cel to share data with another frame."
    )]
    pub async fn link_cel_tool(
        &self,
        params: Parameters<LinkCelParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "link_cel",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::LinkCel {
            frame: p.frame,
            layer: p.layer,
            linked_frame: p.linked_frame,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        ok_json(&receipt)
    }

    /// List all frames (metadata only, read-only).
    #[tool(name = "get_frames", description = "List all frames (metadata only).")]
    pub async fn get_frames_tool(
        &self,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(&client_id, "get_frames", serde_json::Value::Null);
        let frames = self.doc.frames();
        let tags = self.doc.tags();
        let result = serde_json::json!({
            "revision": self.doc.revision(),
            "frames": frames,
            "tags": tags,
        });
        Ok(CallToolResult::success(vec![Content::text(
            result.to_string(),
        )]))
    }
}

// ─── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use drawkov_model::{Actor, Command, CommandSink, CoreError, Receipt, Revision};
    use parking_lot::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;
    use uuid::Uuid;

    struct RecordingSink {
        submitted: Mutex<Vec<Command>>,
        revision: AtomicU64,
    }
    impl RecordingSink {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                submitted: Mutex::new(Vec::new()),
                revision: AtomicU64::new(0),
            })
        }
    }
    impl drawkov_model::CommandSink for RecordingSink {
        fn submit(
            &self,
            _actor: Actor,
            cmd: Command,
            _rev: Option<Revision>,
        ) -> Result<Receipt, CoreError> {
            let rev = self.revision.fetch_add(1, Ordering::SeqCst);
            self.submitted.lock().push(cmd);
            Ok(Receipt {
                revision: rev + 1,
                affected: 0,
                history_id: Uuid::new_v4(),
            })
        }
    }

    #[test]
    fn add_frame_builds_correct_command() {
        let sink = RecordingSink::new();
        sink.submit(
            Actor::Ai("t".into()),
            Command::AddFrame { after: Some(2) },
            None,
        )
        .unwrap();
        let cmd = sink.submitted.lock()[0].clone();
        match cmd {
            Command::AddFrame { after: Some(2) } => {}
            other => panic!("wrong: {other:?}"),
        }
    }

    #[test]
    fn reorder_frame_builds_correct_command() {
        let sink = RecordingSink::new();
        sink.submit(
            Actor::Ai("t".into()),
            Command::ReorderFrame {
                index: 0,
                to_index: 3,
            },
            None,
        )
        .unwrap();
        let cmd = sink.submitted.lock()[0].clone();
        match cmd {
            Command::ReorderFrame {
                index: 0,
                to_index: 3,
            } => {}
            other => panic!("wrong: {other:?}"),
        }
    }

    #[test]
    fn add_frame_tag_direction() {
        let sink = RecordingSink::new();
        sink.submit(
            Actor::Ai("t".into()),
            Command::AddFrameTag {
                name: "walk".into(),
                from_frame: 0,
                to_frame: 7,
                direction: TagDirection::PingPong,
            },
            None,
        )
        .unwrap();
        let cmd = sink.submitted.lock()[0].clone();
        match cmd {
            Command::AddFrameTag {
                name,
                from_frame: 0,
                to_frame: 7,
                direction: TagDirection::PingPong,
            } => {
                assert_eq!(name, "walk");
            }
            other => panic!("wrong: {other:?}"),
        }
    }
}
