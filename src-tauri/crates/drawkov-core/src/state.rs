//! Transient editor state that lives alongside the `HistoryStack` in the applier thread.
//!
//! This state is NOT part of `Document`; it is not persisted independently.
//! It exists to hold selection / clipboard / onion-skin settings that need
//! to be captured in history patches for correct undo/redo.

use std::collections::BTreeSet;

use drawkov_model::{ColorMode, PixelBuffer};

// ─── SelectionRegion ──────────────────────────────────────────────────────

/// The active selection: a set of selected canvas pixels on a specific layer,
/// or `None` when nothing is selected. A `BTreeSet` keeps iteration
/// deterministic (clipboard byte order, history snapshots, tests).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionRegion {
    pub layer_idx: usize,
    /// Selected canvas pixels `(x, y)`, already clipped to canvas bounds.
    pub pixels: BTreeSet<(u32, u32)>,
}

impl SelectionRegion {
    /// Build a rectangular selection from inclusive corners, clipped to `(w, h)`.
    pub fn from_rect(layer_idx: usize, from: (u32, u32), to: (u32, u32), w: u32, h: u32) -> Self {
        let x_min = from.0.min(to.0);
        let y_min = from.1.min(to.1);
        let x_max = from.0.max(to.0);
        let y_max = from.1.max(to.1);
        let mut pixels = BTreeSet::new();
        for y in y_min..=y_max {
            for x in x_min..=x_max {
                if x < w && y < h {
                    pixels.insert((x, y));
                }
            }
        }
        SelectionRegion { layer_idx, pixels }
    }

    /// Build a selection from an explicit pixel list, clipped to `(w, h)`.
    pub fn from_pixels(
        layer_idx: usize,
        pixels: impl IntoIterator<Item = (u32, u32)>,
        w: u32,
        h: u32,
    ) -> Self {
        let pixels = pixels
            .into_iter()
            .filter(|&(x, y)| x < w && y < h)
            .collect();
        SelectionRegion { layer_idx, pixels }
    }

    pub fn contains(&self, x: u32, y: u32) -> bool {
        self.pixels.contains(&(x, y))
    }

    pub fn is_empty(&self) -> bool {
        self.pixels.is_empty()
    }

    /// Inclusive bounding box `(x_min, y_min, x_max, y_max)`, or `None` if empty.
    pub fn bounds(&self) -> Option<(u32, u32, u32, u32)> {
        let mut it = self.pixels.iter();
        let &(fx, fy) = it.next()?;
        let (mut x0, mut y0, mut x1, mut y1) = (fx, fy, fx, fy);
        for &(x, y) in it {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
        Some((x0, y0, x1, y1))
    }
}

// ─── ClipboardBuffer ──────────────────────────────────────────────────────

/// A rectangular copy from the canvas held in the internal clipboard.
///
/// Coordinates are relative to the top-left of the copied region `(0,0)`.
#[derive(Debug, Clone)]
pub struct ClipboardBuffer {
    pub width: u32,
    pub height: u32,
    /// Pixel data; `(0,0)` is the top-left of the copied region.
    pub buffer: PixelBuffer,
    /// Color mode at copy time — used to validate on paste.
    pub color_mode: ColorMode,
}

// ─── OnionSkinSettings ────────────────────────────────────────────────────

/// Onion-skin display settings (viewport-only; stored here for undo history).
#[derive(Debug, Clone, PartialEq)]
pub struct OnionSkinSettings {
    pub enabled: bool,
    pub prev_frames: u32,
    pub next_frames: u32,
}

impl Default for OnionSkinSettings {
    fn default() -> Self {
        OnionSkinSettings {
            enabled: false,
            prev_frames: 1,
            next_frames: 1,
        }
    }
}

// ─── EditorState ──────────────────────────────────────────────────────────

/// All transient state that is NOT part of `Document`.
///
/// Lives exclusively in the applier thread alongside `HistoryStack`.
#[derive(Debug, Clone, Default)]
pub struct EditorState {
    pub selection: Option<SelectionRegion>,
    pub clipboard: Option<ClipboardBuffer>,
    pub onion_skin: OnionSkinSettings,
}
