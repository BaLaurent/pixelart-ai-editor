//! Hand-rolled Aseprite (`.aseprite`) binary encoder.
//!
//! # Supported chunks
//!
//! | Chunk   | Name             | Written in        |
//! |---------|------------------|-------------------|
//! | 0x2004  | Layer            | Frame 0 only      |
//! | 0x2005  | Cel (type 2)     | Every frame       |
//! | 0x2005  | Linked cel (t.1) | Every frame       |
//! | 0x2018  | Frame tags       | Frame 0 (if any)  |
//! | 0x2019  | Palette (new)    | Frame 0 (if any)  |
//!
//! # Not supported (deferred to P5 real-app verification)
//! - Tilemap layers (0x2005 type 3)
//! - Old palette chunk (0x0011)
//! - External files chunk (0x2020)
//! - Slice / user-data chunks
//!
//! # Color-mode mapping
//! | drawkov ColorMode | Aseprite color depth |
//! |-------------------|----------------------|
//! | Rgba              | 32 bpp               |
//! | Indexed           | 8 bpp (1 byte/pixel) |
//!
//! # Indexed-mode note
//! Our PixelBuffer encodes indexed pixels as `[idx_lo, idx_hi, 0, 255]` with a
//! maximum of 65 535 palette entries.  Aseprite 8-bpp uses 1 byte/pixel
//! (indices 0–255).  Index values > 255 are truncated to `idx_lo`, preserving
//! the low byte.  Transparent pixels (`[0,0,0,0]`) map to palette index 0
//! (the Aseprite transparent-colour index stored in the header at offset 28).
//!
//! # Linked cels
//! A linked cel in our model (`linked_cel_id = Some(id)`) is emitted as an
//! Aseprite type-1 (linked) cel chunk **if and only if** the source cel is on
//! the same layer.  Cross-layer links are resolved to pixel data and emitted as
//! type-2 (compressed) cels.

use std::collections::HashMap;
use std::io::Write;

use drawkov_model::{BlendMode, Cel, ColorMode, Document, FrameTag, Layer, TagDirection};
use flate2::{write::ZlibEncoder, Compression};
use uuid::Uuid;

use crate::error::InteropError;
use crate::pixel_utils::buffer_to_raw_bytes;

// ─── Public API ────────────────────────────────────────────────────────────

/// Write `doc` as a binary Aseprite file to `w`.
pub fn write_aseprite<W: Write>(doc: &Document, mut w: W) -> Result<(), InteropError> {
    let color_depth: u16 = match doc.color_mode {
        ColorMode::Rgba => 32,
        ColorMode::Indexed => 8,
    };

    // Layers sorted ascending by z_order (index 0 = bottom layer in Aseprite).
    let layers_sorted = sorted_layers_asc(doc);

    // Fast lookup: layer UUID → aseprite layer index.
    let layer_idx_map: HashMap<Uuid, u16> = layers_sorted
        .iter()
        .enumerate()
        .map(|(i, l)| (l.id, i as u16))
        .collect();

    // Fast lookup: cel UUID → &Cel.
    let cel_by_id: HashMap<Uuid, &Cel> = doc.cels.iter().map(|c| (c.id, c)).collect();

    // Lookup: (frame_index, layer_id) → &Cel.
    let mut cel_map: HashMap<(usize, Uuid), &Cel> = HashMap::new();
    for cel in &doc.cels {
        if let Some(fi) = doc.frames.iter().position(|f| f.id == cel.frame_id) {
            cel_map.insert((fi, cel.layer_id), cel);
        }
    }

    // --- Build all frame byte blobs ---
    let mut frame_blobs: Vec<Vec<u8>> = Vec::with_capacity(doc.frames.len());

    // Frames sorted by index.
    let mut frames_sorted = doc.frames.clone();
    frames_sorted.sort_by_key(|f| f.index);

    for frame in &frames_sorted {
        let fi = frame.index;
        let mut chunks: Vec<Vec<u8>> = Vec::new();

        // Frame 0 carries all structural chunks.
        if fi == 0 {
            for layer in &layers_sorted {
                chunks.push(layer_chunk(layer));
            }
            if !doc.tags.is_empty() {
                chunks.push(tags_chunk(&doc.tags));
            }
            if !doc.palette.colors.is_empty() {
                chunks.push(palette_chunk(&doc.palette.colors));
            }
        }

        // Cel chunks — one per layer.
        for layer in &layers_sorted {
            let li = layer_idx_map[&layer.id];

            let pixels_size = pixel_data_len(doc.width, doc.height, doc.color_mode);

            if let Some(cel) = cel_map.get(&(fi, layer.id)) {
                if let Some(linked_id) = cel.linked_cel_id {
                    // Locate the source cel.
                    if let Some(src) = cel_by_id.get(&linked_id) {
                        if src.layer_id == layer.id {
                            // Same layer → Aseprite linked cel (type 1), but only
                            // when the source frame still exists. A missing source
                            // frame would otherwise silently point the link at the
                            // wrong frame (index 0); embed the resolved pixels
                            // instead so the export stays faithful.
                            match doc.frames.iter().position(|f| f.id == src.frame_id) {
                                Some(src_fi) => chunks.push(linked_cel_chunk(li, src_fi as u16)),
                                None => {
                                    let raw = buffer_to_raw_bytes(&src.buffer, doc.color_mode);
                                    chunks.push(compressed_cel_chunk(
                                        li,
                                        doc.width,
                                        doc.height,
                                        &raw,
                                    )?);
                                }
                            }
                        } else {
                            // Cross-layer link → resolve pixels.
                            let raw = buffer_to_raw_bytes(&src.buffer, doc.color_mode);
                            chunks.push(compressed_cel_chunk(li, doc.width, doc.height, &raw)?);
                        }
                    } else {
                        // Dangling link → empty cel.
                        chunks.push(compressed_cel_chunk(
                            li,
                            doc.width,
                            doc.height,
                            &vec![0u8; pixels_size],
                        )?);
                    }
                } else {
                    // Regular cel.
                    let raw = buffer_to_raw_bytes(&cel.buffer, doc.color_mode);
                    chunks.push(compressed_cel_chunk(li, doc.width, doc.height, &raw)?);
                }
            } else {
                // No cel for this (frame, layer) → transparent.
                chunks.push(compressed_cel_chunk(
                    li,
                    doc.width,
                    doc.height,
                    &vec![0u8; pixels_size],
                )?);
            }
        }

        frame_blobs.push(frame_bytes(&chunks, frame.duration_ms));
    }

    // --- Header ---
    let total_file_size: u32 = 128 + frame_blobs.iter().map(|b| b.len() as u32).sum::<u32>();
    let num_frames = frames_sorted.len() as u16;
    let pal_size = doc.palette.colors.len() as u16;

    let mut hdr = [0u8; 128];
    write_u32(&mut hdr[0..], total_file_size);
    write_u16(&mut hdr[4..], 0xA5E0); // magic
    write_u16(&mut hdr[6..], num_frames);
    write_u16(&mut hdr[8..], doc.width as u16);
    write_u16(&mut hdr[10..], doc.height as u16);
    write_u16(&mut hdr[12..], color_depth);
    write_u32(&mut hdr[14..], 1); // flags: opacity valid
    write_u16(&mut hdr[18..], 100); // speed (deprecated)
                                    // [20..28] zeroed
    hdr[28] = 0; // transparent colour index
                 // [29..32] ignore
    write_u16(&mut hdr[32..], pal_size);
    hdr[34] = 1; // pixel width ratio
    hdr[35] = 1; // pixel height ratio
                 // [36..128] zeroed (grid fields + reserved)

    w.write_all(&hdr)?;
    for blob in &frame_blobs {
        w.write_all(blob)?;
    }
    Ok(())
}

// ─── Frame/chunk builders ──────────────────────────────────────────────────

fn frame_bytes(chunks: &[Vec<u8>], duration_ms: u32) -> Vec<u8> {
    let body: Vec<u8> = chunks.iter().flat_map(|c| c.iter().copied()).collect();
    let size = (16 + body.len()) as u32;
    let count = chunks.len() as u32;

    let mut f = Vec::with_capacity(size as usize);
    write32(&mut f, size);
    write16(&mut f, 0xF1FA); // frame magic
    write16(&mut f, 0xFFFF); // old chunk count: use new count field
    write16(&mut f, duration_ms.min(u16::MAX as u32) as u16);
    f.extend_from_slice(&[0u8; 2]); // reserved
    write32(&mut f, count);
    f.extend_from_slice(&body);
    f
}

fn chunk(chunk_type: u16, data: &[u8]) -> Vec<u8> {
    let size = (6 + data.len()) as u32;
    let mut c = Vec::with_capacity(size as usize);
    write32(&mut c, size);
    write16(&mut c, chunk_type);
    c.extend_from_slice(data);
    c
}

// ─── Layer chunk (0x2004) ─────────────────────────────────────────────────

fn layer_chunk(layer: &Layer) -> Vec<u8> {
    let mut d = Vec::new();
    // Flags: bit 0 = visible, bit 1 = editable (not locked).
    let flags: u16 = if layer.visible { 1 } else { 0 } | if !layer.locked { 2 } else { 0 };
    write16v(&mut d, flags);
    write16v(&mut d, 0); // type: Normal
    write16v(&mut d, 0); // child level (flat)
    write16v(&mut d, 0); // default width
    write16v(&mut d, 0); // default height
    write16v(&mut d, blend_mode_to_ase(layer.blend_mode));
    let opacity = (layer.opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    d.push(opacity);
    d.extend_from_slice(&[0u8; 3]); // reserved
    ase_string(&mut d, &layer.name);
    chunk(0x2004, &d)
}

// ─── Compressed cel chunk (0x2005 type 2) ────────────────────────────────

fn compressed_cel_chunk(
    layer_idx: u16,
    w: u32,
    h: u32,
    raw_pixels: &[u8],
) -> Result<Vec<u8>, InteropError> {
    let compressed = compress_zlib(raw_pixels)?;

    let mut d = Vec::new();
    write16v(&mut d, layer_idx);
    write_i16v(&mut d, 0i16); // x
    write_i16v(&mut d, 0i16); // y
    d.push(255u8); // opacity
    write16v(&mut d, 2); // cel type: compressed
    write_i16v(&mut d, 0i16); // z-index
    d.extend_from_slice(&[0u8; 5]); // reserved
    write16v(&mut d, w as u16);
    write16v(&mut d, h as u16);
    d.extend_from_slice(&compressed);
    Ok(chunk(0x2005, &d))
}

// ─── Linked cel chunk (0x2005 type 1) ────────────────────────────────────

fn linked_cel_chunk(layer_idx: u16, linked_frame: u16) -> Vec<u8> {
    let mut d = Vec::new();
    write16v(&mut d, layer_idx);
    write_i16v(&mut d, 0i16); // x
    write_i16v(&mut d, 0i16); // y
    d.push(255u8); // opacity
    write16v(&mut d, 1); // cel type: linked
    write_i16v(&mut d, 0i16); // z-index
    d.extend_from_slice(&[0u8; 5]); // reserved
    write16v(&mut d, linked_frame);
    chunk(0x2005, &d)
}

// ─── Tags chunk (0x2018) ─────────────────────────────────────────────────

fn tags_chunk(tags: &[FrameTag]) -> Vec<u8> {
    let mut d = Vec::new();
    write16v(&mut d, tags.len() as u16);
    d.extend_from_slice(&[0u8; 8]); // reserved

    for tag in tags {
        write16v(&mut d, tag.from_frame.min(u16::MAX as usize) as u16);
        write16v(&mut d, tag.to_frame.min(u16::MAX as usize) as u16);
        d.push(tag_dir_to_ase(tag.direction));
        write16v(&mut d, 0u16); // repeat: loop forever
        d.extend_from_slice(&[0u8; 6]); // reserved
        d.extend_from_slice(&[0u8; 3]); // deprecated RGB colour
        d.push(0u8); // deprecated extra byte
        ase_string(&mut d, &tag.name);
    }
    chunk(0x2018, &d)
}

// ─── New palette chunk (0x2019) ──────────────────────────────────────────

fn palette_chunk(colors: &[[u8; 4]]) -> Vec<u8> {
    let n = colors.len() as u32;
    let mut d = Vec::new();
    write32v(&mut d, n); // palette size
    write32v(&mut d, 0); // first colour index
    write32v(&mut d, n.saturating_sub(1)); // last colour index
    d.extend_from_slice(&[0u8; 8]); // reserved
    for &[r, g, b, a] in colors {
        write16v(&mut d, 0u16); // flags: no name
        d.extend_from_slice(&[r, g, b, a]);
    }
    chunk(0x2019, &d)
}

// ─── Compression ──────────────────────────────────────────────────────────

fn compress_zlib(data: &[u8]) -> Result<Vec<u8>, InteropError> {
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    enc.write_all(data)?;
    enc.finish().map_err(InteropError::Io)
}

// ─── Blend mode / tag direction mappings ─────────────────────────────────

pub(super) fn blend_mode_to_ase(bm: BlendMode) -> u16 {
    match bm {
        BlendMode::Normal => 0,
        BlendMode::Multiply => 1,
        BlendMode::Screen => 2,
        BlendMode::Overlay => 3,
        BlendMode::Darken => 4,
        BlendMode::Lighten => 5,
        BlendMode::Add => 16,      // ADDITION in Aseprite spec
        BlendMode::Subtract => 17, // SUBTRACT in Aseprite spec
    }
}

fn tag_dir_to_ase(dir: TagDirection) -> u8 {
    match dir {
        TagDirection::Forward => 0,
        TagDirection::Reverse => 1,
        TagDirection::PingPong => 2,
    }
}

// ─── Misc helpers ─────────────────────────────────────────────────────────

/// Layers sorted ascending by z_order (bottom layer first, matching Aseprite indices).
fn sorted_layers_asc(doc: &Document) -> Vec<&Layer> {
    let mut ls: Vec<&Layer> = doc.layers.iter().collect();
    ls.sort_by_key(|l| l.z_order);
    ls
}

/// Number of raw pixel bytes for a full-canvas cel.
fn pixel_data_len(w: u32, h: u32, color_mode: ColorMode) -> usize {
    let bpp: usize = match color_mode {
        ColorMode::Rgba => 4,
        ColorMode::Indexed => 1,
    };
    (w as usize) * (h as usize) * bpp
}

/// Aseprite STRING: u16 length + UTF-8 bytes.
fn ase_string(out: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    write16v(out, bytes.len() as u16);
    out.extend_from_slice(bytes);
}

// ─── Byte-writing primitives (little-endian) ──────────────────────────────

/// Write into a fixed-length header slice at a given offset.
fn write_u32(buf: &mut [u8], v: u32) {
    buf[..4].copy_from_slice(&v.to_le_bytes());
}
fn write_u16(buf: &mut [u8], v: u16) {
    buf[..2].copy_from_slice(&v.to_le_bytes());
}

/// Append little-endian u16/u32/i16 to a Vec.
fn write16(v: &mut Vec<u8>, n: u16) {
    v.extend_from_slice(&n.to_le_bytes());
}
fn write32(v: &mut Vec<u8>, n: u32) {
    v.extend_from_slice(&n.to_le_bytes());
}
fn write16v(v: &mut Vec<u8>, n: u16) {
    v.extend_from_slice(&n.to_le_bytes());
}
fn write32v(v: &mut Vec<u8>, n: u32) {
    v.extend_from_slice(&n.to_le_bytes());
}
fn write_i16v(v: &mut Vec<u8>, n: i16) {
    v.extend_from_slice(&n.to_le_bytes());
}
