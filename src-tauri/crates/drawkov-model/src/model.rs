//! Plain data model: `Document`, `Layer`, `Frame`, `FrameTag`, `Cel`, `Palette`, `PixelBuffer`.
//!
//! **The live `Document` instance is owned solely by the core applier.**
//! Mutation methods exist here for the applier's use; external crates receive
//! read-only DTOs via the `DocRead` trait and must never hold `&mut Document`.
//!
//! `PixelBuffer` uses sparse copy-on-write tile storage: allocating a fresh buffer
//! for even a 4096×4096 canvas costs a single empty `HashMap` until the first pixel
//! is written.

use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::ids::{BlendMode, ColorMode, TagDirection};

// ─── PixelBuffer ───────────────────────────────────────────────────────────

/// Side length (in pixels) of each square tile.
const TILE: u32 = 16;
/// Number of pixels in one tile.
const TILE_AREA: usize = (TILE as usize) * (TILE as usize);
/// Byte count for one tile (RGBA).
const TILE_BYTES: usize = TILE_AREA * 4;

type TileData = [u8; TILE_BYTES];

/// Serde intermediate for `PixelBuffer`.
///
/// Stores only non-transparent pixels so an empty 4096×4096 buffer serialises
/// as `{ "width": 4096, "height": 4096, "pixels": [] }`.
#[derive(Serialize, Deserialize)]
struct PixelBufferSerde {
    width: u32,
    height: u32,
    /// Each entry is `(x, y, [r, g, b, a])`.
    pixels: Vec<(u32, u32, [u8; 4])>,
}

/// Sparse, copy-on-write pixel storage.
///
/// Internally the canvas is divided into `TILE×TILE` (16×16) tiles stored in a
/// `HashMap`. A tile is only allocated when the first pixel within it is written.
/// Cloning is cheap because tile data is wrapped in `Arc`; `set` uses
/// `Arc::make_mut` to copy-on-write only the tile that changes.
///
/// **Owned solely by the core applier at runtime.** External crates read pixels
/// through `DocRead::get_pixels`.
#[derive(Debug, Clone)]
pub struct PixelBuffer {
    width: u32,
    height: u32,
    tiles: HashMap<(u32, u32), Arc<TileData>>,
}

impl Serialize for PixelBuffer {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        PixelBufferSerde {
            width: self.width,
            height: self.height,
            pixels: self.iter_nonempty().collect(),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for PixelBuffer {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let repr = PixelBufferSerde::deserialize(deserializer)?;
        let mut buf = PixelBuffer::new(repr.width, repr.height);
        for (x, y, rgba) in repr.pixels {
            buf.set(x, y, rgba);
        }
        Ok(buf)
    }
}

/// Encode a palette index into the 4-byte cell used by [`ColorMode::Indexed`].
///
/// Layout: `[idx_lo, idx_hi, 0, 255]` — little-endian `u16` in bytes 0..2, byte 2
/// always 0, byte 3 = 255 marking a written cell. This is the **single source of
/// truth** for the indexed-pixel byte convention; `drawkov-core`,
/// `drawkov-render`, and `drawkov-format-interop` encode/decode through here so
/// the layout can never drift between writer and readers.
#[inline]
pub fn encode_index(index: u16) -> [u8; 4] {
    [(index & 0xFF) as u8, (index >> 8) as u8, 0, 255]
}

/// Decode the palette index from a [`ColorMode::Indexed`] cell.
///
/// Inverse of [`encode_index`] over the low two bytes; the written marker
/// (byte 3) is ignored. An empty/transparent cell (`[0, 0, 0, 0]`) decodes to
/// `0`; callers needing to tell "index 0" from "transparent" must check byte 3
/// (or alpha) first.
#[inline]
pub fn decode_index(raw: [u8; 4]) -> u16 {
    (raw[0] as u16) | ((raw[1] as u16) << 8)
}

impl PixelBuffer {
    /// Create an empty buffer. No tile memory is allocated until the first `set`.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            tiles: HashMap::new(),
        }
    }

    /// Canvas dimensions in pixels.
    pub fn dims(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Read the RGBA value at `(x, y)`.
    ///
    /// Returns `None` if the tile has never been touched or the pixel is fully
    /// transparent (`[0, 0, 0, 0]`). Caller should treat `None` as transparent.
    pub fn get(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        let tx = x / TILE;
        let ty = y / TILE;
        let tile = self.tiles.get(&(tx, ty))?;
        let off = tile_offset(x % TILE, y % TILE);
        let rgba = [tile[off], tile[off + 1], tile[off + 2], tile[off + 3]];
        if rgba == [0u8, 0, 0, 0] {
            None
        } else {
            Some(rgba)
        }
    }

    /// Write `rgba` at `(x, y)`.
    ///
    /// Allocates the tile on first write. If the Arc is shared (e.g. after a
    /// clone), the tile is copy-on-written before mutation.
    pub fn set(&mut self, x: u32, y: u32, rgba: [u8; 4]) {
        let tx = x / TILE;
        let ty = y / TILE;
        let off = tile_offset(x % TILE, y % TILE);
        let tile = self
            .tiles
            .entry((tx, ty))
            .or_insert_with(|| Arc::new([0u8; TILE_BYTES]));
        let data: &mut TileData = Arc::make_mut(tile);
        data[off] = rgba[0];
        data[off + 1] = rgba[1];
        data[off + 2] = rgba[2];
        data[off + 3] = rgba[3];
    }

    /// Iterate over every non-transparent pixel: `(x, y, [r, g, b, a])`.
    ///
    /// Pixels with `a == 0` are skipped (treated as empty/erased).
    pub fn iter_nonempty(&self) -> impl Iterator<Item = (u32, u32, [u8; 4])> + '_ {
        self.tiles.iter().flat_map(|(&(tx, ty), tile)| {
            let tile = Arc::clone(tile);
            (0..TILE_AREA).filter_map(move |i| {
                let lx = (i % TILE as usize) as u32;
                let ly = (i / TILE as usize) as u32;
                let off = i * 4;
                let rgba = [tile[off], tile[off + 1], tile[off + 2], tile[off + 3]];
                if rgba == [0u8, 0, 0, 0] {
                    None
                } else {
                    Some((tx * TILE + lx, ty * TILE + ly, rgba))
                }
            })
        })
    }

    /// Clone the rectangle `(x, y) .. (x+w, y+h)` into a new `PixelBuffer` of
    /// dimensions `(w, h)`.  Only non-transparent pixels are copied, so the
    /// result is as sparse as the source.
    pub fn clone_region(&self, x: u32, y: u32, w: u32, h: u32) -> PixelBuffer {
        let mut out = PixelBuffer::new(w, h);
        if w == 0 || h == 0 {
            return out;
        }
        let x_end = (x + w).min(self.width);
        let y_end = (y + h).min(self.height);
        if x >= self.width || y >= self.height {
            return out;
        }
        // Only visit tiles that overlap the requested region.
        let tx_min = x / TILE;
        let ty_min = y / TILE;
        let tx_max = (x_end.saturating_sub(1)) / TILE;
        let ty_max = (y_end.saturating_sub(1)) / TILE;

        for ty_coord in ty_min..=ty_max {
            for tx in tx_min..=tx_max {
                if let Some(tile) = self.tiles.get(&(tx, ty_coord)) {
                    for li in 0..TILE_AREA {
                        let lx = (li % TILE as usize) as u32;
                        let ly = (li / TILE as usize) as u32;
                        let px = tx * TILE + lx;
                        let py = ty_coord * TILE + ly;
                        if px < x || px >= x_end || py < y || py >= y_end {
                            continue;
                        }
                        let off = li * 4;
                        let rgba = [tile[off], tile[off + 1], tile[off + 2], tile[off + 3]];
                        if rgba != [0u8, 0, 0, 0] {
                            out.set(px - x, py - y, rgba);
                        }
                    }
                }
            }
        }
        out
    }
}

#[inline(always)]
fn tile_offset(lx: u32, ly: u32) -> usize {
    (ly as usize * TILE as usize + lx as usize) * 4
}

// ─── Palette ───────────────────────────────────────────────────────────────

/// A named colour palette.
///
/// `colors` is a list of RGBA quads.  When `indexed == true` the document
/// addresses pixels by index into this list; when `false` the palette is
/// advisory (quick-pick swatches).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Palette {
    pub id: Uuid,
    pub name: String,
    /// If true, pixel data is stored as palette indices rather than full RGBA.
    pub indexed: bool,
    /// RGBA colour entries; position = palette index.
    pub colors: Vec<[u8; 4]>,
}

// ─── Layer ─────────────────────────────────────────────────────────────────

/// A compositing layer within a document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub id: Uuid,
    /// Stacking order; higher z_order renders on top.
    pub z_order: i32,
    pub name: String,
    /// Opacity in \[0.0, 1.0\].
    pub opacity: f32,
    pub blend_mode: BlendMode,
    pub visible: bool,
    /// Locked layers reject mutations.
    pub locked: bool,
    /// Non-None for layers that belong to a group layer.
    pub group_id: Option<Uuid>,
}

// ─── Frame ─────────────────────────────────────────────────────────────────

/// One animation frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub id: Uuid,
    /// Zero-based position in the timeline.
    pub index: usize,
    /// Display duration in milliseconds.
    pub duration_ms: u32,
}

// ─── FrameTag ──────────────────────────────────────────────────────────────

/// An animation range with a name and playback direction (Aseprite-style tag).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameTag {
    pub id: Uuid,
    pub name: String,
    /// Inclusive start frame index.
    pub from_frame: usize,
    /// Inclusive end frame index.
    pub to_frame: usize,
    pub direction: TagDirection,
}

// ─── Cel ───────────────────────────────────────────────────────────────────

/// Pixel content for one `(frame, layer)` intersection.
///
/// When `linked_cel_id` is `Some`, this cel shares pixel data with another cel;
/// the `buffer` field is empty and the core applier follows the link.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cel {
    pub id: Uuid,
    pub frame_id: Uuid,
    pub layer_id: Uuid,
    /// If set, this cel is a linked alias; pixel reads follow `linked_cel_id`.
    pub linked_cel_id: Option<Uuid>,
    pub buffer: PixelBuffer,
}

// ─── Document ──────────────────────────────────────────────────────────────

/// The complete in-memory document state.
///
/// **The live instance is owned solely by the core applier.**
/// All external reads go through `DocRead`; no external crate ever receives
/// `&mut Document` or a pointer to the live instance.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Document {
    pub id: Uuid,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub color_mode: ColorMode,
    /// Index into `frames` of the currently active frame.
    pub active_frame: usize,
    /// Index into `layers` of the currently active layer.
    pub active_layer: usize,
    pub layers: Vec<Layer>,
    pub frames: Vec<Frame>,
    pub tags: Vec<FrameTag>,
    pub cels: Vec<Cel>,
    pub palette: Palette,
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    // ── PixelBuffer ───────────────────────────────────────────────────────

    #[test]
    fn pixelbuffer_empty_is_cheap() {
        let buf = PixelBuffer::new(4096, 4096);
        // No tile allocations until first write.
        assert_eq!(buf.tiles.len(), 0);
        let pixels: Vec<_> = buf.iter_nonempty().collect();
        assert!(pixels.is_empty());
    }

    #[test]
    fn pixelbuffer_set_get_round_trip() {
        let mut buf = PixelBuffer::new(64, 64);
        assert_eq!(buf.get(5, 7), None);
        buf.set(5, 7, [255, 0, 0, 255]);
        assert_eq!(buf.get(5, 7), Some([255, 0, 0, 255]));
        // Adjacent pixel in same tile should still be None.
        assert_eq!(buf.get(5, 8), None);
    }

    #[test]
    fn pixelbuffer_fully_transparent_is_none() {
        let mut buf = PixelBuffer::new(32, 32);
        buf.set(1, 1, [0, 0, 0, 0]); // explicit transparent (erase)
        assert_eq!(buf.get(1, 1), None);
    }

    #[test]
    fn pixelbuffer_iter_nonempty_counts() {
        let mut buf = PixelBuffer::new(32, 32);
        buf.set(0, 0, [1, 2, 3, 4]);
        buf.set(1, 0, [5, 6, 7, 8]);
        buf.set(0, 0, [0, 0, 0, 0]); // erase first pixel
        let pixels: Vec<_> = buf.iter_nonempty().collect();
        assert_eq!(pixels.len(), 1);
        assert_eq!(pixels[0], (1, 0, [5, 6, 7, 8]));
    }

    #[test]
    fn pixelbuffer_clone_cow() {
        let mut a = PixelBuffer::new(32, 32);
        a.set(0, 0, [1, 2, 3, 4]);
        let mut b = a.clone(); // cheap Arc clone
        b.set(0, 0, [9, 9, 9, 9]); // CoW: only b's tile is mutated
        assert_eq!(a.get(0, 0), Some([1, 2, 3, 4]));
        assert_eq!(b.get(0, 0), Some([9, 9, 9, 9]));
    }

    #[test]
    fn pixelbuffer_clone_region() {
        let mut buf = PixelBuffer::new(64, 64);
        // Set pixels at (10,10), (11,10), (10,11).
        buf.set(10, 10, [1, 2, 3, 4]);
        buf.set(11, 10, [5, 6, 7, 8]);
        buf.set(10, 11, [9, 10, 11, 12]);

        // Clone a 4×4 region starting at (9,9).
        let region = buf.clone_region(9, 9, 4, 4);
        assert_eq!(region.dims(), (4, 4));
        assert_eq!(region.get(0, 0), None); // (9,9) not set
        assert_eq!(region.get(1, 1), Some([1, 2, 3, 4])); // (10,10) → (1,1)
        assert_eq!(region.get(2, 1), Some([5, 6, 7, 8])); // (11,10) → (2,1)
        assert_eq!(region.get(1, 2), Some([9, 10, 11, 12])); // (10,11) → (1,2)
    }

    #[test]
    fn pixelbuffer_serde_round_trip() {
        let mut buf = PixelBuffer::new(8, 8);
        buf.set(1, 2, [10, 20, 30, 40]);
        buf.set(3, 4, [50, 60, 70, 80]);
        let json = serde_json::to_string(&buf).unwrap();
        let buf2: PixelBuffer = serde_json::from_str(&json).unwrap();
        assert_eq!(buf2.get(1, 2), Some([10, 20, 30, 40]));
        assert_eq!(buf2.get(3, 4), Some([50, 60, 70, 80]));
        assert_eq!(buf2.get(0, 0), None);
    }

    // ── Document ─────────────────────────────────────────────────────────

    #[test]
    fn document_serde_round_trip() {
        let doc = Document {
            id: Uuid::new_v4(),
            name: "test-doc".into(),
            width: 16,
            height: 16,
            color_mode: ColorMode::Rgba,
            active_frame: 0,
            active_layer: 0,
            layers: vec![Layer {
                id: Uuid::new_v4(),
                z_order: 0,
                name: "bg".into(),
                opacity: 1.0,
                blend_mode: BlendMode::Normal,
                visible: true,
                locked: false,
                group_id: None,
            }],
            frames: vec![Frame {
                id: Uuid::new_v4(),
                index: 0,
                duration_ms: 100,
            }],
            tags: vec![],
            cels: vec![],
            palette: Palette {
                id: Uuid::new_v4(),
                name: "default".into(),
                indexed: false,
                colors: vec![[255, 0, 0, 255], [0, 255, 0, 255]],
            },
        };

        let json = serde_json::to_string(&doc).unwrap();
        let doc2: Document = serde_json::from_str(&json).unwrap();
        assert_eq!(doc2.name, doc.name);
        assert_eq!(doc2.width, doc.width);
        assert_eq!(doc2.height, doc.height);
        assert_eq!(doc2.color_mode, doc.color_mode);
        assert_eq!(doc2.layers.len(), 1);
        assert_eq!(doc2.layers[0].name, "bg");
        assert_eq!(doc2.palette.colors.len(), 2);
    }
}
