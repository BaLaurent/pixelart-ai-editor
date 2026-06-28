//! `drawkov-format-native` — `.drawkov` container, PNG/GIF/spritesheet/palette I/O.
//!
//! All I/O here is trusted (filesystem access); this crate is never imported by
//! `drawkov-mcp`.  Importers construct a fresh [`Document`]; exporters consume
//! a [`DocRead`] or `&Document` reference.
//!
//! # Public API
//!
//! | Function | Description |
//! |---|---|
//! | [`write_drawkov`] / [`read_drawkov`] | Atomic `.drawkov` ZIP container |
//! | [`export_png`] / [`import_png`] | Raster PNG |
//! | [`import_image_layer_buffer`] | Fit any raster image into a canvas-sized buffer for layer import |
//! | [`export_gif`] | Animated GIF (all frames, per-frame duration) |
//! | [`export_spritesheet`] | Horizontal spritesheet PNG + JSON sidecar |
//! | [`read_pal`] / [`write_pal`] / [`write_riff_pal`] | JASC or RIFF `.pal` palette |
//! | [`read_gpl`] / [`write_gpl`] | GIMP `.gpl` palette |
//! | [`read_ase`] / [`write_ase`] | Adobe Swatch Exchange `.ase` palette |
//! | [`read_png_palette`] / [`write_png_palette`] | PNG palette strip |

mod drawkov;
mod gif_export;
mod palette;
mod png;
mod sheet;

pub use drawkov::{read_drawkov, write_drawkov};
pub use gif_export::export_gif;
pub use palette::{
    read_ase, read_gpl, read_pal, read_png_palette, write_ase, write_gpl, write_pal,
    write_png_palette, write_riff_pal,
};
pub use png::{export_png, import_image_layer_buffer, import_png};
pub use sheet::export_spritesheet;

// ─── Error ────────────────────────────────────────────────────────────────────

/// Errors produced by format I/O operations.
#[derive(Debug, thiserror::Error)]
pub enum FormatError {
    /// Filesystem or stream error.
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
    /// ZIP archive error.
    #[error("ZIP: {0}")]
    Zip(#[from] zip::result::ZipError),
    /// JSON (de)serialisation error.
    #[error("JSON: {0}")]
    Json(#[from] serde_json::Error),
    /// Image codec error.
    #[error("image: {0}")]
    Image(#[from] image::ImageError),
    /// GIF encoding error.
    #[error("GIF: {0}")]
    Gif(String),
    /// Palette format parse error.
    #[error("palette: {0}")]
    Palette(String),
    /// Corrupt or unsupported file.
    #[error("corrupt file: {0}")]
    Corrupt(String),
}
