//! Onion-skin overlay: renders N previous/next ghost frames with distinct tints.
//!
//! Ghost frames are composited **beneath** the active frame.  The active frame
//! is drawn on top by [`composite_frame`] after `apply_onion` returns.
//!
//! [`composite_frame`]: crate::composite::composite_frame

use image::RgbaImage;

use drawkov_model::{BlendMode, Document};

use crate::blend::composite_pixel;
use crate::composite::composite_frame_raw;

// ─── OnionOpts ─────────────────────────────────────────────────────────────

/// Configuration for onion-skin rendering.
#[derive(Debug, Clone)]
pub struct OnionOpts {
    /// Number of previous frames to show (0 = none).
    pub prev_count: u32,
    /// Number of next frames to show (0 = none).
    pub next_count: u32,
    /// Global opacity applied to every ghost frame (0.0–1.0).
    pub opacity: f32,
    /// RGB tint colour for previous-frame ghosts (default: warm red).
    pub prev_tint: [u8; 3],
    /// RGB tint colour for next-frame ghosts (default: cool blue).
    pub next_tint: [u8; 3],
    /// Strength of the tint colour mix (0.0 = original, 1.0 = solid tint).
    pub tint_strength: f32,
}

impl Default for OnionOpts {
    fn default() -> Self {
        Self {
            prev_count: 1,
            next_count: 1,
            opacity: 0.4,
            prev_tint: [255, 64, 64],
            next_tint: [64, 64, 255],
            tint_strength: 0.7,
        }
    }
}

// ─── Public API ────────────────────────────────────────────────────────────

/// Composite ghost frames (previous then next) onto `canvas`.
///
/// The active frame at `frame_idx` is **not** drawn here; the caller
/// ([`composite_frame`]) blits it on top afterwards.
///
/// [`composite_frame`]: crate::composite::composite_frame
pub fn apply_onion(
    canvas: &mut RgbaImage,
    document: &Document,
    frame_idx: usize,
    opts: &OnionOpts,
) {
    let n = document.frames.len();

    // Previous frames — oldest rendered first so the nearest is on top.
    let prev_count = opts.prev_count as usize;
    let prev_start = frame_idx.saturating_sub(prev_count);
    for fi in prev_start..frame_idx {
        let ghost = composite_frame_raw(document, fi);
        blend_ghost(
            canvas,
            &ghost,
            opts.prev_tint,
            opts.opacity,
            opts.tint_strength,
        );
    }

    // Next frames — nearest first.
    for step in 1..=(opts.next_count as usize) {
        let fi = frame_idx + step;
        if fi >= n {
            break;
        }
        let ghost = composite_frame_raw(document, fi);
        blend_ghost(
            canvas,
            &ghost,
            opts.next_tint,
            opts.opacity,
            opts.tint_strength,
        );
    }
}

// ─── Crate-internal helpers ────────────────────────────────────────────────

/// Blend a tinted ghost image onto `canvas` using Normal-over compositing.
pub(crate) fn blend_ghost(
    canvas: &mut RgbaImage,
    ghost: &RgbaImage,
    tint: [u8; 3],
    opacity: f32,
    tint_strength: f32,
) {
    for (x, y, gp) in ghost.enumerate_pixels() {
        let a = gp[3];
        if a == 0 {
            continue;
        }
        let rgb = tint_pixel([gp[0], gp[1], gp[2]], tint, tint_strength);
        let src = [
            rgb[0],
            rgb[1],
            rgb[2],
            (a as f32 * opacity).round().clamp(0.0, 255.0) as u8,
        ];
        let dp = canvas.get_pixel(x, y);
        let out = composite_pixel([dp[0], dp[1], dp[2], dp[3]], src, BlendMode::Normal, 1.0);
        canvas.put_pixel(x, y, image::Rgba(out));
    }
}

/// Linearly interpolate an RGB pixel toward `tint` by `strength` ∈ `[0, 1]`.
fn tint_pixel(rgb: [u8; 3], tint: [u8; 3], strength: f32) -> [u8; 3] {
    [
        lerp_u8(rgb[0], tint[0], strength),
        lerp_u8(rgb[1], tint[1], strength),
        lerp_u8(rgb[2], tint[2], strength),
    ]
}

#[inline]
fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    let v = a as f32 * (1.0 - t) + b as f32 * t;
    v.round().clamp(0.0, 255.0) as u8
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use drawkov_model::{Cel, ColorMode, Document, Frame, Layer, Palette, PixelBuffer};
    use uuid::Uuid;

    /// Build a 2-frame, 1-layer doc where frame 0 has `c0` at (0,0) and frame 1 has `c1`.
    fn two_frame_doc(c0: [u8; 4], c1: [u8; 4]) -> Document {
        let fid0 = Uuid::new_v4();
        let fid1 = Uuid::new_v4();
        let lid = Uuid::new_v4();
        let mut buf0 = PixelBuffer::new(4, 4);
        let mut buf1 = PixelBuffer::new(4, 4);
        buf0.set(0, 0, c0);
        buf1.set(0, 0, c1);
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
            frames: vec![
                Frame {
                    id: fid0,
                    index: 0,
                    duration_ms: 100,
                },
                Frame {
                    id: fid1,
                    index: 1,
                    duration_ms: 100,
                },
            ],
            tags: vec![],
            cels: vec![
                Cel {
                    id: Uuid::new_v4(),
                    frame_id: fid0,
                    layer_id: lid,
                    linked_cel_id: None,
                    buffer: buf0,
                },
                Cel {
                    id: Uuid::new_v4(),
                    frame_id: fid1,
                    layer_id: lid,
                    linked_cel_id: None,
                    buffer: buf1,
                },
            ],
            palette: Palette {
                id: Uuid::new_v4(),
                name: "p".into(),
                indexed: false,
                colors: vec![],
            },
        }
    }

    #[test]
    fn disabled_onion_equals_plain_composite() {
        let doc = two_frame_doc([255, 0, 0, 255], [0, 0, 255, 255]);
        let plain = crate::composite::composite_frame(&doc, 1, None);
        let with_zero_onion = crate::composite::composite_frame(
            &doc,
            1,
            Some(OnionOpts {
                prev_count: 0,
                next_count: 0,
                ..Default::default()
            }),
        );
        for (a, b) in plain.pixels().zip(with_zero_onion.pixels()) {
            assert_eq!(a.0, b.0);
        }
    }

    #[test]
    fn prev_ghost_frame_visible_with_tint() {
        // Frame 1 (active) = transparent; frame 0 (ghost) = red.
        // With onion enabled for frame 1, ghost of frame 0 should be visible
        // at (0,0) with prev_tint applied.
        let doc = two_frame_doc([255, 0, 0, 255], [0, 0, 0, 0]);
        let opts = OnionOpts {
            prev_count: 1,
            next_count: 0,
            opacity: 1.0,
            prev_tint: [255, 0, 0],
            tint_strength: 0.0, // no tint shift → original colour preserved
            ..Default::default()
        };
        let img = crate::composite::composite_frame(&doc, 1, Some(opts));
        let px = img.get_pixel(0, 0).0;
        // Ghost should be visible (non-zero alpha)
        assert!(px[3] > 0, "ghost should be visible");
    }

    #[test]
    fn next_ghost_frame_visible_with_tint() {
        // Frame 0 (active) = transparent; frame 1 (ghost) = blue.
        let doc = two_frame_doc([0, 0, 0, 0], [0, 0, 255, 255]);
        let opts = OnionOpts {
            prev_count: 0,
            next_count: 1,
            opacity: 1.0,
            next_tint: [0, 0, 255],
            tint_strength: 0.0,
            ..Default::default()
        };
        let img = crate::composite::composite_frame(&doc, 0, Some(opts));
        let px = img.get_pixel(0, 0).0;
        assert!(px[3] > 0, "next ghost should be visible");
    }

    #[test]
    fn active_frame_overwrites_ghost() {
        // Both frame 0 and frame 1 have opaque pixels at (0,0).
        // Active (frame 1) should be on top.
        let doc = two_frame_doc([255, 0, 0, 255], [0, 255, 0, 255]); // red ghost, green active
        let opts = OnionOpts {
            prev_count: 1,
            next_count: 0,
            opacity: 1.0,
            tint_strength: 0.0, // preserve original colours for easy assertion
            ..Default::default()
        };
        let img = crate::composite::composite_frame(&doc, 1, Some(opts));
        // The active frame (green) is fully opaque → should dominate.
        let px = img.get_pixel(0, 0).0;
        assert_eq!(px[0..3], [0, 255, 0], "active frame (green) must be on top");
    }

    #[test]
    fn blend_ghost_applies_opacity() {
        let mut canvas = RgbaImage::new(2, 2);
        let mut ghost = RgbaImage::new(2, 2);
        ghost.put_pixel(0, 0, image::Rgba([255, 255, 255, 255]));
        blend_ghost(&mut canvas, &ghost, [255, 255, 255], 0.5, 0.0);
        let px = canvas.get_pixel(0, 0).0;
        // opacity=0.5 → alpha ≈ 128
        assert!((px[3] as i32 - 128).abs() <= 1, "alpha={}", px[3]);
    }
}
