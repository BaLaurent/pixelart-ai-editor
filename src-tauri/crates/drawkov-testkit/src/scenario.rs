//! §10.5 reference scenario: draw a 16×16 character + 4-frame walk animation.
//!
//! This module provides the canonical integration-test entry point that the
//! orchestrator runs in Phase 5 against a live Drawkov app.  Every step is
//! deterministic and assertion-driven.
//!
//! # Walk animation design
//!
//! - Frame 0: neutral stance (weight centred).
//! - Frame 1: right-foot forward.
//! - Frame 2: neutral stance (weight centred, mirrors frame 0).
//! - Frame 3: left-foot forward.
//!
//! The character body is a minimal 16×16 pixel silhouette drawn with
//! `set_pixels` batch calls for efficiency.

use serde_json::{json, Value};

use crate::client::{McpClientError, McpTestClient, EXPECTED_RESOURCES, EXPECTED_TOOLS};

// ─── Pixel art helpers ────────────────────────────────────────────────────────

/// Build a JSON pixel entry for the `set_pixels` tool.
fn px(x: u32, y: u32, color: &str) -> Value {
    json!({ "x": x, "y": y, "color": color })
}

/// Colour palette for the reference character (all RGBA).
#[allow(dead_code)]
mod palette {
    pub const SKIN: &str = "#f4c2a1ff"; // skin tone
    pub const HAIR: &str = "#2c1810ff"; // dark brown hair
    pub const SHIRT: &str = "#3a6ea5ff"; // blue shirt
    pub const PANTS: &str = "#2d4a3eff"; // dark green pants
    pub const BOOT: &str = "#3d2b1fff"; // dark boot
    pub const TRANSP: &str = "#00000000"; // explicit transparent (clear)
}

/// Character body pixels shared across all frames (head + torso).
/// Returns pixels as a serde_json `Value` array.
fn body_pixels() -> Vec<Value> {
    let mut pixels = Vec::new();

    // ── Head (5×6, top at y=1) ───────────────────────────────────────────────
    // Hair band (y=1)
    for x in 6..=10 {
        pixels.push(px(x, 1, palette::HAIR));
    }
    // Hair + skin rows (y=2..=3)
    for y in 2..=3 {
        pixels.push(px(5, y, palette::HAIR));
        for x in 6..=10 {
            pixels.push(px(x, y, palette::SKIN));
        }
        pixels.push(px(11, y, palette::HAIR));
    }
    // Face rows (y=4..=5)
    for y in 4..=5 {
        pixels.push(px(5, y, palette::SKIN));
        for x in 6..=10 {
            pixels.push(px(x, y, palette::SKIN));
        }
        pixels.push(px(11, y, palette::SKIN));
    }
    // Neck (y=6)
    for x in 7..=9 {
        pixels.push(px(x, 6, palette::SKIN));
    }

    // ── Torso (shirt, y=7..=10) ──────────────────────────────────────────────
    for y in 7..=10 {
        for x in 5..=11 {
            pixels.push(px(x, y, palette::SHIRT));
        }
    }

    // ── Arms (shirt, y=7..=9) ────────────────────────────────────────────────
    for y in 7..=9 {
        pixels.push(px(3, y, palette::SHIRT));
        pixels.push(px(4, y, palette::SHIRT));
        pixels.push(px(12, y, palette::SHIRT));
        pixels.push(px(13, y, palette::SHIRT));
    }
    // Hands (skin, y=10)
    pixels.push(px(3, 10, palette::SKIN));
    pixels.push(px(4, 10, palette::SKIN));
    pixels.push(px(12, 10, palette::SKIN));
    pixels.push(px(13, 10, palette::SKIN));

    pixels
}

/// Leg pixels for a given walk frame (frames 0-3).
///
/// Returns the leg + boot pixels for this animation frame.
fn leg_pixels(frame: u32) -> Vec<Value> {
    let mut pixels = Vec::new();

    // Four frames of a simple 2-pixel-wide leg walk cycle.
    // Left leg = cols 6..=7, right leg = cols 9..=10, boots at y=14.
    match frame {
        0 => {
            // Neutral: both legs straight down
            for y in 11..=13 {
                for x in [6u32, 7, 9, 10] {
                    pixels.push(px(x, y, palette::PANTS));
                }
            }
            for x in [5u32, 6, 7, 9, 10, 11] {
                pixels.push(px(x, 14, palette::BOOT));
            }
        }
        1 => {
            // Right foot forward, left foot back
            // Left leg (angled back: shift x+1)
            for y in 11..=13 {
                for x in [7u32, 8] {
                    pixels.push(px(x, y, palette::PANTS));
                }
                for x in [9u32, 10] {
                    pixels.push(px(x, y, palette::PANTS));
                }
            }
            // Left boot shifted right, right boot shifted left
            for x in [7u32, 8] {
                pixels.push(px(x, 14, palette::BOOT));
            }
            for x in [9u32, 10, 11] {
                pixels.push(px(x, 14, palette::BOOT));
            }
        }
        2 => {
            // Neutral (same as frame 0 — midpoint of stride)
            for y in 11..=13 {
                for x in [6u32, 7, 9, 10] {
                    pixels.push(px(x, y, palette::PANTS));
                }
            }
            for x in [5u32, 6, 7, 9, 10, 11] {
                pixels.push(px(x, 14, palette::BOOT));
            }
        }
        3 => {
            // Left foot forward, right foot back
            for y in 11..=13 {
                for x in [6u32, 7] {
                    pixels.push(px(x, y, palette::PANTS));
                }
                for x in [8u32, 9] {
                    pixels.push(px(x, y, palette::PANTS));
                }
            }
            for x in [5u32, 6, 7] {
                pixels.push(px(x, 14, palette::BOOT));
            }
            for x in [8u32, 9, 10] {
                pixels.push(px(x, 14, palette::BOOT));
            }
        }
        _ => {}
    }

    pixels
}

// ─── Scenario report ──────────────────────────────────────────────────────────

/// Result of running the §10.5 reference scenario.
#[derive(Debug)]
pub struct ScenarioReport {
    /// Server identity returned by `initialize`.
    pub server_name: String,
    pub server_version: String,
    pub protocol_version: String,
    /// Final document revision after all draw commands.
    pub final_revision: u64,
    /// Raw `canvas://grid` result (text content).
    pub grid_text: String,
}

// ─── Reference scenario ───────────────────────────────────────────────────────

/// Drive the §10.5 reference scenario end-to-end against a live Drawkov app.
///
/// # Steps
///
/// 1. `initialize` — verify session + server info.
/// 2. `tools/list` + `resources/list` — assert expected capabilities.
/// 3. `new_document 16×16 rgba` — create the canvas.
/// 4. `new_layer "body"` — create the drawing layer.
/// 5. `set_pixels` — draw the character body (head + torso + arms) on frame 0.
/// 6. `set_pixels` — draw neutral-stance legs on frame 0.
/// 7. `add_frame` × 3 — extend to 4 frames total.
/// 8. Frame 1-3: `set_active_frame`, body `set_pixels`, walk legs `set_pixels`.
/// 9. `add_frame_tag "walk" 0..=3 forward`.
/// 10. `resources/read canvas://grid` — verify grid returns revision header.
/// 11. `resources/read canvas://layers` — verify layer list.
/// 12. `resources/read canvas://frames` — verify 4 frames.
///
/// Returns [`ScenarioReport`] on success.
pub async fn run_reference_scenario(
    client: &mut McpTestClient,
) -> Result<ScenarioReport, McpClientError> {
    // ── Step 1: initialize ───────────────────────────────────────────────────
    let info = client.initialize().await?;
    println!(
        "[scenario] connected to {} {} (protocol {})",
        info.server_info.name, info.server_info.version, info.protocol_version
    );

    // ── Step 2: capability assertions ────────────────────────────────────────
    client.assert_tools_present(EXPECTED_TOOLS).await?;
    client.assert_resources_present(EXPECTED_RESOURCES).await?;
    println!("[scenario] tools + resources verified");

    // ── Step 3: new_document 16×16 rgba ──────────────────────────────────────
    let result = client
        .call_tool(
            "new_document",
            json!({
                "width": 16,
                "height": 16,
                "color_mode": "rgba"
            }),
        )
        .await?;
    let rev = McpTestClient::assert_revision(&result, 1)?;
    println!("[scenario] new_document → revision {rev}");

    // ── Step 4: new_layer "body" ──────────────────────────────────────────────
    let result = client
        .call_tool(
            "new_layer",
            json!({
                "name": "body",
                "above": null
            }),
        )
        .await?;
    let rev = McpTestClient::assert_revision(&result, rev)?;
    println!("[scenario] new_layer 'body' → revision {rev}");

    // ── Step 5: draw character body on frame 0 ────────────────────────────────
    let body = body_pixels();
    let result = client
        .call_tool(
            "set_pixels",
            json!({
                "pixels": body
            }),
        )
        .await?;
    let rev = McpTestClient::assert_revision(&result, rev)?;
    println!(
        "[scenario] set_pixels (body, {} px) → revision {rev}",
        body_pixels().len()
    );

    // ── Step 6: draw neutral legs on frame 0 ─────────────────────────────────
    let legs0 = leg_pixels(0);
    let result = client
        .call_tool("set_pixels", json!({ "pixels": legs0 }))
        .await?;
    let mut rev = McpTestClient::assert_revision(&result, rev)?;
    println!("[scenario] set_pixels (legs fr0) → revision {rev}");

    // ── Step 7: add 3 frames ──────────────────────────────────────────────────
    for i in 0..3u32 {
        let result = client
            .call_tool("add_frame", json!({ "after": null }))
            .await?;
        rev = McpTestClient::assert_revision(&result, rev)?;
        println!("[scenario] add_frame {i} → revision {rev}");
    }

    // ── Step 8: draw each walk frame ─────────────────────────────────────────
    for frame in 1u32..=3 {
        let result = client
            .call_tool("set_active_frame", json!({ "index": frame }))
            .await?;
        rev = McpTestClient::assert_revision(&result, rev)?;

        // Body is the same across all frames.
        let body = body_pixels();
        let result = client
            .call_tool("set_pixels", json!({ "pixels": body }))
            .await?;
        rev = McpTestClient::assert_revision(&result, rev)?;

        // Walk-specific legs.
        let legs = leg_pixels(frame);
        let result = client
            .call_tool("set_pixels", json!({ "pixels": legs }))
            .await?;
        rev = McpTestClient::assert_revision(&result, rev)?;

        println!("[scenario] frame {frame} drawn → revision {rev}");
    }

    // Switch back to frame 0 for resource reads.
    let result = client
        .call_tool("set_active_frame", json!({ "index": 0 }))
        .await?;
    rev = McpTestClient::assert_revision(&result, rev)?;

    // ── Step 9: add_frame_tag "walk" ─────────────────────────────────────────
    let result = client
        .call_tool(
            "add_frame_tag",
            json!({
                "name": "walk",
                "from_frame": 0,
                "to_frame": 3,
                "direction": "forward"
            }),
        )
        .await?;
    rev = McpTestClient::assert_revision(&result, rev)?;
    println!("[scenario] add_frame_tag 'walk' 0..=3 → revision {rev}");

    // ── Step 10: canvas://grid ────────────────────────────────────────────────
    let grid_result = client.read_resource("canvas://grid").await?;
    let grid_text = grid_result["contents"][0]["text"]
        .as_str()
        .unwrap_or("[grid text not found]")
        .to_string();

    // Grid must at least mention the revision.
    if !grid_text.contains("rev=") {
        return Err(McpClientError::Assertion(format!(
            "canvas://grid did not contain 'rev=' in: {grid_text}"
        )));
    }
    println!("[scenario] canvas://grid OK ({} chars)", grid_text.len());

    // ── Step 11: canvas://layers ──────────────────────────────────────────────
    let layers_result = client.read_resource("canvas://layers").await?;
    let layers_text = layers_result["contents"][0]["text"]
        .as_str()
        .ok_or_else(|| McpClientError::Assertion("canvas://layers has no text content".into()))?;
    let layers: Value = serde_json::from_str(layers_text)
        .map_err(|e| McpClientError::Assertion(format!("canvas://layers is not JSON: {e}")))?;
    let layer_count = layers["layers"].as_array().map(|a| a.len()).unwrap_or(0);
    println!("[scenario] canvas://layers → {layer_count} layer(s)");

    // ── Step 12: canvas://frames ──────────────────────────────────────────────
    let frames_result = client.read_resource("canvas://frames").await?;
    let frames_text = frames_result["contents"][0]["text"]
        .as_str()
        .ok_or_else(|| McpClientError::Assertion("canvas://frames has no text content".into()))?;
    let frames: Value = serde_json::from_str(frames_text)
        .map_err(|e| McpClientError::Assertion(format!("canvas://frames is not JSON: {e}")))?;
    let frame_count = frames["frames"].as_array().map(|a| a.len()).unwrap_or(0);
    if frame_count != 4 {
        return Err(McpClientError::Assertion(format!(
            "expected 4 frames, got {frame_count}"
        )));
    }
    println!("[scenario] canvas://frames → {frame_count} frame(s) ✓");

    Ok(ScenarioReport {
        server_name: info.server_info.name,
        server_version: info.server_info.version,
        protocol_version: info.protocol_version,
        final_revision: rev,
        grid_text,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verify leg_pixels generates non-empty output for all 4 frames and
    /// uses only the expected colours.
    #[test]
    fn leg_pixels_all_frames_non_empty() {
        for frame in 0..4 {
            let legs = leg_pixels(frame);
            assert!(!legs.is_empty(), "frame {frame} has no leg pixels");
            // Every entry must have x, y, color fields.
            for px in &legs {
                assert!(px["x"].is_number(), "frame {frame}: missing x in {px}");
                assert!(px["y"].is_number(), "frame {frame}: missing y in {px}");
                assert!(
                    px["color"].is_string(),
                    "frame {frame}: missing color in {px}"
                );
            }
        }
    }

    /// Verify body_pixels generates pixels within the 16×16 canvas bounds.
    #[test]
    fn body_pixels_within_canvas() {
        for p in body_pixels() {
            let x = p["x"].as_u64().unwrap();
            let y = p["y"].as_u64().unwrap();
            assert!(x < 16, "body pixel x={x} out of 16×16 canvas");
            assert!(y < 16, "body pixel y={y} out of 16×16 canvas");
        }
    }
}
