//! `drawkov-render` — CPU compositor and resource-text generator.
//!
//! Single source of CPU compositing knowledge shared by MCP resources
//! (`canvas://grid`, `canvas://preview.png`) and file exporters. Reads
//! documents through a borrowed `&Document`, never mutates, no FS writes.
//!
//! # Pixel-buffer convention for indexed-mode documents
//!
//! In [`ColorMode::Indexed`] documents the core applier stores palette indices
//! in [`PixelBuffer`] bytes as `[idx_lo, idx_hi, 0, 255]` where
//! `index = idx_lo as u16 | (idx_hi as u16) << 8`.  A transparent/unset pixel
//! remains `[0, 0, 0, 0]`.  The compositor resolves indices via the document
//! palette before blending.
//!
//! # Group-layer propagation rule
//!
//! A *group layer* is any [`Layer`] whose `id` is referenced by other layers'
//! `group_id`.  Child layers inherit constraints from the ancestor group chain:
//!
//! - **Effective opacity** = product of the layer's own opacity and every
//!   ancestor group's opacity (arbitrary nesting depth).
//! - **Effective visibility** = `child.visible && group_1.visible && … && group_N.visible`.
//!
//! Propagation stops at root (`group_id == None`).  Dangling `group_id`
//! references (group layer absent from the document) are treated as root.
//! Group layers themselves may appear in the compositing pass; since they
//! typically carry no cel data, they contribute no visible pixels.
//!
//! [`ColorMode::Indexed`]: drawkov_model::ColorMode
//! [`PixelBuffer`]: drawkov_model::PixelBuffer
//! [`Layer`]: drawkov_model::Layer

pub mod blend;
pub mod composite;
pub mod export;
pub mod grid;
pub mod onion;
pub mod preview;
pub mod sheet;

pub use blend::{blend_channel, composite_pixel};
pub use composite::composite_frame;
pub use export::{gif_bytes, png_bytes, spritesheet_png_bytes};
pub use grid::{grid_text, GridWindow};
pub use onion::{apply_onion, OnionOpts};
pub use preview::preview_png;
pub use sheet::{spritesheet_image, SheetFrameMeta, SheetMeta, SheetTagMeta};
