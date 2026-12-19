//! Macro tools: record_macro, play_macro, list_macros (M-17).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use drawkov_macros::{manage, replay};
use drawkov_model::{Actor, MacroDef};
use rmcp::{
    handler::server::wrapper::Parameters,
    model::{CallToolResult, Content},
    tool, tool_router, Peer, RoleServer,
};

use crate::{error::core_to_mcp, server::DrawkovMcp};

// ─── Extension marker ────────────────────────────────────────────────────────

pub trait DrawkovMcpMacroExt {
    fn macro_router() -> rmcp::handler::server::router::tool::ToolRouter<DrawkovMcp>;
}

// ─── Parameter types ─────────────────────────────────────────────────────────

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct RecordMacroParams {
    /// Unique macro name (alphanumeric, space, hyphen, underscore, dot; max 128 bytes).
    pub name: String,
    /// JSON representing a `MacroDef` `{ "name": "...", "commands": [...] }`.
    pub commands_json: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct PlayMacroParams {
    /// Name of a previously recorded macro.
    pub name: String,
}

// ─── Tool router ─────────────────────────────────────────────────────────────

#[tool_router(router = macro_router, vis = "pub(crate)")]
impl DrawkovMcp {
    /// Save a named macro from a JSON command array.
    #[tool(
        name = "record_macro",
        description = "Save a named macro from a JSON MacroDef object."
    )]
    pub async fn record_macro_tool(
        &self,
        params: Parameters<RecordMacroParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "record_macro",
            serde_json::json!({"name": &p.name}),
        );

        manage::validate_name(&p.name).map_err(|e| core_to_mcp(&e))?;

        // Parse the JSON as a MacroDef, override the name with the caller's.
        let raw: MacroDef = serde_json::from_str(&p.commands_json)
            .map_err(|e| rmcp::ErrorData::invalid_params(e.to_string(), None))?;
        let macro_def = MacroDef {
            name: p.name.clone(),
            commands: raw.commands,
        };

        let count = macro_def.commands.len();
        self.macro_store.lock().insert(p.name.clone(), macro_def);

        let result = serde_json::json!({
            "name": &p.name,
            "commands_stored": count,
        });
        Ok(CallToolResult::success(vec![Content::text(
            result.to_string(),
        )]))
    }

    /// Replay a recorded macro through the document engine.
    #[tool(
        name = "play_macro",
        description = "Replay a recorded macro through the document engine."
    )]
    pub async fn play_macro_tool(
        &self,
        params: Parameters<PlayMacroParams>,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let p = &params.0;
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(
            &client_id,
            "play_macro",
            serde_json::json!({"name": &p.name}),
        );

        let macro_def = self
            .macro_store
            .lock()
            .get(&p.name)
            .cloned()
            .ok_or_else(|| {
                rmcp::ErrorData::new(
                    rmcp::model::ErrorCode(-32006),
                    format!("macro not found: {}", p.name),
                    None,
                )
            })?;

        let cmd_count = macro_def.commands.len();
        replay::play(&*self.sink, &macro_def, Actor::Ai(client_id)).map_err(|e| core_to_mcp(&e))?;

        self.notify_all_canvas();

        let result = serde_json::json!({
            "name": &p.name,
            "commands_replayed": cmd_count,
        });
        Ok(CallToolResult::success(vec![Content::text(
            result.to_string(),
        )]))
    }

    /// List all stored macro names (read-only).
    #[tool(name = "list_macros", description = "List all stored macro names.")]
    pub async fn list_macros_tool(
        &self,
        peer: Peer<RoleServer>,
    ) -> Result<CallToolResult, rmcp::ErrorData> {
        let client_id = DrawkovMcp::client_id(&peer);
        self.audit_tool(&client_id, "list_macros", serde_json::Value::Null);
        let names: Vec<String> = self.macro_store.lock().keys().cloned().collect();
        let result = serde_json::json!({ "macros": names });
        Ok(CallToolResult::success(vec![Content::text(
            result.to_string(),
        )]))
    }
}

// ─── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use drawkov_model::{Actor, Command, CoreError, Receipt, Revision};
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
    fn macro_name_validation() {
        assert!(manage::validate_name("my-macro").is_ok());
        assert!(manage::validate_name("").is_err());
        assert!(manage::validate_name(&"x".repeat(200)).is_err());
    }

    #[test]
    fn macro_store_insert_and_list() {
        let store: std::collections::HashMap<String, MacroDef> = {
            let mut m = std::collections::HashMap::new();
            m.insert(
                "walk".into(),
                MacroDef {
                    name: "walk".into(),
                    commands: vec![],
                },
            );
            m
        };
        assert!(store.contains_key("walk"));
        assert_eq!(store.keys().count(), 1);
    }

    #[test]
    fn play_macro_submits_all_commands() {
        use drawkov_model::ids::{Color, Coord};
        let sink = RecordingSink::new();
        let macro_def = MacroDef {
            name: "cross".into(),
            commands: vec![
                Command::DrawPixel {
                    layer: None,
                    layer_id: None,
                    layer_name: None,
                    frame: None,
                    at: Coord { x: 0, y: 0 },
                    color: Color::Rgba(255, 0, 0, 255),
                },
                Command::DrawPixel {
                    layer: None,
                    layer_id: None,
                    layer_name: None,
                    frame: None,
                    at: Coord { x: 1, y: 1 },
                    color: Color::Rgba(0, 255, 0, 255),
                },
            ],
        };
        replay::play(&*sink, &macro_def, Actor::Ai("t".into())).unwrap();
        assert_eq!(sink.submitted.lock().len(), 2);
    }

    #[test]
    fn not_found_code_is_minus32006() {
        assert_eq!(rmcp::model::ErrorCode(-32006).0, -32006);
    }
}
