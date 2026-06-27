//! Capability enforcement: gate tool calls against the client's consent level.
//!
//! This module is the single call-site that bridges `model::requires_rw` (the
//! authoritative RO/RW classification) with the client's `Mode` from `ConsentStore`.

use drawkov_model::CoreError;

use crate::consent::Mode;

/// Check whether `tool` may be invoked with the given consent `mode`.
///
/// Returns `Ok(())` if allowed, or `Err(CoreError::Forbidden)` if the tool
/// requires write access but the client only holds RO consent.
///
/// Unknown tool names default to `requires_rw = true` (deny-by-default per canon).
pub fn check(tool: &str, mode: Mode) -> Result<(), CoreError> {
    if drawkov_model::requires_rw(tool) && mode == Mode::Ro {
        Err(CoreError::Forbidden)
    } else {
        Ok(())
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    const RO_TOOLS: &[&str] = &[
        "get_canvas_info",
        "get_pixels",
        "get_layers",
        "get_frames",
        "get_palette",
        "list_macros",
    ];

    const RW_TOOLS: &[&str] = &[
        "draw_pixel",
        "set_pixels",
        "erase",
        "clear_layer",
        "fill_bucket",
        "new_layer",
        "delete_layer",
        "set_palette",
        "add_frame",
        "undo",
        "redo",
    ];

    #[test]
    fn ro_client_can_call_read_tools() {
        for &tool in RO_TOOLS {
            assert!(
                check(tool, Mode::Ro).is_ok(),
                "RO tool {tool} should be allowed for RO client"
            );
        }
    }

    #[test]
    fn ro_client_cannot_call_rw_tools() {
        for &tool in RW_TOOLS {
            assert_eq!(
                check(tool, Mode::Ro),
                Err(CoreError::Forbidden),
                "RW tool {tool} must be Forbidden for RO client"
            );
        }
    }

    #[test]
    fn rw_client_can_call_all_known_tools() {
        for &tool in RO_TOOLS.iter().chain(RW_TOOLS.iter()) {
            assert!(
                check(tool, Mode::Rw).is_ok(),
                "tool {tool} should be allowed for RW client"
            );
        }
    }

    #[test]
    fn unknown_tool_forbidden_for_ro_client() {
        assert_eq!(
            check("nonexistent_tool_9999", Mode::Ro),
            Err(CoreError::Forbidden)
        );
        assert_eq!(check("", Mode::Ro), Err(CoreError::Forbidden));
    }

    #[test]
    fn unknown_tool_allowed_for_rw_client() {
        // model::requires_rw returns true for unknown tools (deny-by-default).
        // RW consent covers it.
        assert!(check("nonexistent_tool_9999", Mode::Rw).is_ok());
    }
}
