//! `DrawkovMcp` — the stateful rmcp `ServerHandler` with injected dependencies.

use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::{Mutex, RwLock};

use drawkov_model::{
    AuditEntry, AuditKind, AuditSink, CommandSink, DocRead, HistoryRead, MacroDef, SelectionRead,
};
use drawkov_security::{ConsentStore, RateLimiter, Token};
use rmcp::{
    handler::server::{router::prompt::PromptRouter, router::tool::ToolRouter},
    model::{
        Implementation, ListPromptsResult, ListResourcesResult, PaginatedRequestParams,
        PromptsCapability, ReadResourceRequestParams, ReadResourceResult,
        ResourceUpdatedNotificationParam, ResourcesCapability, ServerCapabilities, ServerInfo,
        SubscribeRequestParams, ToolsCapability, UnsubscribeRequestParams,
    },
    service::RequestContext,
    Peer, RoleServer, ServerHandler,
};

use crate::resources;

// ─── State ────────────────────────────────────────────────────────────────────

/// The MCP server state.  Constructed with injected trait objects; no FS
/// dependency.  Clone is cheap — all fields are `Arc<…>`.
#[derive(Clone)]
pub struct DrawkovMcp {
    /// Write interface to the document engine.
    pub(crate) sink: Arc<dyn CommandSink>,
    /// Read interface over the live document.
    pub(crate) doc: Arc<dyn DocRead>,
    /// Read interface over the undo history (powers `get_history`).
    pub(crate) history: Arc<dyn HistoryRead>,
    /// Read interface over the active selection (powers `get_selection` and
    /// selection-aware mutator feedback).
    pub(crate) selection: Arc<dyn SelectionRead>,
    /// Audit record sink.
    pub(crate) audit: Arc<dyn AuditSink>,
    /// Per-client consent registry.
    pub(crate) consent: Arc<ConsentStore>,
    /// Per-client token-bucket rate limiter.
    pub(crate) rate: Arc<RateLimiter>,
    /// Active bearer token (guarded for rotation).
    pub(crate) token: Arc<RwLock<Token>>,
    /// In-memory macro store (keyed by name).
    pub(crate) macro_store: Arc<Mutex<HashMap<String, MacroDef>>>,
    /// Peers subscribed to resource-update notifications.
    pub(crate) subscribers: Arc<Mutex<Vec<Peer<RoleServer>>>>,
    /// Combined tool router (draw + structure + anim + palette + macros).
    pub(crate) tool_router: ToolRouter<Self>,
    /// Prompt router.
    pub(crate) prompt_router: PromptRouter<Self>,
}

// ─── Constructor ──────────────────────────────────────────────────────────────

impl DrawkovMcp {
    /// Create a new MCP server with injected dependencies.
    ///
    /// No filesystem path is accepted — the seam invariant is enforced here.
    #[allow(clippy::too_many_arguments)] // dependency-injection seam: all are required trait objects
    pub fn new(
        sink: Arc<dyn CommandSink>,
        doc: Arc<dyn DocRead>,
        history: Arc<dyn HistoryRead>,
        selection: Arc<dyn SelectionRead>,
        audit: Arc<dyn AuditSink>,
        consent: Arc<ConsentStore>,
        rate: Arc<RateLimiter>,
        token: Arc<RwLock<Token>>,
    ) -> Self {
        // Router functions are pub(crate); no marker trait import needed.

        let tool_router = DrawkovMcp::draw_router()
            + DrawkovMcp::structure_router()
            + DrawkovMcp::anim_router()
            + DrawkovMcp::palette_router()
            + DrawkovMcp::macro_router()
            + DrawkovMcp::export_router()
            + DrawkovMcp::selection_router();

        let prompt_router = crate::prompt::build_prompt_router();

        Self {
            sink,
            doc,
            history,
            selection,
            audit,
            consent,
            rate,
            token,
            macro_store: Arc::new(Mutex::new(HashMap::new())),
            subscribers: Arc::new(Mutex::new(Vec::new())),
            tool_router,
            prompt_router,
        }
    }

    // ── Internal helpers ────────────────────────────────────────────────────

    /// Derive a stable client ID from a peer's `clientInfo` (initialize result).
    pub(crate) fn client_id(peer: &Peer<RoleServer>) -> String {
        peer.peer_info()
            .map(|ci| {
                let info = drawkov_security::ClientInfo {
                    name: ci.client_info.name.clone(),
                    version: Some(ci.client_info.version.clone()),
                };
                drawkov_security::derive_client_id(&info)
            })
            .unwrap_or_else(|| "anonymous".to_string())
    }

    /// Record a `ToolCall` audit entry.
    pub(crate) fn audit_tool(&self, client_id: &str, tool: &str, params: serde_json::Value) {
        self.audit.record(AuditEntry {
            client_id: client_id.to_owned(),
            kind: AuditKind::ToolCall,
            tool_name: Some(tool.to_owned()),
            params,
            ts: chrono::Utc::now(),
            reverted: false,
        });
    }

    /// Record a `ResourceRead` audit entry.
    pub(crate) fn audit_resource(&self, client_id: &str, uri: &str) {
        self.audit.record(AuditEntry {
            client_id: client_id.to_owned(),
            kind: AuditKind::ResourceRead,
            tool_name: Some(uri.to_owned()),
            params: serde_json::Value::Null,
            ts: chrono::Utc::now(),
            reverted: false,
        });
    }

    /// Notify all subscribed peers that a resource was updated (fire-and-forget).
    pub(crate) fn notify_subscribers(&self, uri: &'static str) {
        let peers: Vec<Peer<RoleServer>> = self.subscribers.lock().clone();
        if peers.is_empty() {
            return;
        }
        tokio::spawn(async move {
            for peer in peers {
                let _ = peer
                    .notify_resource_updated(ResourceUpdatedNotificationParam {
                        uri: uri.to_owned(),
                    })
                    .await;
            }
        });
    }

    /// Notify all subscribers of all mutable canvas resources.
    pub(crate) fn notify_all_canvas(&self) {
        self.notify_subscribers("canvas://grid");
        self.notify_subscribers("canvas://preview.png");
        self.notify_subscribers("canvas://layers");
        self.notify_subscribers("canvas://frames");
        self.notify_subscribers("canvas://palette");
    }
}

// ─── ServerHandler ────────────────────────────────────────────────────────────

#[rmcp::tool_handler(router = self.tool_router)]
impl ServerHandler for DrawkovMcp {
    fn get_info(&self) -> ServerInfo {
        let capabilities = ServerCapabilities::builder()
            .enable_tools_with(ToolsCapability {
                list_changed: Some(true),
            })
            .enable_resources_with(ResourcesCapability {
                subscribe: Some(true),
                list_changed: Some(true),
            })
            .enable_prompts_with(PromptsCapability {
                list_changed: Some(false),
            })
            .build();

        let server_info = Implementation::new("drawkov-mcp", env!("CARGO_PKG_VERSION"))
            .with_title("Drawkov pixel-art MCP server");

        ServerInfo::new(capabilities)
            .with_server_info(server_info)
            .with_instructions(
                "Draw directly on the canvas with brush_stroke (the pencil), draw_line/rect/\
                 ellipse/curve and fill_bucket; use set_pixels for deliberately-placed pixel \
                 art and selection/blit (select_region, copy, paste, move_selection) to reuse \
                 regions. import_image is only for genuine external raster assets (it adds a \
                 layer per call). Read resources canvas://grid, canvas://preview.png, \
                 canvas://layers, canvas://frames, canvas://palette for current state. \
                 To fix a mistake, call undo_command with the history_id from that stroke's \
                 receipt (it restores what was underneath) — prefer it over erasing or \
                 redrawing; get_history lists your recent undoable strokes.",
            )
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _ctx: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, rmcp::ErrorData> {
        Ok(resources::list_resources())
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        ctx: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResult, rmcp::ErrorData> {
        let client_id = Self::client_id(&ctx.peer);
        resources::read_resource(self, &request.uri, &client_id)
    }

    async fn subscribe(
        &self,
        _request: SubscribeRequestParams,
        ctx: RequestContext<RoleServer>,
    ) -> Result<(), rmcp::ErrorData> {
        self.subscribers.lock().push(ctx.peer.clone());
        Ok(())
    }

    async fn unsubscribe(
        &self,
        _request: UnsubscribeRequestParams,
        _ctx: RequestContext<RoleServer>,
    ) -> Result<(), rmcp::ErrorData> {
        // Without a stable peer ID, clear all subscriptions.
        // Phase 4 can wire proper session-keyed tracking.
        self.subscribers.lock().clear();
        Ok(())
    }

    async fn list_prompts(
        &self,
        _request: Option<PaginatedRequestParams>,
        _ctx: RequestContext<RoleServer>,
    ) -> Result<ListPromptsResult, rmcp::ErrorData> {
        Ok(ListPromptsResult {
            prompts: self.prompt_router.list_all(),
            meta: None,
            next_cursor: None,
        })
    }

    async fn get_prompt(
        &self,
        request: rmcp::model::GetPromptRequestParams,
        ctx: RequestContext<RoleServer>,
    ) -> Result<rmcp::model::GetPromptResult, rmcp::ErrorData> {
        let pc = rmcp::handler::server::prompt::PromptContext::new(
            self,
            request.name,
            request.arguments,
            ctx,
        );
        self.prompt_router.get_prompt(pc).await
    }
}

// ─── Seam compile-time test ───────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    /// Verify that `DrawkovMcp::new` accepts no FS / path arguments.
    /// Compiles → seam invariant holds.
    fn _seam_check() {
        #[allow(clippy::too_many_arguments)]
        fn accepts_no_path(
            sink: Arc<dyn CommandSink>,
            doc: Arc<dyn DocRead>,
            history: Arc<dyn HistoryRead>,
            selection: Arc<dyn SelectionRead>,
            audit: Arc<dyn AuditSink>,
            consent: Arc<ConsentStore>,
            rate: Arc<RateLimiter>,
            token: Arc<RwLock<Token>>,
        ) -> DrawkovMcp {
            DrawkovMcp::new(sink, doc, history, selection, audit, consent, rate, token)
        }
        let _ = accepts_no_path;
    }
}
