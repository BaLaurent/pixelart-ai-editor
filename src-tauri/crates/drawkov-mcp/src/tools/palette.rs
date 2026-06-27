//! Palette tools: set_palette, set_color_index, remap_palette, get_palette (M-16).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use drawkov_model::{model::Palette, Actor, Color, Command};
use rmcp::{
    handler::server::wrapper::Parameters,
    model::{CallToolResult, Content},
    tool, tool_router, Peer, RoleServer,
};

use crate::{error::core_to_mcp, server::DrawkovMcp};

// ─── Extension marker ────────────────────────────────────────────────────────

pub trait DrawkovMcpPaletteExt {
    fn palette_router() -> rmcp::handler::server::router::tool::ToolRouter<DrawkovMcp>;
}

// ─── Parameter types ─────────────────────────────────────────────────────────

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetPaletteParams {
    pub name: String,
    pub indexed: bool,
    /// RGBA color entries `[r, g, b, a]` in palette order.
    pub colors: Vec<[u8; 4]>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetColorIndexParams {
    pub index: u16,
    /// RGBA hex color string "#rrggbbaa".
    pub color: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct RemapPaletteParams {
    /// `mapping[i]` = new palette index for old index `i`.
    pub mapping: Vec<u16>,
}

// ─── Helper ──────────────────────────────────────────────────────────────────

fn ok_json<T: serde::Serialize>(v: &T) -> Result<CallToolResult, rmcp::ErrorData> {
    let text = serde_json::to_string(v)
        .map_err(|e| rmcp::ErrorData::internal_error(e.to_string(), None))?;
    Ok(CallToolResult::success(vec![Content::text(text)]))
}

// ─── Tool router ─────────────────────────────────────────────────────────────

#[tool_router(router = palette_router, vis = "pub(crate)")]
impl DrawkovMcp {
    /// Replace the document's entire palette.
    #[tool(
        name = "set_palette",
        description = "Replace the document's entire palette."
    )]
    pub async fn set_palette_tool(
        &self,
        params: Parameters<SetPaletteParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "set_palette",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let palette = Palette {
            id: Uuid::new_v4(),
            name: p.name.clone(),
            indexed: p.indexed,
            colors: p.colors.clone(),
        };
        let cmd = Command::SetPalette { palette };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_subscribers("canvas://palette");
        ok_json(&receipt)
    }

    /// Set the color at a palette index.
    #[tool(
        name = "set_color_index",
        description = "Set the color at a palette index."
    )]
    pub async fn set_color_index_tool(
        &self,
        params: Parameters<SetColorIndexParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "set_color_index",
            serde_json::to_value(p).unwrap_or_default(),
        );
        // Palette slot values are always RGBA.
        let color = Color::parse_wire(&p.color).map_err(|e| core_to_mcp(&e))?;
        if matches!(color, Color::Index(_)) {
            return Err(rmcp::ErrorData::invalid_params(
                "set_color_index expects an RGBA color (#rrggbbaa), not an index",
                None,
            ));
        }
        let cmd = Command::SetColorIndex {
            index: p.index,
            color,
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_subscribers("canvas://palette");
        ok_json(&receipt)
    }

    /// Remap palette indices: mapping[i] = new index for old index i.
    #[tool(
        name = "remap_palette",
        description = "Remap palette indices: mapping[i] = new index for old index i."
    )]
    pub async fn remap_palette_tool(
        &self,
        params: Parameters<RemapPaletteParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "remap_palette",
            serde_json::to_value(p).unwrap_or_default(),
        );
        let cmd = Command::RemapPalette {
            mapping: p.mapping.clone(),
        };
        let receipt = self
            .sink
            .submit(Actor::Ai(client_id), cmd, None)
            .map_err(|e| core_to_mcp(&e))?;
        self.notify_all_canvas();
        ok_json(&receipt)
    }

    /// Get the current palette (metadata only, read-only).
    #[tool(
        name = "get_palette",
        description = "Get the current palette (metadata only)."
    )]
    pub async fn get_palette_tool(
        &self,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(&client_id, "get_palette", serde_json::Value::Null);
        let palette = self.doc.palette();
        let result = serde_json::json!({
            "revision": self.doc.revision(),
            "palette": palette,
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
    fn set_color_index_correct_command() {
        let sink = RecordingSink::new();
        let color = Color::parse_wire("#ff0000ff").unwrap();
        sink.submit(
            Actor::Ai("t".into()),
            Command::SetColorIndex { index: 3, color },
            None,
        )
        .unwrap();
        let cmd = sink.submitted.lock()[0].clone();
        match cmd {
            Command::SetColorIndex {
                index: 3,
                color: Color::Rgba(255, 0, 0, 255),
            } => {}
            other => panic!("wrong: {other:?}"),
        }
    }

    #[test]
    fn remap_palette_correct_command() {
        let sink = RecordingSink::new();
        let mapping = vec![1u16, 0, 3, 2];
        sink.submit(
            Actor::Ai("t".into()),
            Command::RemapPalette {
                mapping: mapping.clone(),
            },
            None,
        )
        .unwrap();
        let cmd = sink.submitted.lock()[0].clone();
        match cmd {
            Command::RemapPalette { mapping: m } => assert_eq!(m, mapping),
            other => panic!("wrong: {other:?}"),
        }
    }
}
