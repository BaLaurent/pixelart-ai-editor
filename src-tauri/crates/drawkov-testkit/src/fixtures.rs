//! Programmatic fixture builders for documents, pixel batches, and macros (TASK-442).
//!
//! This module generates fixture data from drawkov-model types.  The generated
//! JSON is what gets committed to `fixtures/` (via `cargo run --bin gen-fixtures`).
//!
//! Fixtures that require manual capture from third-party tools (real `.ora`
//! and `.aseprite` reference files, real PNG goldens from a running app) are
//! documented in `fixtures/README.md` and are **not** generated here.

use drawkov_model::{Color, Command, Coord, MacroDef, TagDirection};
use serde_json::{json, Value};

// ─── Empty document fixture ───────────────────────────────────────────────────

/// Build the MCP `new_document` call arguments for an empty 16×16 RGBA document.
///
/// Committed as `fixtures/empty_doc.json` — this is the minimal "new project"
/// fixture consumed by the scripted client and round-trip tests.
pub fn empty_doc_args() -> Value {
    json!({
        "tool": "new_document",
        "arguments": {
            "width": 16,
            "height": 16,
            "color_mode": "rgba"
        }
    })
}

// ─── set_pixels fixtures ─────────────────────────────────────────────────────

/// A `set_pixels` arguments object with 100 red pixels (10×10 square).
pub fn valid_batch_100px() -> Value {
    let pixels: Vec<Value> = (0u32..100)
        .map(|i| json!({ "x": i % 10, "y": i / 10, "color": "#ff0000ff" }))
        .collect();
    json!({ "layer": null, "pixels": pixels })
}

/// A `set_pixels` arguments object with 1 000 pixels (40×25 rectangle).
///
/// Used by the performance harness as the canonical 1 000-pixel test case.
pub fn valid_batch_1000px() -> Value {
    let pixels: Vec<Value> = (0u32..1000)
        .map(|i| json!({ "x": i % 40, "y": i / 40, "color": "#00ff00ff" }))
        .collect();
    json!({ "layer": null, "pixels": pixels })
}

/// A `set_pixels` batch with an **invalid color string** (triggers a parse error).
pub fn invalid_bad_color() -> Value {
    json!({
        "layer": null,
        "pixels": [
            { "x": 0, "y": 0, "color": "not-a-color" },
            { "x": 1, "y": 0, "color": "#ff00gg00" }
        ]
    })
}

/// A `set_pixels` batch with an **out-of-bounds coordinate**.
///
/// Assumes a canvas smaller than 10 000 × 10 000 (virtually all real canvases).
pub fn invalid_out_of_bounds() -> Value {
    json!({
        "layer": null,
        "pixels": [
            { "x": 99999, "y": 99999, "color": "#ff0000ff" }
        ]
    })
}

// ─── Macro fixtures ───────────────────────────────────────────────────────────

/// A reference macro that draws a small red cross on the active layer.
pub fn macro_draw_cross() -> MacroDef {
    MacroDef {
        name: "draw-red-cross".into(),
        commands: vec![
            Command::DrawPixel {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                at: Coord { x: 8, y: 7 },
                color: Color::Rgba(255, 0, 0, 255),
            },
            Command::DrawPixel {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                at: Coord { x: 7, y: 8 },
                color: Color::Rgba(255, 0, 0, 255),
            },
            Command::DrawPixel {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                at: Coord { x: 8, y: 8 },
                color: Color::Rgba(255, 0, 0, 255),
            },
            Command::DrawPixel {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                at: Coord { x: 9, y: 8 },
                color: Color::Rgba(255, 0, 0, 255),
            },
            Command::DrawPixel {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                at: Coord { x: 8, y: 9 },
                color: Color::Rgba(255, 0, 0, 255),
            },
        ],
    }
}

/// A reference macro for a 4-frame walk animation setup.
///
/// Assumes a 16×16 RGBA document has been created and a single layer exists.
pub fn macro_walk_anim_4frame() -> MacroDef {
    let mut commands = Vec::new();

    // Rename the existing layer.
    commands.push(Command::RenameLayer {
        layer: None,
        layer_id: None,
        layer_name: Some("Layer 1".into()),
        name: "walk".into(),
    });

    // Add 3 more frames (total 4).
    for _ in 0..3 {
        commands.push(Command::AddFrame { after: None });
    }

    // Tag the walk animation.
    commands.push(Command::AddFrameTag {
        name: "walk".into(),
        from_frame: 0,
        to_frame: 3,
        direction: TagDirection::Forward,
    });

    // Set duration to 100ms per frame.
    for i in 0..4 {
        commands.push(Command::SetFrameDuration {
            index: i,
            duration_ms: 100,
        });
    }

    MacroDef {
        name: "walk-anim-4frame".into(),
        commands,
    }
}

// ─── Perf document description ────────────────────────────────────────────────

/// Metadata describing the perf fixture document (256×256, 10 layers, 20 frames).
///
/// The actual document is generated at test time by [`build_perf_doc_commands`];
/// committing all pixel data as JSON would be impractical.
pub struct PerfDocSpec {
    pub width: u32,
    pub height: u32,
    pub n_layers: usize,
    pub n_frames: usize,
}

impl Default for PerfDocSpec {
    fn default() -> Self {
        Self {
            width: 256,
            height: 256,
            n_layers: 10,
            n_frames: 20,
        }
    }
}

/// Build the command sequence to set up the §5.2 perf document from scratch.
///
/// Applies commands through the Core engine and returns the command list for
/// documentation / replay purposes.
pub fn build_perf_doc_commands(spec: &PerfDocSpec) -> Vec<Value> {
    let mut commands = Vec::new();

    // new_document
    commands.push(json!({
        "type": "new_document",
        "width": spec.width,
        "height": spec.height,
        "mode": "rgba",
        "palette": null
    }));

    // Add n_layers-1 additional layers (one already exists).
    for i in 1..spec.n_layers {
        commands.push(json!({
            "type": "new_layer",
            "name": format!("Layer {}", i + 1),
            "above": null
        }));
    }

    // Add n_frames-1 additional frames.
    for _ in 1..spec.n_frames {
        commands.push(json!({ "type": "add_frame", "after": null }));
    }

    // Scatter a few pixels on layer 0 frame 0 to make compositing non-trivial.
    let sample_pixels: Vec<Value> = (0u32..32)
        .flat_map(|x| {
            (0u32..32).map(move |y| json!({ "x": x * 8, "y": y * 8, "color": "#3a6ea5ff" }))
        })
        .collect();
    commands.push(json!({
        "type": "set_pixels",
        "layer_name": "Layer 1",
        "pixels": sample_pixels
    }));

    commands
}

// ─── gen-fixtures entry ───────────────────────────────────────────────────────

/// Generate all committable fixture files and write them to `out_dir`.
///
/// Called by `src/bin/gen_fixtures.rs`.
pub fn generate_all(out_dir: &std::path::Path) -> std::io::Result<()> {
    use std::fs;

    let write = |sub: &str, data: &Value| -> std::io::Result<()> {
        let path = out_dir.join(sub);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, serde_json::to_string_pretty(data).unwrap())?;
        println!("  wrote {}", path.display());
        Ok(())
    };

    let write_str = |sub: &str, data: &str| -> std::io::Result<()> {
        let path = out_dir.join(sub);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, data)?;
        println!("  wrote {}", path.display());
        Ok(())
    };

    // empty_doc.json
    write("empty_doc.json", &empty_doc_args())?;

    // set_pixels batches
    write("set_pixels/valid_batch_100px.json", &valid_batch_100px())?;
    write("set_pixels/valid_batch_1000px.json", &valid_batch_1000px())?;
    write("set_pixels/invalid_bad_color.json", &invalid_bad_color())?;
    write(
        "set_pixels/invalid_out_of_bounds.json",
        &invalid_out_of_bounds(),
    )?;

    // macros
    let cross = serde_json::to_value(macro_draw_cross()).unwrap();
    let walk = serde_json::to_value(macro_walk_anim_4frame()).unwrap();
    write("macros/draw_red_cross.json", &cross)?;
    write("macros/walk_anim_4frame.json", &walk)?;

    // perf_doc description (commands only; actual doc built at test time)
    let spec = PerfDocSpec::default();
    let perf_cmds = build_perf_doc_commands(&spec);
    let meta = json!({
        "description": "256×256 × 10-layer × 20-frame perf document setup commands",
        "width":    spec.width,
        "height":   spec.height,
        "n_layers": spec.n_layers,
        "n_frames": spec.n_frames,
        "setup_commands": perf_cmds,
        "note": "Apply these commands through the Core to construct the perf document at test time."
    });
    write("perf_doc/setup.json", &meta)?;

    // placeholder stubs for manually-captured fixtures
    let todo_png = json!({
        "status": "TODO-manual",
        "description": "Golden PNG from the Drawkov renderer — capture with a running app and copy here."
    });
    write("png/golden_16x16_walk_frame0.json", &todo_png)?;

    let todo_grid = json!({
        "status": "TODO-manual",
        "description": "Golden canvas://grid response — capture via MCP resource read on a known document."
    });
    write("canvas_grid_golden.json", &todo_grid)?;

    let todo_ora = json!({
        "status": "TODO-manual",
        "description": "Reference .ora file — open/export from Krita or GIMP; commit the .ora binary alongside this stub."
    });
    write("interop/reference.ora.json", &todo_ora)?;

    let todo_ase = json!({
        "status": "TODO-manual",
        "description": "Reference .aseprite file — export from Aseprite; commit the .aseprite binary alongside this stub."
    });
    write("interop/reference.aseprite.json", &todo_ase)?;

    write_str(
        "DONE",
        "Fixtures generated. See fixtures/README.md for manual-TODO items.\n",
    )?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_doc_args_shape() {
        let v = empty_doc_args();
        assert_eq!(v["tool"], "new_document");
        assert_eq!(v["arguments"]["width"], 16);
        assert_eq!(v["arguments"]["color_mode"], "rgba");
    }

    #[test]
    fn valid_batch_100px_count() {
        let v = valid_batch_100px();
        assert_eq!(v["pixels"].as_array().unwrap().len(), 100);
    }

    #[test]
    fn valid_batch_1000px_count() {
        let v = valid_batch_1000px();
        assert_eq!(v["pixels"].as_array().unwrap().len(), 1000);
    }

    #[test]
    fn macro_walk_anim_has_frame_tag() {
        let m = macro_walk_anim_4frame();
        let has_tag = m
            .commands
            .iter()
            .any(|c| matches!(c, Command::AddFrameTag { name, .. } if name == "walk"));
        assert!(has_tag, "walk animation macro must include add_frame_tag");
    }

    #[test]
    fn macro_serde_round_trip() {
        let m = macro_draw_cross();
        let json = serde_json::to_string(&m).unwrap();
        let m2: MacroDef = serde_json::from_str(&json).unwrap();
        assert_eq!(m2.name, "draw-red-cross");
        assert_eq!(m2.commands.len(), m.commands.len());
    }
}
