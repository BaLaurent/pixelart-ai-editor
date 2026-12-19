//! Deterministic scripted Streamable-HTTP MCP client (TASK-440).
//!
//! Talks to `/mcp` over HTTP with a Bearer token.  No LLM involvement — all
//! tool/resource sequences are fixed and deterministic.
//!
//! # Protocol notes
//!
//! Drawkov's MCP transport uses the MCP Streamable HTTP specification:
//! - Every request is a POST to `{base}/mcp` with:
//!   - `Authorization: Bearer {token}`
//!   - `Content-Type: application/json`
//!   - `Accept: application/json, text/event-stream`
//!   - `Mcp-Session-Id: {id}` (after initialization)
//! - The server returns `Mcp-Session-Id` in its `initialize` response header.
//! - Normal tool/resource responses come back as `application/json`.
//! - Streaming subscriptions come back as `text/event-stream`; each SSE `data:`
//!   line is a complete JSON-RPC message.
//! - Notifications are fire-and-forget POSTs; the server replies 202 (no body).
//!
//! # Revision header
//!
//! After mutating tool calls the server embeds the new revision in the `Receipt`
//! inside the JSON-RPC `result`.  We assert this field is present and advancing.

use std::time::Duration;

use reqwest::{Client, Response};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use thiserror::Error;

// ─── Error ────────────────────────────────────────────────────────────────────

#[derive(Debug, Error)]
pub enum McpClientError {
    #[error("HTTP: {0}")]
    Http(#[from] reqwest::Error),
    #[error("protocol: {0}")]
    Protocol(String),
    #[error("tool error (code {code}): {message}")]
    ToolError { code: i64, message: String },
    #[error("assertion failed: {0}")]
    Assertion(String),
}

// ─── JSON-RPC types ───────────────────────────────────────────────────────────

#[derive(Debug, Serialize)]
struct JsonRpcRequest {
    jsonrpc: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<u64>,
    method: String,
    params: Value,
}

#[derive(Debug, Deserialize)]
struct JsonRpcResponse {
    #[allow(dead_code)]
    jsonrpc: String,
    #[allow(dead_code)]
    id: Option<Value>,
    result: Option<Value>,
    error: Option<JsonRpcErrorPayload>,
}

#[derive(Debug, Deserialize)]
struct JsonRpcErrorPayload {
    code: i64,
    message: String,
    #[allow(dead_code)]
    data: Option<Value>,
}

// ─── Public types ─────────────────────────────────────────────────────────────

/// Configuration for the scripted MCP client.
#[derive(Debug, Clone)]
pub struct McpClientConfig {
    /// `http://127.0.0.1:<port>` — no trailing slash.
    pub base_url: String,
    /// Bearer token issued by `drawkov-security::generate_token()`.
    pub token: String,
    /// Per-request timeout.
    pub timeout: Duration,
}

impl McpClientConfig {
    /// Convenience constructor for localhost.
    pub fn localhost(port: u16, token: impl Into<String>) -> Self {
        Self {
            base_url: format!("http://127.0.0.1:{port}"),
            token: token.into(),
            timeout: Duration::from_secs(30),
        }
    }
}

/// Server info returned by `initialize`.
#[derive(Debug, Clone, Deserialize)]
pub struct ServerInfo {
    #[serde(rename = "protocolVersion")]
    pub protocol_version: String,
    #[serde(rename = "serverInfo")]
    pub server_info: ServerIdentity,
    #[serde(default)]
    pub capabilities: Value,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ServerIdentity {
    pub name: String,
    pub version: String,
}

/// A tool descriptor returned by `tools/list`.
#[derive(Debug, Clone, Deserialize)]
pub struct ToolDef {
    pub name: String,
    #[allow(dead_code)]
    pub description: Option<String>,
}

/// A resource descriptor returned by `resources/list`.
#[derive(Debug, Clone, Deserialize)]
pub struct ResourceDef {
    pub uri: String,
    pub name: Option<String>,
    #[allow(dead_code)]
    pub description: Option<String>,
}

// ─── McpTestClient ────────────────────────────────────────────────────────────

/// Deterministic scripted MCP client for integration testing.
///
/// Maintains a single MCP session.  All methods are `async` to match the
/// underlying Streamable HTTP protocol.
pub struct McpTestClient {
    config: McpClientConfig,
    http: Client,
    session_id: Option<String>,
    next_id: u64,
}

impl McpTestClient {
    /// Create a new client.  Does not open a connection yet.
    pub fn new(config: McpClientConfig) -> Self {
        let http = Client::builder()
            .timeout(config.timeout)
            .build()
            .expect("failed to build reqwest client");

        Self {
            config,
            http,
            session_id: None,
            next_id: 1,
        }
    }

    fn next_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn mcp_url(&self) -> String {
        format!("{}/mcp", self.config.base_url)
    }

    /// Send a JSON-RPC message and return the parsed response (or `None` for notifications).
    async fn send(
        &mut self,
        method: &str,
        params: Value,
        is_notification: bool,
    ) -> Result<Option<JsonRpcResponse>, McpClientError> {
        let id = if is_notification {
            None
        } else {
            Some(self.next_id())
        };

        let body = JsonRpcRequest {
            jsonrpc: "2.0",
            id,
            method: method.to_string(),
            params,
        };

        let mut builder = self
            .http
            .post(self.mcp_url())
            .header("Authorization", format!("Bearer {}", self.config.token))
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream")
            .json(&body);

        if let Some(sid) = &self.session_id {
            builder = builder.header("Mcp-Session-Id", sid.clone());
        }

        let response = builder.send().await?;

        // Capture session ID from response headers (set on initialize or first request).
        if let Some(sid) = response.headers().get("Mcp-Session-Id") {
            if let Ok(s) = sid.to_str() {
                self.session_id = Some(s.to_string());
            }
        }

        if is_notification {
            // 202 Accepted expected; discard body.
            let _ = response.text().await;
            return Ok(None);
        }

        let content_type = response
            .headers()
            .get("Content-Type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();

        if content_type.contains("text/event-stream") {
            self.parse_sse_first(response).await.map(Some)
        } else {
            let rpc: JsonRpcResponse = response.json().await?;
            Ok(Some(rpc))
        }
    }

    /// Parse an SSE response stream and return the first `data:` JSON-RPC message.
    async fn parse_sse_first(&self, response: Response) -> Result<JsonRpcResponse, McpClientError> {
        let text = response.text().await?;
        // An SSE event is a block of lines terminated by a blank line; `data:`
        // lines (with or without a leading space) are concatenated with `\n`.
        // Comment lines (`:`) and empty `data:` keepalives are skipped. We return
        // the first event whose accumulated data parses as a JSON-RPC message.
        let mut data = String::new();
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("data:") {
                let rest = rest.strip_prefix(' ').unwrap_or(rest);
                if !data.is_empty() {
                    data.push('\n');
                }
                data.push_str(rest);
            } else if line.trim().is_empty() && !data.trim().is_empty() {
                // End of an event block — try to parse what we have.
                if let Ok(rpc) = serde_json::from_str::<JsonRpcResponse>(data.trim()) {
                    return Ok(rpc);
                }
                data.clear();
            }
        }
        if !data.trim().is_empty() {
            if let Ok(rpc) = serde_json::from_str::<JsonRpcResponse>(data.trim()) {
                return Ok(rpc);
            }
        }
        Err(McpClientError::Protocol(format!(
            "SSE response had no JSON-RPC data event; raw body: {text:?}"
        )))
    }

    /// Unwrap a JSON-RPC result or surface the error.
    fn unwrap_result(rpc: JsonRpcResponse, ctx: &str) -> Result<Value, McpClientError> {
        if let Some(err) = rpc.error {
            return Err(McpClientError::ToolError {
                code: err.code,
                message: err.message,
            });
        }
        rpc.result
            .ok_or_else(|| McpClientError::Protocol(format!("{ctx}: response has no result")))
    }

    // ─── High-level API ───────────────────────────────────────────────────────

    /// Initialize the MCP session.
    ///
    /// Sends `initialize` + `notifications/initialized`.  Must be called once
    /// before any other method.
    pub async fn initialize(&mut self) -> Result<ServerInfo, McpClientError> {
        let rpc = self
            .send(
                "initialize",
                json!({
                    "protocolVersion": "2024-11-05",
                    "capabilities": {},
                    "clientInfo": {
                        "name": "drawkov-testkit",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }),
                false,
            )
            .await?
            .ok_or_else(|| McpClientError::Protocol("initialize: no response".into()))?;

        let result = Self::unwrap_result(rpc, "initialize")?;

        let info: ServerInfo = serde_json::from_value(result)
            .map_err(|e| McpClientError::Protocol(format!("initialize: bad ServerInfo: {e}")))?;

        // Send the required initialized notification.
        self.send("notifications/initialized", json!({}), true)
            .await?;

        Ok(info)
    }

    /// List all tools exposed by the MCP server.
    pub async fn list_tools(&mut self) -> Result<Vec<ToolDef>, McpClientError> {
        let rpc = self
            .send("tools/list", json!({}), false)
            .await?
            .ok_or_else(|| McpClientError::Protocol("tools/list: no response".into()))?;

        let result = Self::unwrap_result(rpc, "tools/list")?;
        let arr = result["tools"]
            .as_array()
            .ok_or_else(|| McpClientError::Protocol("tools/list: missing tools array".into()))?;

        arr.iter()
            .map(|v| {
                serde_json::from_value::<ToolDef>(v.clone())
                    .map_err(|e| McpClientError::Protocol(format!("tools/list: bad ToolDef: {e}")))
            })
            .collect()
    }

    /// List all resources exposed by the MCP server.
    pub async fn list_resources(&mut self) -> Result<Vec<ResourceDef>, McpClientError> {
        let rpc = self
            .send("resources/list", json!({}), false)
            .await?
            .ok_or_else(|| McpClientError::Protocol("resources/list: no response".into()))?;

        let result = Self::unwrap_result(rpc, "resources/list")?;
        let arr = result["resources"].as_array().ok_or_else(|| {
            McpClientError::Protocol("resources/list: missing resources array".into())
        })?;

        arr.iter()
            .map(|v| {
                serde_json::from_value::<ResourceDef>(v.clone()).map_err(|e| {
                    McpClientError::Protocol(format!("resources/list: bad ResourceDef: {e}"))
                })
            })
            .collect()
    }

    /// Call a tool by name with the given arguments.
    ///
    /// Returns the raw `result` JSON from the JSON-RPC response.
    pub async fn call_tool(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpClientError> {
        let rpc = self
            .send(
                "tools/call",
                json!({
                    "name": name,
                    "arguments": arguments,
                }),
                false,
            )
            .await?
            .ok_or_else(|| McpClientError::Protocol("tools/call: no response".into()))?;

        Self::unwrap_result(rpc, &format!("tools/call({name})"))
    }

    /// Read a resource by URI.
    ///
    /// Returns the raw `result` JSON from the JSON-RPC response.
    pub async fn read_resource(&mut self, uri: &str) -> Result<Value, McpClientError> {
        let rpc = self
            .send(
                "resources/read",
                json!({
                    "uri": uri,
                }),
                false,
            )
            .await?
            .ok_or_else(|| McpClientError::Protocol("resources/read: no response".into()))?;

        Self::unwrap_result(rpc, &format!("resources/read({uri})"))
    }

    // ─── Assertion helpers ────────────────────────────────────────────────────

    /// Assert that a set of tool names is a subset of the server's tool list.
    pub async fn assert_tools_present(
        &mut self,
        required: &[&str],
    ) -> Result<Vec<ToolDef>, McpClientError> {
        let tools = self.list_tools().await?;
        let names: std::collections::HashSet<&str> =
            tools.iter().map(|t| t.name.as_str()).collect();

        for &req in required {
            if !names.contains(req) {
                return Err(McpClientError::Assertion(format!(
                    "expected tool {req:?} is not listed by the server"
                )));
            }
        }
        Ok(tools)
    }

    /// Assert that a set of resource URIs is present in the server's resource list.
    pub async fn assert_resources_present(
        &mut self,
        required: &[&str],
    ) -> Result<Vec<ResourceDef>, McpClientError> {
        let resources = self.list_resources().await?;
        let uris: std::collections::HashSet<&str> =
            resources.iter().map(|r| r.uri.as_str()).collect();

        for &req in required {
            if !uris.contains(req) {
                return Err(McpClientError::Assertion(format!(
                    "expected resource {req:?} is not listed by the server"
                )));
            }
        }
        Ok(resources)
    }

    /// Assert that the `result` JSON contains a `revision` field (in a `Receipt`)
    /// and that it is >= `min_revision`.
    pub fn assert_revision(result: &Value, min_revision: u64) -> Result<u64, McpClientError> {
        // `result` is the CallToolResult: `{"content":[{"type":"text","text":"<json>"}]}`
        let text = result["content"][0]["text"].as_str().ok_or_else(|| {
            McpClientError::Assertion("tool result has no content[0].text".into())
        })?;

        let receipt: Value = serde_json::from_str(text)
            .map_err(|e| McpClientError::Assertion(format!("tool result text is not JSON: {e}")))?;

        let rev = receipt["revision"].as_u64().ok_or_else(|| {
            McpClientError::Assertion(format!("Receipt has no revision field: {receipt}"))
        })?;

        if rev < min_revision {
            return Err(McpClientError::Assertion(format!(
                "revision {rev} < expected minimum {min_revision}"
            )));
        }
        Ok(rev)
    }

    /// Return current session ID (set after `initialize`).
    pub fn session_id(&self) -> Option<&str> {
        self.session_id.as_deref()
    }
}

// ─── Expected tools/resources ─────────────────────────────────────────────────

/// Expected MCP tool names (subset, from §4 canon).
pub const EXPECTED_TOOLS: &[&str] = &[
    "new_document",
    "get_canvas_info",
    "draw_pixel",
    "set_pixels",
    "erase",
    "clear_layer",
    "draw_line",
    "draw_rect",
    "draw_ellipse",
    "get_pixels",
    "new_layer",
    "delete_layer",
    "rename_layer",
    "set_layer_visible",
    "set_layer_locked",
    "add_frame",
    "delete_frame",
    "add_frame_tag",
    "undo",
    "redo",
    "undo_command",
    "get_history",
    "export_png",
    "export_gif",
    "export_spritesheet",
    "select_region",
    "get_selection",
    "select_mask",
    "move_selection",
    "copy",
    "paste",
    "delete_selection",
    "clear_selection",
    "transform_selection",
    "scale_selection",
    "import_image",
    "brush_stroke",
];

/// Expected MCP resource URIs.
pub const EXPECTED_RESOURCES: &[&str] = &[
    "canvas://grid",
    "canvas://preview.png",
    "canvas://layers",
    "canvas://frames",
    "canvas://palette",
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Verify the client compiles and `McpClientConfig::localhost` builds correctly.
    #[test]
    fn config_localhost() {
        let cfg = McpClientConfig::localhost(3000, "test-token");
        assert_eq!(cfg.base_url, "http://127.0.0.1:3000");
        assert_eq!(cfg.token, "test-token");
    }

    /// Verify JSON-RPC serialization produces the required shape.
    #[test]
    fn jsonrpc_request_shape() {
        let body = JsonRpcRequest {
            jsonrpc: "2.0",
            id: Some(1),
            method: "tools/list".into(),
            params: json!({}),
        };
        let s = serde_json::to_string(&body).unwrap();
        let v: Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["jsonrpc"], "2.0");
        assert_eq!(v["id"], 1);
        assert_eq!(v["method"], "tools/list");
    }

    /// Verify notification omits the `id` field.
    #[test]
    fn jsonrpc_notification_omits_id() {
        let body = JsonRpcRequest {
            jsonrpc: "2.0",
            id: None,
            method: "notifications/initialized".into(),
            params: json!({}),
        };
        let s = serde_json::to_string(&body).unwrap();
        let v: Value = serde_json::from_str(&s).unwrap();
        assert!(v.get("id").is_none() || v["id"].is_null());
    }
}
