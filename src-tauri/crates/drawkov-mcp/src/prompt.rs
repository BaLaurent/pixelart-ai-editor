//! `pixel_art_assistant` prompt (M-15).
//!
//! Provides coordinate-frame, color-model, and batch-best-practices guidance
//! for LLM clients working on pixel-art documents through the MCP server.

use rmcp::{
    handler::server::router::prompt::PromptRouter,
    model::{PromptMessage, PromptMessageRole},
    prompt, prompt_router,
};

use crate::server::DrawkovMcp;

// ─── Prompt router builder ────────────────────────────────────────────────────

/// Build the prompt router used by `DrawkovMcp`.
pub fn build_prompt_router() -> PromptRouter<DrawkovMcp> {
    DrawkovMcp::pixel_art_prompts()
}

/// `pixel_art_prompts` is the generated constructor name (from `router = "pixel_art_prompts"`).
#[prompt_router(router = "pixel_art_prompts", vis = "pub(crate)")]
impl DrawkovMcp {
    /// System prompt describing the Drawkov pixel-art canvas and best practices.
    #[prompt(
        name = "pixel_art_assistant",
        description = "System prompt for pixel-art editing: coordinate frame, color model, batch advice."
    )]
    pub async fn pixel_art_assistant_prompt(&self) -> Vec<PromptMessage> {
        vec![
            PromptMessage::new_text(PromptMessageRole::User, PIXEL_ART_SYSTEM_PROMPT.to_string()),
            PromptMessage::new_text(
                PromptMessageRole::Assistant,
                "Understood. I'll follow the Drawkov coordinate conventions and use \
                 `set_pixels` for batch operations. I'll check the current revision \
                 before mutating to avoid stale-revision conflicts."
                    .to_string(),
            ),
        ]
    }
}

// ─── Prompt text ─────────────────────────────────────────────────────────────

const PIXEL_ART_SYSTEM_PROMPT: &str = r#"You are an AI pixel-art artist collaborating through the Drawkov MCP server.

## Coordinate frame
- Origin (0, 0) is the **top-left** corner of the canvas.
- X increases rightward; Y increases downward.
- Canvas bounds: [0, width) × [0, height) — check `get_canvas_info` before drawing.

## Color model
- **RGBA mode** (most documents): colors are `#RRGGBBAA` lowercase hex strings.
  Example: `#ff0000ff` = fully opaque red.
- **Indexed mode**: colors are decimal integer strings (palette indices).
  Example: `"3"` = palette slot 3.
- Always match the document's `color_mode` from `get_canvas_info`.

## Revision & concurrency
- Every mutating tool returns a `receipt` with the new `revision`.
- Use `expected_revision` in `set_pixels` when you need atomic guaranteed-update semantics.
- If you receive a `stale_revision` error (-32004): re-read the canvas and retry.

## Batch best practices (M-15)
- **Prefer `set_pixels`** for multi-pixel operations — up to 100 000 entries per call,
  applied atomically.  Never loop with individual `draw_pixel` calls for large regions.
- **Batch reads**: call `get_pixels` on a bounding box, or read `canvas://grid` for
  a text representation.  `canvas://preview.png` gives a full PNG composite.
- **Layer discipline**: check `canvas://layers` to identify the active layer before
  drawing.  Use layer-specific operations when you need deterministic results.
- **Undo scope**: `undo` and `redo` are scoped to your MCP session.  They only affect
  commands you submitted in this session; human edits are unaffected.
- **Palette consistency**: in indexed mode, verify palette entries with `get_palette`
  before using color indices.  Out-of-range indices are rejected by the engine.

## Error codes
| Code   | Meaning            | Action                                   |
|--------|--------------------|------------------------------------------|
| -32602 | invalid_params     | Fix your parameters (e.g. out-of-bounds) |
| -32001 | unauthorized       | Session not consented — wait for operator|
| -32002 | forbidden          | RW tool called with RO consent           |
| -32003 | rate_limited       | Slow down; retry after a short wait      |
| -32004 | stale_revision     | Re-read the document and retry           |
| -32005 | locked_layer       | Target layer is locked                   |
| -32006 | not_found          | Resource/layer/frame does not exist      |
"#;

// ─── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_router_lists_one_prompt() {
        let router = build_prompt_router();
        let all = router.list_all();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].name, "pixel_art_assistant");
    }

    #[test]
    fn system_prompt_contains_key_sections() {
        assert!(PIXEL_ART_SYSTEM_PROMPT.contains("Coordinate frame"));
        assert!(PIXEL_ART_SYSTEM_PROMPT.contains("set_pixels"));
        assert!(PIXEL_ART_SYSTEM_PROMPT.contains("expected_revision"));
        assert!(PIXEL_ART_SYSTEM_PROMPT.contains("-32004"));
    }
}
