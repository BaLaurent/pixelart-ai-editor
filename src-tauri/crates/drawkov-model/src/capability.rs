//! Centralised RO/RW capability table for MCP tools.
//!
//! `requires_rw` is the **single source of truth** for whether a named MCP tool
//! needs write consent from the user.  The MCP guard layer in `drawkov-security`
//! calls this before forwarding any tool invocation.
//!
//! # Policy
//! - Read-only tools (`get_canvas_info`, `get_pixels`, `get_layers`, `get_frames`,
//!   `get_palette`, `list_macros`, `get_history`) → `false`.
//! - Every mutating tool → `true`.
//! - An **unknown** tool name → `true` (deny-by-default; conservative).

/// Returns `true` if the named MCP tool requires write (RW) consent.
///
/// This function is called for every incoming MCP tool call.  An unknown tool name
/// returns `true` (conservative deny-by-default) to prevent bypassing the guard via
/// a misspelled or future tool that hasn't been explicitly classified.
pub fn requires_rw(tool: &str) -> bool {
    !matches!(
        tool,
        "get_canvas_info"
            | "get_pixels"
            | "get_layers"
            | "get_frames"
            | "get_palette"
            | "list_macros"
            | "get_history"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_tools_are_ro() {
        assert!(!requires_rw("get_canvas_info"));
        assert!(!requires_rw("get_pixels"));
        assert!(!requires_rw("get_layers"));
        assert!(!requires_rw("get_frames"));
        assert!(!requires_rw("get_palette"));
        assert!(!requires_rw("list_macros"));
        assert!(!requires_rw("get_history"));
    }

    #[test]
    fn mutating_tools_are_rw() {
        assert!(requires_rw("draw_pixel"));
        assert!(requires_rw("set_pixels"));
        assert!(requires_rw("erase"));
        assert!(requires_rw("clear_layer"));
        assert!(requires_rw("fill_bucket"));
        assert!(requires_rw("new_layer"));
        assert!(requires_rw("delete_layer"));
        assert!(requires_rw("set_palette"));
        assert!(requires_rw("add_frame"));
        assert!(requires_rw("undo"));
        assert!(requires_rw("redo"));
        assert!(requires_rw("undo_command"));
    }

    #[test]
    fn unknown_tool_defaults_to_rw() {
        assert!(requires_rw("this_tool_does_not_exist_9999"));
        assert!(requires_rw(""));
        assert!(requires_rw("GET_CANVAS_INFO")); // wrong case → unknown → deny
    }
}
