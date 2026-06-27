//! Transient editor state that lives alongside the `HistoryStack` in the applier thread.
//!
//! This state is NOT part of `Document`; it is not persisted independently.
//! It exists to hold selection / clipboard / onion-skin settings that need
//! to be captured in history patches for correct undo/redo.

use drawkov_model::{ColorMode, PixelBuffer};

// ─── SelectionRegion ──────────────────────────────────────────────────────

/// The active rectangular selection on a specific layer, or `None` if nothing is selected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionRegion {
    pub layer_idx: usize,
    pub x1: u32,
    pub y1: u32,
    /// Inclusive.
    pub x2: u32,
    /// Inclusive.
    pub y2: u32,
}

impl SelectionRegion {
    pub fn x_min(&self) -> u32 {
        self.x1.min(self.x2)
    }
    pub fn y_min(&self) -> u32 {
        self.y1.min(self.y2)
    }
    pub fn x_max(&self) -> u32 {
        self.x1.max(self.x2)
    }
    pub fn y_max(&self) -> u32 {
        self.y1.max(self.y2)
    }
    /// Width in pixels (at least 1).
    pub fn width(&self) -> u32 {
        self.x_max() - self.x_min() + 1
    }
    /// Height in pixels (at least 1).
    pub fn height(&self) -> u32 {
        self.y_max() - self.y_min() + 1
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
