//! `canvas://grid` text renderer (§3.9, §4.5 of the MCP spec).
//!
//! Produces a deterministic, human-readable text representation of a
//! rectangular window of the composited canvas for LLM consumption.
//!
//! # Format — RGBA mode
//!
//! ```text
//! GRID w=8 h=4 x=0 y=0 rev=7
//! ........
//! ..AAABBB
//! ..AAABBB
//! ........
//!
//! LEGEND
//! . transparent
//! A #ff0000ff
//! B #00ff00ff
//! ```
//!
//! Each pixel is a **single character** token; rows are `\n`-separated.
//!
//! # Format — Indexed mode
//!
//! ```text
//! GRID w=4 h=3 x=0 y=0 rev=3 mode=indexed
//!  .  .  .  .
//!  .  1  2  .
//!  .  .  .  .
//!
//! LEGEND
//! . transparent
//! 1 #ff0000ff
//! 2 #00ff00ff
//! ```
//!
//! Cells are right-aligned in a fixed column width (determined by palette size),
//! separated by a single space.
//!
//! # Determinism
//!
//! Token assignment for RGBA mode uses lexicographic sort by `[r, g, b, a]`.
//! The token alphabet is `A..=Z`, `a..=z`, `0..=9` (62 slots); colours beyond
//! 62 unique entries render as `*` and are omitted from the legend.
//!
//! # Hard cap and downsampling
//!
//! The output grid is always at most **64 × 64** cells.  When the requested window
//! exceeds this in either dimension, the window is **block-downsampled**: an integer
//! `scale = ceil(max(w, h) / 64)` maps each output cell to a `scale × scale` block of
//! source pixels; the cell takes the first non-transparent pixel found in the block
//! (row-major).  The header reports `src=<w>x<h> scale=<n>` so consumers know the
//! mapping.  Windows already within 64 × 64 are rendered 1:1, identical to the
//! previous behaviour.

use std::collections::BTreeMap;

use drawkov_model::{ColorMode, Document, PixelBuffer, Revision};
use uuid::Uuid;

use crate::composite::{composite_frame_raw, effective_props};

// ─── GridWindow ────────────────────────────────────────────────────────────

/// Rectangular view into the canvas for the grid resource.
#[derive(Debug, Clone, Copy)]
pub struct GridWindow {
    /// Left edge, in canvas pixels.
    pub x: u32,
    /// Top edge, in canvas pixels.
    pub y: u32,
    /// Width of the window; downsampled when this exceeds [`GRID_CAP`].
    pub w: u32,
    /// Height of the window; downsampled when this exceeds [`GRID_CAP`].
    pub h: u32,
}

/// Hard cap on grid dimensions (width and height each).
pub const GRID_CAP: u32 = 64;

impl Default for GridWindow {
    fn default() -> Self {
        Self {
            x: 0,
            y: 0,
            w: 32,
            h: 32,
        }
    }
}

// ─── Public API ────────────────────────────────────────────────────────────

/// Render the composited active frame as grid text within `win`.
///
/// When the window fits within [`GRID_CAP`] × [`GRID_CAP`], pixels are rendered 1:1.
/// When the window is larger, it is block-downsampled so the output always fits within
/// [`GRID_CAP`] × [`GRID_CAP`]; the header reports `src=` and `scale=`.
/// Out-of-bounds pixels (window extends past canvas edge) are treated as transparent.
pub fn grid_text(document: &Document, revision: Revision, win: GridWindow) -> String {
    // Compute scale factor: when the window exceeds GRID_CAP in either dimension,
    // block-downsample so the output fits within GRID_CAP × GRID_CAP.
    let scale = if win.w <= GRID_CAP && win.h <= GRID_CAP {
        1u32
    } else {
        // ceil(max(w, h) / GRID_CAP)
        win.w.max(win.h).div_ceil(GRID_CAP)
    };
    // Output dimensions after downsampling (ceil ensures all source pixels are covered).
    let out_w = win.w.div_ceil(scale);
    let out_h = win.h.div_ceil(scale);

    // Composite the active frame.
    let frame_idx = document.active_frame;
    let img = composite_frame_raw(document, frame_idx);

    match document.color_mode {
        ColorMode::Rgba => grid_text_rgba(&img, win, out_w, out_h, scale, revision),
        ColorMode::Indexed => grid_text_indexed(document, win, out_w, out_h, scale, revision),
    }
}

// ─── RGBA mode ─────────────────────────────────────────────────────────────

fn grid_text_rgba(
    img: &image::RgbaImage,
    win: GridWindow,
    out_w: u32,
    out_h: u32,
    scale: u32,
    revision: u64,
) -> String {
    // Build a downsampled pixel grid: one representative RGBA value per output cell.
    // For scale == 1 this is a 1:1 read; for scale > 1 each cell scans a scale×scale
    // source block in row-major order and picks the first non-transparent pixel.
    let mut ds: Vec<Option<[u8; 4]>> = Vec::with_capacity((out_w * out_h) as usize);
    for out_wy in 0..out_h {
        for out_wx in 0..out_w {
            let rep: Option<[u8; 4]> = 'blk: {
                for by in 0..scale {
                    for bx in 0..scale {
                        let sx = win.x + out_wx * scale + bx;
                        let sy = win.y + out_wy * scale + by;
                        if sx < img.width() && sy < img.height() {
                            let px = img.get_pixel(sx, sy).0;
                            if px[3] > 0 {
                                break 'blk Some(px);
                            }
                        }
                    }
                }
                None
            };
            ds.push(rep);
        }
    }

    // Collect unique non-transparent RGBA values from the downsampled grid.
    let mut color_set: BTreeMap<[u8; 4], ()> = BTreeMap::new();
    for &rep in &ds {
        if let Some(px) = rep {
            color_set.insert(px, ());
        }
    }

    // Assign tokens to sorted unique colours (deterministic).
    const TOKENS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut color_to_token: BTreeMap<[u8; 4], char> = BTreeMap::new();
    for (i, (color, _)) in color_set.iter().enumerate() {
        let ch = if i < TOKENS.len() {
            TOKENS[i] as char
        } else {
            '*'
        };
        color_to_token.insert(*color, ch);
    }

    let mut out = String::with_capacity((out_w as usize + 1) * out_h as usize + 256);

    // Header: include src= and scale= only when downsampling is active.
    if scale > 1 {
        out.push_str(&format!(
            "GRID w={out_w} h={out_h} x={} y={} src={}x{} scale={scale} rev={revision}\n",
            win.x, win.y, win.w, win.h
        ));
    } else {
        out.push_str(&format!(
            "GRID w={out_w} h={out_h} x={} y={} rev={revision}\n",
            win.x, win.y
        ));
    }

    // Pixel rows from the downsampled grid.
    for (i, rep) in ds.iter().enumerate() {
        let ch = match rep {
            None => '.',
            Some(px) => *color_to_token.get(px).unwrap_or(&'*'),
        };
        out.push(ch);
        if (i as u32 + 1).is_multiple_of(out_w) {
            out.push('\n');
        }
    }

    // Legend.
    out.push('\n');
    out.push_str("LEGEND\n");
    out.push_str(". transparent\n");
    let mut seen_overflow = false;
    for (color, &ch) in &color_to_token {
        if ch == '*' {
            if !seen_overflow {
                out.push_str("* (additional colours not shown)\n");
                seen_overflow = true;
            }
            continue;
        }
        out.push_str(&format!(
            "{ch} #{:02x}{:02x}{:02x}{:02x}\n",
            color[0], color[1], color[2], color[3]
        ));
    }

    out
}

// ─── Indexed mode ──────────────────────────────────────────────────────────

fn grid_text_indexed(
    document: &drawkov_model::Document,
    win: GridWindow,
    out_w: u32,
    out_h: u32,
    scale: u32,
    revision: u64,
) -> String {
    let palette = &document.palette.colors;
    // Column width: enough digits for the largest palette index.
    let col_w = col_width(palette.len());
    let row_stride = out_w as usize * (col_w + 1) + 1; // +1 space separator, +1 newline

    let mut out = String::with_capacity(row_stride * out_h as usize + 256);

    // Header: include src= and scale= only when downsampling is active.
    if scale > 1 {
        out.push_str(&format!(
            "GRID w={out_w} h={out_h} x={} y={} src={}x{} scale={scale} rev={revision} mode=indexed\n",
            win.x, win.y, win.w, win.h
        ));
    } else {
        out.push_str(&format!(
            "GRID w={out_w} h={out_h} x={} y={} rev={revision} mode=indexed\n",
            win.x, win.y
        ));
    }

    // Build layer/cel lookup for top-wins scan.
    let layer_map: std::collections::HashMap<Uuid, &drawkov_model::Layer> =
        document.layers.iter().map(|l| (l.id, l)).collect();
    let cel_by_id: std::collections::HashMap<Uuid, &drawkov_model::Cel> =
        document.cels.iter().map(|c| (c.id, c)).collect();

    let frame_idx = document.active_frame;
    let Some(frame) = document.frames.get(frame_idx) else {
        // No frames — emit blank grid.
        emit_blank_grid(&mut out, out_w, out_h, col_w);
        out.push('\n');
        out.push_str("LEGEND\n. transparent\n");
        return out;
    };

    let cel_by_fl: std::collections::HashMap<(Uuid, Uuid), &drawkov_model::Cel> = document
        .cels
        .iter()
        .map(|c| ((c.frame_id, c.layer_id), c))
        .collect();

    // Sorted layers descending (top-most first) for the top-wins rule.
    let mut sorted_desc: Vec<&drawkov_model::Layer> = document.layers.iter().collect();
    sorted_desc.sort_by_key(|l| std::cmp::Reverse(l.z_order));

    let mut used_indices: BTreeMap<u16, ()> = BTreeMap::new();

    // Pixel rows: block-sample for scale > 1, 1:1 for scale == 1.
    for out_wy in 0..out_h {
        for out_wx in 0..out_w {
            let cell: Option<u16> = 'blk: {
                for by in 0..scale {
                    for bx in 0..scale {
                        let sx = win.x + out_wx * scale + bx;
                        let sy = win.y + out_wy * scale + by;
                        if let Some(idx) = indexed_top_pixel(
                            sx,
                            sy,
                            frame.id,
                            &sorted_desc,
                            &layer_map,
                            &cel_by_fl,
                            &cel_by_id,
                        ) {
                            break 'blk Some(idx);
                        }
                    }
                }
                None
            };
            let s = match cell {
                None => format!("{:>width$}", ".", width = col_w),
                Some(idx) => {
                    used_indices.insert(idx, ());
                    format!("{:>col_w$}", idx)
                }
            };
            if out_wx == 0 {
                // Leading space before first cell to match column width pattern.
                out.push(' ');
            }
            out.push_str(&s);
            if out_wx + 1 < out_w {
                out.push(' ');
            }
        }
        out.push('\n');
    }

    // Legend.
    out.push('\n');
    out.push_str("LEGEND\n");
    out.push_str(". transparent\n");
    for idx in used_indices.keys() {
        let rgba = palette.get(*idx as usize).copied().unwrap_or([0, 0, 0, 0]);
        out.push_str(&format!(
            "{idx} #{:02x}{:02x}{:02x}{:02x}\n",
            rgba[0], rgba[1], rgba[2], rgba[3]
        ));
    }

    out
}

/// Find the top-visible non-transparent palette index at `(cx, cy)`.
fn indexed_top_pixel(
    cx: u32,
    cy: u32,
    frame_id: Uuid,
    sorted_desc: &[&drawkov_model::Layer],
    layer_map: &std::collections::HashMap<Uuid, &drawkov_model::Layer>,
    cel_by_fl: &std::collections::HashMap<(Uuid, Uuid), &drawkov_model::Cel>,
    cel_by_id: &std::collections::HashMap<Uuid, &drawkov_model::Cel>,
) -> Option<u16> {
    for layer in sorted_desc {
        let (vis, _) = effective_props(layer, layer_map);
        if !vis {
            continue;
        }
        let Some(cel) = cel_by_fl.get(&(frame_id, layer.id)) else {
            continue;
        };
        let buf = follow_link(cel, cel_by_id);
        if cx >= buf.dims().0 || cy >= buf.dims().1 {
            continue;
        }
        if let Some(raw) = buf.get(cx, cy) {
            // Indexed convention: raw = [idx_lo, idx_hi, 0, 255]
            if raw[3] > 0 {
                let idx = drawkov_model::decode_index(raw);
                return Some(idx);
            }
        }
    }
    None
}

fn follow_link<'a>(
    cel: &'a drawkov_model::Cel,
    cel_by_id: &std::collections::HashMap<Uuid, &'a drawkov_model::Cel>,
) -> &'a PixelBuffer {
    let mut cur = cel;
    let mut steps = 0u32;
    while let Some(lid) = cur.linked_cel_id {
        if steps > 100 {
            break;
        }
        steps += 1;
        match cel_by_id.get(&lid) {
            Some(linked) => cur = linked,
            None => break,
        }
    }
    &cur.buffer
}

fn col_width(palette_len: usize) -> usize {
    if palette_len <= 10 {
        1
    } else if palette_len <= 100 {
        2
    } else if palette_len <= 1000 {
        3
    } else if palette_len <= 10000 {
        4
    } else {
        5
    }
}

fn emit_blank_grid(out: &mut String, w: u32, h: u32, col_w: usize) {
    for _ in 0..h {
        for wx in 0..w {
            if wx == 0 {
                out.push(' ');
            }
            out.push_str(&format!("{:>col_w$}", "."));
            if wx + 1 < w {
                out.push(' ');
            }
        }
        out.push('\n');
    }
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use drawkov_model::{Cel, ColorMode, Document, Frame, Layer, Palette, PixelBuffer};
    use uuid::Uuid;

    fn rgba_doc(pixel: Option<[u8; 4]>) -> Document {
        let fid = Uuid::new_v4();
        let lid = Uuid::new_v4();
        let mut buf = PixelBuffer::new(4, 4);
        if let Some(p) = pixel {
            buf.set(1, 1, p);
        }
        Document {
            id: Uuid::new_v4(),
            name: "t".into(),
            width: 4,
            height: 4,
            color_mode: ColorMode::Rgba,
            active_frame: 0,
            active_layer: 0,
            layers: vec![Layer {
                id: lid,
                z_order: 0,
                name: "L".into(),
                opacity: 1.0,
                blend_mode: drawkov_model::BlendMode::Normal,
                visible: true,
                locked: false,
                group_id: None,
            }],
            frames: vec![Frame {
                id: fid,
                index: 0,
                duration_ms: 100,
            }],
            tags: vec![],
            cels: vec![Cel {
                id: Uuid::new_v4(),
                frame_id: fid,
                layer_id: lid,
                linked_cel_id: None,
                buffer: buf,
            }],
            palette: Palette {
                id: Uuid::new_v4(),
                name: "p".into(),
                indexed: false,
                colors: vec![],
            },
        }
    }

    #[test]
    fn golden_empty_canvas_all_dots() {
        let doc = rgba_doc(None);
        let text = grid_text(
            &doc,
            5,
            GridWindow {
                x: 0,
                y: 0,
                w: 4,
                h: 4,
            },
        );
        assert!(
            text.starts_with("GRID w=4 h=4 x=0 y=0 rev=5\n"),
            "header: {}",
            &text[..text.find('\n').unwrap()]
        );
        // All pixels are transparent → all '.'
        for line in text.lines().skip(1).take(4) {
            assert!(line.chars().all(|c| c == '.'), "row: {line:?}");
        }
    }

    #[test]
    fn golden_single_pixel_token() {
        let doc = rgba_doc(Some([255, 0, 0, 255]));
        let text = grid_text(
            &doc,
            7,
            GridWindow {
                x: 0,
                y: 0,
                w: 4,
                h: 4,
            },
        );
        // Pixel is at (1,1) in the doc; in the text row index 1 (0-based after header)
        // and col 1.
        let rows: Vec<&str> = text.lines().collect();
        // rows[0] = header, rows[1..4] = pixel rows
        let row1 = rows[2]; // y=1
        assert_eq!(
            row1.chars().nth(1),
            Some('A'),
            "token at (1,1) should be 'A': {row1}"
        );
        assert!(text.contains("A #ff0000ff"), "legend must contain A → red");
    }

    #[test]
    fn cap_downsamples_oversized_window() {
        let doc = rgba_doc(None);
        // Request 100×100: scale = ceil(100/64) = 2, output = 50×50.
        let text = grid_text(
            &doc,
            1,
            GridWindow {
                x: 0,
                y: 0,
                w: 100,
                h: 100,
            },
        );
        let header = &text[..text.find('\n').unwrap()];
        assert!(
            header.contains("w=50") && header.contains("h=50"),
            "output dims must be ceil(100/2)=50: {header}"
        );
        assert!(
            header.contains("src=100x100"),
            "header must report full src dimensions: {header}"
        );
        assert!(
            header.contains("scale=2"),
            "header must report scale factor: {header}"
        );
    }

    #[test]
    fn deterministic_token_assignment() {
        // Same document should produce byte-identical output every call.
        let doc1 = rgba_doc(Some([0, 255, 0, 255]));
        let doc2 = rgba_doc(Some([0, 255, 0, 255]));
        let t1 = grid_text(&doc1, 3, GridWindow::default());
        let t2 = grid_text(&doc2, 3, GridWindow::default());
        assert_eq!(t1, t2);
    }

    #[test]
    fn legend_contains_transparent_marker() {
        let doc = rgba_doc(None);
        let text = grid_text(
            &doc,
            1,
            GridWindow {
                x: 0,
                y: 0,
                w: 2,
                h: 2,
            },
        );
        assert!(text.contains("LEGEND"), "must have LEGEND section");
        assert!(
            text.contains(". transparent"),
            "must have transparent marker"
        );
    }

    #[test]
    fn out_of_canvas_pixels_are_dots() {
        // Window starts outside the canvas (4×4 doc, window at x=10, y=10).
        let doc = rgba_doc(Some([255, 0, 0, 255]));
        let text = grid_text(
            &doc,
            1,
            GridWindow {
                x: 10,
                y: 10,
                w: 4,
                h: 4,
            },
        );
        for line in text.lines().skip(1).take(4) {
            assert!(
                line.chars().all(|c| c == '.'),
                "out-of-canvas must be '.': {line}"
            );
        }
    }

    /// Build a 256×256 RGBA document with a distinct opaque pixel in each quadrant.
    fn big_quad_doc() -> Document {
        let fid = Uuid::new_v4();
        let lid = Uuid::new_v4();
        let mut buf = PixelBuffer::new(256, 256);
        buf.set(10, 10, [255, 0, 0, 255]); // top-left
        buf.set(200, 10, [0, 255, 0, 255]); // top-right
        buf.set(10, 200, [0, 0, 255, 255]); // bottom-left
        buf.set(200, 200, [255, 255, 0, 255]); // bottom-right
        Document {
            id: Uuid::new_v4(),
            name: "big".into(),
            width: 256,
            height: 256,
            color_mode: ColorMode::Rgba,
            active_frame: 0,
            active_layer: 0,
            layers: vec![Layer {
                id: lid,
                z_order: 0,
                name: "L".into(),
                opacity: 1.0,
                blend_mode: drawkov_model::BlendMode::Normal,
                visible: true,
                locked: false,
                group_id: None,
            }],
            frames: vec![Frame {
                id: fid,
                index: 0,
                duration_ms: 100,
            }],
            tags: vec![],
            cels: vec![Cel {
                id: Uuid::new_v4(),
                frame_id: fid,
                layer_id: lid,
                linked_cel_id: None,
                buffer: buf,
            }],
            palette: Palette {
                id: Uuid::new_v4(),
                name: "p".into(),
                indexed: false,
                colors: vec![],
            },
        }
    }

    #[test]
    fn downsample_covers_all_four_quadrants() {
        // 256×256 canvas → scale = ceil(256/64) = 4, output = 64×64.
        // Marks at (10,10), (200,10), (10,200), (200,200) map to output cells
        // (2,2), (50,2), (2,50), (50,50) — one per quadrant.
        let doc = big_quad_doc();
        let win = GridWindow {
            x: 0,
            y: 0,
            w: 256,
            h: 256,
        };
        let text = grid_text(&doc, 1, win);

        let header = &text[..text.find('\n').unwrap()];
        assert!(
            header.contains("src=256x256"),
            "header must report full src dimensions: {header}"
        );
        assert!(
            header.contains("scale=4"),
            "header must report scale=4 for 256×256: {header}"
        );

        // Collect pixel rows (lines between header and the blank separator before LEGEND).
        let pixel_rows: Vec<&str> = text.lines().skip(1).take_while(|l| !l.is_empty()).collect();
        assert_eq!(pixel_rows.len(), 64, "must have exactly 64 output rows");

        let quadrant_has_token = |rows: &[&str],
                                  row_start: usize,
                                  row_end: usize,
                                  col_start: usize,
                                  col_end: usize|
         -> bool {
            rows[row_start..row_end].iter().any(|r| {
                r.chars()
                    .skip(col_start)
                    .take(col_end - col_start)
                    .any(|c| c != '.')
            })
        };

        assert!(
            quadrant_has_token(&pixel_rows, 0, 32, 0, 32),
            "top-left quadrant must contain a non-transparent token"
        );
        assert!(
            quadrant_has_token(&pixel_rows, 0, 32, 32, 64),
            "top-right quadrant must contain a non-transparent token"
        );
        assert!(
            quadrant_has_token(&pixel_rows, 32, 64, 0, 32),
            "bottom-left quadrant must contain a non-transparent token"
        );
        assert!(
            quadrant_has_token(&pixel_rows, 32, 64, 32, 64),
            "bottom-right quadrant must contain a non-transparent token"
        );
    }
}
