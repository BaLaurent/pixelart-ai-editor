//! Aseprite (`.aseprite`) reader using the `asefile` crate.
//!
//! Decodes layers (0x2004), per-layer cels including linked cels (0x2005),
//! frame durations, tags (0x2018), and palette (0x2019) into a [`Document`].
//!
//! # Limitations
//! - `asefile` resolves linked cels before returning pixel data, so
//!   `linked_cel_id` is always `None` in the returned `Document`.  The pixel
//!   *content* is identical to what the linked cel would have produced; only
//!   the link-metadata is lost on read-back.
//! - Color mode is always `ColorMode::Rgba` in the returned `Document` because
//!   `asefile` returns RGBA images regardless of source bit depth.  Indexed
//!   files read correctly (palette resolved to RGBA), but the returned
//!   `Document` is in RGBA mode.

use std::io::Read;

use drawkov_model::{
    BlendMode, Cel, ColorMode, Document, Frame, FrameTag, Layer, Palette, PixelBuffer, TagDirection,
};
use uuid::Uuid;

use crate::error::InteropError;
// `rgba_image_to_buffer` is NOT used here because asefile 0.3 depends on
// image 0.24.x while we depend on image 0.25.x; their `RgbaImage` types are
// incompatible across the semver boundary.  We use `as_raw()` (an inherent
// method on `ImageBuffer`) instead, which returns `&Vec<u8>` and works with
// any version.

// ─── Public API ────────────────────────────────────────────────────────────

/// Parse an Aseprite file from `r` and return a [`Document`].
///
/// Only `Read` is required (no `Seek`).
pub fn read_aseprite<R: Read>(r: R) -> Result<Document, InteropError> {
    let ase = asefile::AsepriteFile::read(r)?;

    let canvas_w = ase.width() as u32;
    let canvas_h = ase.height() as u32;
    let num_frames = ase.num_frames();
    let num_layers = ase.num_layers();

    // ── Layers ────────────────────────────────────────────────────────────
    // Aseprite layer index 0 = bottom layer; z_order mirrors the index.
    let mut layers: Vec<Layer> = Vec::with_capacity(num_layers as usize);
    for li in 0..num_layers {
        let ld = ase.layer(li);
        layers.push(Layer {
            id: Uuid::new_v4(),
            z_order: li as i32,
            name: ld.name().to_owned(),
            opacity: ld.opacity() as f32 / 255.0,
            blend_mode: map_blend(ld.blend_mode()),
            visible: ld.is_visible(),
            locked: false,
            group_id: None,
        });
    }

    // ── Frames ────────────────────────────────────────────────────────────
    let mut frames: Vec<Frame> = Vec::with_capacity(num_frames as usize);
    for fi in 0..num_frames {
        frames.push(Frame {
            id: Uuid::new_v4(),
            index: fi as usize,
            duration_ms: ase.frame(fi).duration(),
        });
    }

    // ── Cels ──────────────────────────────────────────────────────────────
    // `frame(fi).layer(li).image()` returns the single-layer RGBA image
    // (calls `layer_image` internally, resolving linked cels automatically).
    // We read pixels via `as_raw()` to avoid the image 0.24 ↔ 0.25 mismatch.
    let mut cels: Vec<Cel> = Vec::with_capacity((num_frames * num_layers) as usize);
    for fi in 0..num_frames {
        for li in 0..num_layers {
            let img = ase.frame(fi).layer(li).image();
            let raw = img.as_raw(); // &Vec<u8>, row-major RGBA
            let buffer = asefile_raw_to_buffer(raw, canvas_w, canvas_h);
            cels.push(Cel {
                id: Uuid::new_v4(),
                frame_id: frames[fi as usize].id,
                layer_id: layers[li as usize].id,
                linked_cel_id: None,
                buffer,
            });
        }
    }

    // ── Tags ──────────────────────────────────────────────────────────────
    let tags: Vec<FrameTag> = (0..ase.num_tags())
        .map(|tid| {
            let t = ase.tag(tid);
            FrameTag {
                id: Uuid::new_v4(),
                name: t.name().to_owned(),
                from_frame: t.from_frame() as usize,
                to_frame: t.to_frame() as usize,
                direction: map_dir(t.animation_direction()),
            }
        })
        .collect();

    // ── Palette ───────────────────────────────────────────────────────────
    let palette = if let Some(pal) = ase.palette() {
        let colors: Vec<[u8; 4]> = (0..pal.num_colors())
            .map(|i| pal.color(i).map_or([0, 0, 0, 255], |e| e.raw_rgba8()))
            .collect();
        Palette {
            id: Uuid::new_v4(),
            name: String::new(),
            indexed: false,
            colors,
        }
    } else {
        Palette {
            id: Uuid::new_v4(),
            name: String::new(),
            indexed: false,
            colors: vec![],
        }
    };

    Ok(Document {
        id: Uuid::new_v4(),
        name: String::new(),
        width: canvas_w,
        height: canvas_h,
        color_mode: ColorMode::Rgba,
        active_frame: 0,
        active_layer: 0,
        layers,
        frames,
        tags,
        cels,
        palette,
    })
}

// ─── Mapping helpers ───────────────────────────────────────────────────────

fn map_blend(bm: asefile::BlendMode) -> BlendMode {
    use asefile::BlendMode as A;
    match bm {
        A::Normal => BlendMode::Normal,
        A::Multiply => BlendMode::Multiply,
        A::Screen => BlendMode::Screen,
        A::Overlay => BlendMode::Overlay,
        A::Darken => BlendMode::Darken,
        A::Lighten => BlendMode::Lighten,
        A::Addition => BlendMode::Add,
        A::Subtract => BlendMode::Subtract,
        _ => BlendMode::Normal,
    }
}

fn map_dir(dir: asefile::AnimationDirection) -> TagDirection {
    use asefile::AnimationDirection as D;
    match dir {
        D::Forward => TagDirection::Forward,
        D::Reverse => TagDirection::Reverse,
        D::PingPong => TagDirection::PingPong,
    }
}

/// Build a [`PixelBuffer`] from a raw row-major RGBA byte slice returned by
/// `asefile`'s `ImageBuffer::as_raw()`.
///
/// This avoids depending on any specific version of the `image` crate and is
/// safe across the 0.24 ↔ 0.25 semver boundary.
fn asefile_raw_to_buffer(raw: &[u8], w: u32, h: u32) -> PixelBuffer {
    let mut buf = PixelBuffer::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let off = ((y * w + x) * 4) as usize;
            if off + 3 >= raw.len() {
                break;
            }
            let rgba = [raw[off], raw[off + 1], raw[off + 2], raw[off + 3]];
            if rgba[3] > 0 {
                buf.set(x, y, rgba);
            }
        }
    }
    buf
}
