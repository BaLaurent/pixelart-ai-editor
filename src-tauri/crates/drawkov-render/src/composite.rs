//! Layer compositor: sorts layers, resolves cels, blends them bottom-to-top.
//!
//! See `lib.rs` for the group-propagation and indexed-mode conventions.

use std::collections::HashMap;

use image::RgbaImage;
use uuid::Uuid;

use drawkov_model::{BlendMode, Cel, ColorMode, Document, Layer, PixelBuffer};

use crate::blend::composite_pixel;
use crate::onion::OnionOpts;

// ─── Public API ────────────────────────────────────────────────────────────

/// Composite all visible layers for `frame_idx` into an RGBA image.
///
/// Layers are drawn bottom-to-top (ascending `z_order`).  Group propagation and
/// indexed-pixel resolution are applied; see the crate docs for both rules.
///
/// Pass `onion = Some(opts)` to overlay ghost frames beneath the active frame.
/// Returns an all-transparent image for an out-of-bounds `frame_idx`.
pub fn composite_frame(
    document: &Document,
    frame_idx: usize,
    onion: Option<OnionOpts>,
) -> RgbaImage {
    match onion {
        None => composite_frame_raw(document, frame_idx),
        Some(opts) if opts.prev_count == 0 && opts.next_count == 0 => {
            composite_frame_raw(document, frame_idx)
        }
        Some(opts) => {
            let (w, h) = (document.width, document.height);
            let mut canvas = RgbaImage::new(w, h);

            // Ghost frames go under the active frame.
            crate::onion::apply_onion(&mut canvas, document, frame_idx, &opts);

            // Active frame on top.
            let active = composite_frame_raw(document, frame_idx);
            blit_over(&mut canvas, &active);

            canvas
        }
    }
}

// ─── Crate-internal helpers ────────────────────────────────────────────────

/// Composite a single frame without any onion skin.  Used by the onion module
/// and the sheet/preview helpers.
pub(crate) fn composite_frame_raw(document: &Document, frame_idx: usize) -> RgbaImage {
    let (w, h) = (document.width, document.height);
    let mut canvas = RgbaImage::new(w, h);

    let Some(frame) = document.frames.get(frame_idx) else {
        return canvas;
    };

    let layer_map: HashMap<Uuid, &Layer> = document.layers.iter().map(|l| (l.id, l)).collect();

    let cel_by_id: HashMap<Uuid, &Cel> = document.cels.iter().map(|c| (c.id, c)).collect();

    let cel_by_fl: HashMap<(Uuid, Uuid), &Cel> = document
        .cels
        .iter()
        .map(|c| ((c.frame_id, c.layer_id), c))
        .collect();

    // Sort ascending by z_order so lower layers are drawn first.
    let mut sorted_layers: Vec<&Layer> = document.layers.iter().collect();
    sorted_layers.sort_by_key(|l| l.z_order);

    for layer in sorted_layers {
        let (eff_visible, eff_opacity) = effective_props(layer, &layer_map);
        if !eff_visible || eff_opacity <= 0.0 {
            continue;
        }

        let Some(cel) = cel_by_fl.get(&(frame.id, layer.id)) else {
            continue;
        };
        let buffer = resolve_buffer(cel, &cel_by_id);

        blit_layer(
            &mut canvas,
            buffer,
            document.color_mode,
            &document.palette.colors,
            layer.blend_mode,
            eff_opacity,
        );
    }

    canvas
}

/// Compute effective (visible, opacity) for a layer by walking its group chain.
///
/// **Rule**: effective_opacity = product of all opacities in the chain;
/// effective_visible = AND of all visible flags.  Stops at root or a dangling ref.
pub(crate) fn effective_props(layer: &Layer, layer_map: &HashMap<Uuid, &Layer>) -> (bool, f32) {
    let mut visible = layer.visible;
    let mut opacity = layer.opacity;
    let mut current_gid = layer.group_id;
    let mut guard = 0u32;

    while let Some(gid) = current_gid {
        if guard > 64 {
            break; // cycle guard
        }
        guard += 1;
        match layer_map.get(&gid) {
            Some(group) => {
                if !group.visible {
                    visible = false;
                }
                opacity *= group.opacity;
                current_gid = group.group_id;
            }
            None => break, // dangling group_id → treat as root
        }
    }

    (visible, opacity)
}

/// Follow `linked_cel_id` to the ultimate pixel buffer (cycle-safe, max 100 hops).
fn resolve_buffer<'a>(cel: &'a Cel, cel_by_id: &HashMap<Uuid, &'a Cel>) -> &'a PixelBuffer {
    let mut current = cel;
    let mut steps = 0u32;
    while let Some(linked_id) = current.linked_cel_id {
        if steps > 100 {
            break;
        }
        steps += 1;
        match cel_by_id.get(&linked_id) {
            Some(linked) => current = linked,
            None => break,
        }
    }
    &current.buffer
}

/// Blit all non-transparent pixels from `buffer` onto `canvas` using `blend_mode`
/// and `opacity`.
fn blit_layer(
    canvas: &mut RgbaImage,
    buffer: &PixelBuffer,
    color_mode: ColorMode,
    palette: &[[u8; 4]],
    blend_mode: BlendMode,
    opacity: f32,
) {
    for (x, y, raw) in buffer.iter_nonempty() {
        if x >= canvas.width() || y >= canvas.height() {
            continue;
        }
        let src = resolve_pixel(raw, color_mode, palette);
        if src[3] == 0 {
            continue;
        }
        let dst = canvas.get_pixel(x, y);
        let out = composite_pixel([dst[0], dst[1], dst[2], dst[3]], src, blend_mode, opacity);
        canvas.put_pixel(x, y, image::Rgba(out));
    }
}

/// Resolve a raw PixelBuffer value to RGBA, handling indexed mode.
///
/// **Indexed convention**: bytes `[idx_lo, idx_hi, 0, 255]` encode palette index
/// `idx_lo | (idx_hi << 8)`.  Out-of-range indices → transparent.
pub(crate) fn resolve_pixel(raw: [u8; 4], color_mode: ColorMode, palette: &[[u8; 4]]) -> [u8; 4] {
    match color_mode {
        ColorMode::Rgba => raw,
        ColorMode::Indexed => {
            let idx = (raw[0] as u16) | ((raw[1] as u16) << 8);
            palette.get(idx as usize).copied().unwrap_or([0, 0, 0, 0])
        }
    }
}

/// Composite `src` over `canvas` using Normal blend (src on top).
pub(crate) fn blit_over(canvas: &mut RgbaImage, src: &RgbaImage) {
    for (x, y, sp) in src.enumerate_pixels() {
        if sp[3] == 0 {
            continue;
        }
        let dp = canvas.get_pixel(x, y);
        let out = composite_pixel(
            [dp[0], dp[1], dp[2], dp[3]],
            [sp[0], sp[1], sp[2], sp[3]],
            BlendMode::Normal,
            1.0,
        );
        canvas.put_pixel(x, y, image::Rgba(out));
    }
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use drawkov_model::{Cel, ColorMode, Document, Frame, Layer, Palette, PixelBuffer};
    use uuid::Uuid;

    fn empty_palette() -> Palette {
        Palette {
            id: Uuid::new_v4(),
            name: "p".into(),
            indexed: false,
            colors: vec![],
        }
    }

    fn single_layer_doc(pixel: [u8; 4]) -> Document {
        let fid = Uuid::new_v4();
        let lid = Uuid::new_v4();
        let mut buf = PixelBuffer::new(4, 4);
        buf.set(0, 0, pixel);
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
                blend_mode: BlendMode::Normal,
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
            palette: empty_palette(),
        }
    }

    #[test]
    fn single_layer_rgba_pixel() {
        let doc = single_layer_doc([255, 0, 0, 255]);
        let img = composite_frame(&doc, 0, None);
        assert_eq!(img.get_pixel(0, 0).0, [255, 0, 0, 255]);
        assert_eq!(img.get_pixel(1, 0).0, [0, 0, 0, 0]);
    }

    #[test]
    fn invisible_layer_produces_transparent() {
        let mut d = single_layer_doc([255, 0, 0, 255]);
        d.layers[0].visible = false;
        let img = composite_frame(&d, 0, None);
        assert_eq!(img.get_pixel(0, 0).0, [0, 0, 0, 0]);
    }

    #[test]
    fn out_of_bounds_frame_is_empty() {
        let doc = single_layer_doc([255, 0, 0, 255]);
        let img = composite_frame(&doc, 99, None);
        for px in img.pixels() {
            assert_eq!(px.0, [0, 0, 0, 0]);
        }
    }

    #[test]
    fn group_invisible_hides_child() {
        let gid = Uuid::new_v4();
        let fid = Uuid::new_v4();
        let lid = Uuid::new_v4();
        let mut buf = PixelBuffer::new(4, 4);
        buf.set(0, 0, [255, 0, 0, 255]);
        let d = Document {
            id: Uuid::new_v4(),
            name: "t".into(),
            width: 4,
            height: 4,
            color_mode: ColorMode::Rgba,
            active_frame: 0,
            active_layer: 0,
            layers: vec![
                Layer {
                    id: gid,
                    z_order: 0,
                    name: "G".into(),
                    opacity: 1.0,
                    blend_mode: BlendMode::Normal,
                    visible: false, // group invisible
                    locked: false,
                    group_id: None,
                },
                Layer {
                    id: lid,
                    z_order: 1,
                    name: "C".into(),
                    opacity: 1.0,
                    blend_mode: BlendMode::Normal,
                    visible: true,
                    locked: false,
                    group_id: Some(gid),
                },
            ],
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
            palette: empty_palette(),
        };
        let img = composite_frame(&d, 0, None);
        assert_eq!(
            img.get_pixel(0, 0).0,
            [0, 0, 0, 0],
            "child of invisible group must be hidden"
        );
    }

    #[test]
    fn group_opacity_multiplied() {
        let gid = Uuid::new_v4();
        let fid = Uuid::new_v4();
        let lid = Uuid::new_v4();
        let mut buf = PixelBuffer::new(4, 4);
        buf.set(0, 0, [255, 0, 0, 255]); // solid red
        let d = Document {
            id: Uuid::new_v4(),
            name: "t".into(),
            width: 4,
            height: 4,
            color_mode: ColorMode::Rgba,
            active_frame: 0,
            active_layer: 0,
            layers: vec![
                Layer {
                    id: gid,
                    z_order: 0,
                    name: "G".into(),
                    opacity: 0.5,
                    blend_mode: BlendMode::Normal,
                    visible: true,
                    locked: false,
                    group_id: None,
                },
                Layer {
                    id: lid,
                    z_order: 1,
                    name: "C".into(),
                    opacity: 1.0,
                    blend_mode: BlendMode::Normal,
                    visible: true,
                    locked: false,
                    group_id: Some(gid),
                },
            ],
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
            palette: empty_palette(),
        };
        let img = composite_frame(&d, 0, None);
        // effective_opacity = child(1.0) × group(0.5) = 0.5 → alpha ≈ 128
        let px = img.get_pixel(0, 0).0;
        assert!((px[3] as i32 - 128).abs() <= 1, "alpha={}", px[3]);
        assert_eq!(px[0], 255); // red channel preserved
    }

    #[test]
    fn two_layer_z_order() {
        // Layer z=1 (red) should draw on top of z=0 (blue)
        let fid = Uuid::new_v4();
        let lid0 = Uuid::new_v4();
        let lid1 = Uuid::new_v4();
        let mut buf0 = PixelBuffer::new(4, 4);
        let mut buf1 = PixelBuffer::new(4, 4);
        buf0.set(0, 0, [0, 0, 255, 255]); // blue, z=0
        buf1.set(0, 0, [255, 0, 0, 255]); // red,  z=1 (top)
        let d = Document {
            id: Uuid::new_v4(),
            name: "t".into(),
            width: 4,
            height: 4,
            color_mode: ColorMode::Rgba,
            active_frame: 0,
            active_layer: 0,
            layers: vec![
                Layer {
                    id: lid0,
                    z_order: 0,
                    name: "B".into(),
                    opacity: 1.0,
                    blend_mode: BlendMode::Normal,
                    visible: true,
                    locked: false,
                    group_id: None,
                },
                Layer {
                    id: lid1,
                    z_order: 1,
                    name: "R".into(),
                    opacity: 1.0,
                    blend_mode: BlendMode::Normal,
                    visible: true,
                    locked: false,
                    group_id: None,
                },
            ],
            frames: vec![Frame {
                id: fid,
                index: 0,
                duration_ms: 100,
            }],
            tags: vec![],
            cels: vec![
                Cel {
                    id: Uuid::new_v4(),
                    frame_id: fid,
                    layer_id: lid0,
                    linked_cel_id: None,
                    buffer: buf0,
                },
                Cel {
                    id: Uuid::new_v4(),
                    frame_id: fid,
                    layer_id: lid1,
                    linked_cel_id: None,
                    buffer: buf1,
                },
            ],
            palette: empty_palette(),
        };
        let img = composite_frame(&d, 0, None);
        assert_eq!(
            img.get_pixel(0, 0).0,
            [255, 0, 0, 255],
            "top layer (red) should win"
        );
    }

    #[test]
    fn indexed_pixel_resolves_palette() {
        let raw_indexed = [1u8, 0, 0, 255]; // index 1
        let palette = vec![[0u8, 0, 0, 0], [200, 100, 50, 255]];
        let out = resolve_pixel(raw_indexed, ColorMode::Indexed, &palette);
        assert_eq!(out, [200, 100, 50, 255]);
    }

    #[test]
    fn indexed_pixel_out_of_range_is_transparent() {
        let raw = [5u8, 0, 0, 255]; // index 5 with only 3 palette entries
        let palette = vec![[1u8, 2, 3, 255], [4, 5, 6, 255], [7, 8, 9, 255]];
        let out = resolve_pixel(raw, ColorMode::Indexed, &palette);
        assert_eq!(out, [0, 0, 0, 0]);
    }

    #[test]
    fn linked_cel_followed() {
        // cel_a links to cel_b; compositor should use cel_b's buffer
        let fid = Uuid::new_v4();
        let lid = Uuid::new_v4();
        let cel_b_id = Uuid::new_v4();
        let mut buf_b = PixelBuffer::new(4, 4);
        buf_b.set(1, 1, [0, 255, 0, 255]); // green at (1,1)
        let cel_b = Cel {
            id: cel_b_id,
            frame_id: fid,
            layer_id: lid,
            linked_cel_id: None,
            buffer: buf_b,
        };
        let cel_a = Cel {
            id: Uuid::new_v4(),
            frame_id: fid,
            layer_id: lid,
            linked_cel_id: Some(cel_b_id),
            buffer: PixelBuffer::new(4, 4),
        };
        let cel_by_id: HashMap<Uuid, &Cel> = [(cel_b.id, &cel_b)].into();
        let buf = resolve_buffer(&cel_a, &cel_by_id);
        assert_eq!(buf.get(1, 1), Some([0u8, 255, 0, 255]));
    }
}
