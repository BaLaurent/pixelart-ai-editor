//! CoreError → MCP ErrorData mapping (canon §6.8 error codes).

use drawkov_model::CoreError;
use rmcp::{model::ErrorCode, ErrorData};

/// Map a [`CoreError`] to the MCP [`ErrorData`] that should be returned from a
/// `call_tool` response as a JSON-RPC error.
///
/// Per canon §7 / §6.8 the codes are stable integers:
/// | Variant         | Code    |
/// |-----------------|---------|
/// | InvalidParams   | -32602  |
/// | Unauthorized    | -32001  |
/// | Forbidden       | -32002  |
/// | RateLimited     | -32003  |
/// | StaleRevision   | -32004  |
/// | LockedLayer     | -32005  |
/// | NotFound        | -32006  |
pub fn core_to_mcp(e: &CoreError) -> ErrorData {
    ErrorData::new(ErrorCode(e.jsonrpc_code()), e.to_string(), None)
}

/// Build a JSON error body for HTTP-level guard rejections (§6.8).
///
/// Returns `application/json` bytes: `{"error":"<msg>","code":<code>}`.
pub fn guard_error_body(code: i32, msg: &str) -> Vec<u8> {
    serde_json::json!({"error": msg, "code": code})
        .to_string()
        .into_bytes()
}
