//! Serialisable IPC error wrapper.
//!
//! Tauri commands must return an `Err` type that implements `serde::Serialize`.
//! `CoreError` does not derive `Serialize`, so we wrap it here for the IPC boundary.

use drawkov_model::CoreError;
use serde::Serialize;

/// IPC-safe error returned by all Tauri command handlers.
///
/// Wire format matches canon §7 JSON-RPC codes so the TypeScript side can
/// switch on `code` for user-facing messages.
#[derive(Debug, Clone, Serialize)]
pub struct IpcError {
    /// Stable JSON-RPC 2.0 error code (canon §7).
    pub code: i32,
    /// Human-readable description.
    pub message: String,
    /// Short kebab-case label for the error variant.
    pub kind: String,
}

impl From<CoreError> for IpcError {
    fn from(e: CoreError) -> Self {
        IpcError {
            code: e.jsonrpc_code(),
            message: e.to_string(),
            kind: e.kind_str().to_string(),
        }
    }
}

impl From<String> for IpcError {
    fn from(s: String) -> Self {
        IpcError {
            code: -32603,
            message: s,
            kind: "internal".into(),
        }
    }
}

impl From<&str> for IpcError {
    fn from(s: &str) -> Self {
        IpcError {
            code: -32603,
            message: s.to_owned(),
            kind: "internal".into(),
        }
    }
}
