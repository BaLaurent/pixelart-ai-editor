//! `.drawkov` container — ZIP-based project file.
//!
//! # Layout inside the ZIP
//!
//! ```text
//! manifest.json          ← document metadata (all fields except pixel data)
//! cels/
//!   cel_<uuid>.png       ← RGBA8 PNG, doc-canvas dimensions, one per non-linked cel
//! ```
//!
//! # Atomic write
//!
//! Written to `<path>.drawkov.tmp`, then renamed over `path`.  The original
//! file is untouched if the process is interrupted before `rename`.
//!
//! # Manifest schema (version 1)
//!
//! ```json
//! {
//!   "version": 1,
//!   "doc_id": "<uuid>",
//!   "name": "<string>",
//!   "width": <u32>,
//!   "height": <u32>,
//!   "color_mode": "rgba" | "indexed",
//!   "active_frame": <usize>,
//!   "active_layer": <usize>,
//!   "palette": {
//!     "id": "<uuid>", "name": "<string>", "indexed": <bool>,
//!     "colors": [[r,g,b,a], ...]
//!   },
//!   "layers": [{
//!     "id": "<uuid>", "z_order": <i32>, "name": "<string>",
//!     "opacity": <f32>, "blend_mode": "<snake_case>",
//!     "visible": <bool>, "locked": <bool>, "group_id": "<uuid>" | null
//!   }],
//!   "frames": [{ "id": "<uuid>", "index": <usize>, "duration_ms": <u32> }],
//!   "tags": [{
//!     "id": "<uuid>", "name": "<string>",
//!     "from_frame": <usize>, "to_frame": <usize>,
//!     "direction": "forward" | "reverse" | "ping_pong"
//!   }],
//!   "cels": [{
//!     "id": "<uuid>", "frame_id": "<uuid>", "layer_id": "<uuid>",
//!     "linked_cel_id": "<uuid>" | null,
//!     "png_path": "cels/cel_<uuid>.png" | null
//!   }]
//! }
//! ```

use std::io::{Cursor, Read, Write};
use std::path::Path;

use image::{DynamicImage, ImageFormat, RgbaImage};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use drawkov_model::{Cel, ColorMode, Document, Frame, FrameTag, Layer, Palette, PixelBuffer};

use crate::FormatError;

// ─── Manifest types ──────────────────────────────────────────────────────────

#[derive(Serialize, Deserialize)]
struct Manifest {
    version: u32,
    doc_id: Uuid,
    name: String,
    width: u32,
    height: u32,
    color_mode: ColorMode,
    active_frame: usize,
    active_layer: usize,
    palette: Palette,
    layers: Vec<Layer>,
    frames: Vec<Frame>,
    tags: Vec<FrameTag>,
    cels: Vec<CelMeta>,
}

#[derive(Serialize, Deserialize)]
struct CelMeta {
    id: Uuid,
    frame_id: Uuid,
    layer_id: Uuid,
    linked_cel_id: Option<Uuid>,
    /// `Some("cels/cel_<uuid>.png")` for cels with pixel data; `None` for linked cels.
    png_path: Option<String>,
}

// ─── Public API ──────────────────────────────────────────────────────────────

/// Write the document to a `.drawkov` ZIP container atomically.
///
/// Writes to `<path>.drawkov.tmp` first, then renames over `path`.
/// If interrupted before the rename the original file is untouched.
pub fn write_drawkov(path: &Path, doc: &Document) -> Result<(), FormatError> {
    // Extension swap: foo.drawkov → foo.drawkov.tmp
    let mut tmp_name = path.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(".tmp");
    let tmp = path.with_file_name(tmp_name);

    // If writing fails, clean up the temp file before propagating.
    match write_zip(&tmp, doc) {
        Ok(()) => {}
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
    }

    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Reconstruct a `Document` from a `.drawkov` container.
pub fn read_drawkov(path: &Path) -> Result<Document, FormatError> {
    let file = std::fs::File::open(path)?;
    read_zip(file)
}

// ─── Internals ───────────────────────────────────────────────────────────────

fn write_zip(path: &Path, doc: &Document) -> Result<(), FormatError> {
    let file = std::fs::File::create(path)?;
    let mut zip = ZipWriter::new(file);

    // Text/JSON is Deflated; PNGs are already compressed → Stored.
    let text_opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let png_opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);

    // Build cel metadata list
    let cel_metas: Vec<CelMeta> = doc
        .cels
        .iter()
        .map(|c| CelMeta {
            id: c.id,
            frame_id: c.frame_id,
            layer_id: c.layer_id,
            linked_cel_id: c.linked_cel_id,
            png_path: if c.linked_cel_id.is_some() {
                None
            } else {
                Some(format!("cels/cel_{}.png", c.id))
            },
        })
        .collect();

    let manifest = Manifest {
        version: 1,
        doc_id: doc.id,
        name: doc.name.clone(),
        width: doc.width,
        height: doc.height,
        color_mode: doc.color_mode,
        active_frame: doc.active_frame,
        active_layer: doc.active_layer,
        palette: doc.palette.clone(),
        layers: doc.layers.clone(),
        frames: doc.frames.clone(),
        tags: doc.tags.clone(),
        cels: cel_metas,
    };

    // Write manifest.json
    zip.start_file("manifest.json", text_opts)?;
    let manifest_bytes = serde_json::to_vec_pretty(&manifest)?;
    zip.write_all(&manifest_bytes)?;

    // Write one PNG per non-linked cel
    for cel in &doc.cels {
        if cel.linked_cel_id.is_some() {
            continue;
        }
        let png_bytes = pixel_buffer_to_png(&cel.buffer, doc.width, doc.height)?;
        let entry = format!("cels/cel_{}.png", cel.id);
        zip.start_file(&entry, png_opts)?;
        zip.write_all(&png_bytes)?;
    }

    zip.finish()?;
    Ok(())
}

fn read_zip<R: Read + std::io::Seek>(reader: R) -> Result<Document, FormatError> {
    let mut archive = ZipArchive::new(reader)?;

    // Parse manifest
    let manifest: Manifest = {
        let mut entry = archive.by_name("manifest.json")?;
        let mut data = Vec::new();
        entry.read_to_end(&mut data)?;
        serde_json::from_slice(&data)?
    };

    if manifest.version != 1 {
        return Err(FormatError::Corrupt(format!(
            "unsupported manifest version {}; only version 1 is supported",
            manifest.version
        )));
    }

    // Reconstruct cels — reads each cel PNG from the archive
    let mut cels = Vec::with_capacity(manifest.cels.len());
    for meta in &manifest.cels {
        let buffer = match &meta.png_path {
            Some(png_path) => {
                let mut entry = archive.by_name(png_path)?;
                let mut data = Vec::new();
                entry.read_to_end(&mut data)?;
                png_to_pixel_buffer(&data, manifest.width, manifest.height)?
            }
            None => PixelBuffer::new(manifest.width, manifest.height),
        };

        cels.push(Cel {
            id: meta.id,
            frame_id: meta.frame_id,
            layer_id: meta.layer_id,
            linked_cel_id: meta.linked_cel_id,
            buffer,
        });
    }

    Ok(Document {
        id: manifest.doc_id,
        name: manifest.name,
        width: manifest.width,
        height: manifest.height,
        color_mode: manifest.color_mode,
        active_frame: manifest.active_frame,
        active_layer: manifest.active_layer,
        layers: manifest.layers,
        frames: manifest.frames,
        tags: manifest.tags,
        cels,
        palette: manifest.palette,
    })
}

// ─── Pixel-buffer ↔ PNG helpers (also used by png.rs) ────────────────────────

/// Encode a `PixelBuffer` as an RGBA8 PNG byte vector.
///
/// Pixels not present in the sparse buffer remain transparent `[0,0,0,0]`.
pub(crate) fn pixel_buffer_to_png(
    buf: &PixelBuffer,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, FormatError> {
    let mut img = RgbaImage::new(width, height);
    for (x, y, rgba) in buf.iter_nonempty() {
        if x < width && y < height {
            img.put_pixel(x, y, image::Rgba(rgba));
        }
    }
    let mut out = Vec::new();
    DynamicImage::ImageRgba8(img).write_to(&mut Cursor::new(&mut out), ImageFormat::Png)?;
    Ok(out)
}

/// Decode an RGBA8 PNG byte slice into a sparse `PixelBuffer`.
///
/// Transparent pixels (`[0,0,0,0]`) are left unset to keep the buffer sparse.
pub(crate) fn png_to_pixel_buffer(
    data: &[u8],
    width: u32,
    height: u32,
) -> Result<PixelBuffer, FormatError> {
    let img = image::load_from_memory(data)?.into_rgba8();
    let (img_w, img_h) = (img.width().min(width), img.height().min(height));
    let mut buf = PixelBuffer::new(width, height);
    for y in 0..img_h {
        for x in 0..img_w {
            let px = img.get_pixel(x, y);
            let rgba = [px[0], px[1], px[2], px[3]];
            if rgba != [0u8, 0, 0, 0] {
                buf.set(x, y, rgba);
            }
        }
    }
    Ok(buf)
}

// ─── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use drawkov_model::{BlendMode, TagDirection};

    /// Build a rich test document covering layers, frames, tags, linked cels, and
    /// a palette with alpha-bearing entries.
    pub(super) fn build_test_doc() -> Document {
        let doc_id = Uuid::new_v4();
        let layer1_id = Uuid::new_v4();
        let layer2_id = Uuid::new_v4();
        let frame0_id = Uuid::new_v4();
        let frame1_id = Uuid::new_v4();
        let frame2_id = Uuid::new_v4();
        let tag_id = Uuid::new_v4();
        let cel0_id = Uuid::new_v4();
        let cel1_id = Uuid::new_v4(); // linked to cel0
        let cel2_id = Uuid::new_v4();
        let cel3_id = Uuid::new_v4(); // fully transparent
        let palette_id = Uuid::new_v4();

        let palette = Palette {
            id: palette_id,
            name: "test-palette".to_string(),
            indexed: false,
            colors: vec![[255, 0, 0, 255], [0, 255, 0, 128], [0, 0, 255, 64]],
        };

        let layers = vec![
            Layer {
                id: layer1_id,
                z_order: 0,
                name: "Background".to_string(),
                opacity: 1.0,
                blend_mode: BlendMode::Normal,
                visible: true,
                locked: false,
                group_id: None,
            },
            Layer {
                id: layer2_id,
                z_order: 1,
                name: "Foreground".to_string(),
                opacity: 0.75,
                blend_mode: BlendMode::Multiply,
                visible: false,
                locked: true,
                group_id: None,
            },
        ];

        let frames = vec![
            Frame {
                id: frame0_id,
                index: 0,
                duration_ms: 100,
            },
            Frame {
                id: frame1_id,
                index: 1,
                duration_ms: 200,
            },
            Frame {
                id: frame2_id,
                index: 2,
                duration_ms: 50,
            },
        ];

        let tags = vec![FrameTag {
            id: tag_id,
            name: "walk".to_string(),
            from_frame: 0,
            to_frame: 1,
            direction: TagDirection::PingPong,
        }];

        // cel0 — frame0 × layer1, has several pixels
        let mut buf0 = PixelBuffer::new(4, 4);
        buf0.set(0, 0, [255, 0, 0, 255]);
        buf0.set(1, 1, [0, 255, 0, 128]);
        buf0.set(3, 3, [10, 20, 30, 255]);

        // cel1 — frame1 × layer1, linked to cel0 (empty buffer)
        let buf1 = PixelBuffer::new(4, 4);

        // cel2 — frame2 × layer1
        let mut buf2 = PixelBuffer::new(4, 4);
        buf2.set(2, 2, [0, 0, 200, 64]);

        // cel3 — frame0 × layer2, fully transparent (empty buffer, not linked)
        let buf3 = PixelBuffer::new(4, 4);

        Document {
            id: doc_id,
            name: "rt-test".to_string(),
            width: 4,
            height: 4,
            color_mode: ColorMode::Rgba,
            active_frame: 1,
            active_layer: 0,
            layers,
            frames,
            tags,
            cels: vec![
                Cel {
                    id: cel0_id,
                    frame_id: frame0_id,
                    layer_id: layer1_id,
                    linked_cel_id: None,
                    buffer: buf0,
                },
                Cel {
                    id: cel1_id,
                    frame_id: frame1_id,
                    layer_id: layer1_id,
                    linked_cel_id: Some(cel0_id),
                    buffer: buf1,
                },
                Cel {
                    id: cel2_id,
                    frame_id: frame2_id,
                    layer_id: layer1_id,
                    linked_cel_id: None,
                    buffer: buf2,
                },
                Cel {
                    id: cel3_id,
                    frame_id: frame0_id,
                    layer_id: layer2_id,
                    linked_cel_id: None,
                    buffer: buf3,
                },
            ],
            palette,
        }
    }

    // Sort pixel iterator by (x, y) for deterministic comparison.
    fn sorted_pixels(buf: &PixelBuffer) -> Vec<(u32, u32, [u8; 4])> {
        let mut v: Vec<(u32, u32, [u8; 4])> = buf.iter_nonempty().collect();
        v.sort_by_key(|(x, y, _)| (*x, *y));
        v
    }

    /// TC-DOC-01: golden round-trip.
    ///
    /// Build → write_drawkov → read_drawkov → all fields bit-identical.
    #[test]
    fn round_trip_document() {
        let original = build_test_doc();

        let dir = std::env::temp_dir();
        let path = dir.join(format!("drawkov_rt_{}.drawkov", Uuid::new_v4()));

        write_drawkov(&path, &original).expect("write_drawkov failed");
        let restored = read_drawkov(&path).expect("read_drawkov failed");
        let _ = std::fs::remove_file(&path);

        // Scalar / structural fields
        assert_eq!(original.id, restored.id);
        assert_eq!(original.name, restored.name);
        assert_eq!(original.width, restored.width);
        assert_eq!(original.height, restored.height);
        assert_eq!(original.color_mode, restored.color_mode);
        assert_eq!(original.active_frame, restored.active_frame);
        assert_eq!(original.active_layer, restored.active_layer);
        assert_eq!(original.palette, restored.palette);
        assert_eq!(original.layers, restored.layers);
        assert_eq!(original.frames, restored.frames);
        assert_eq!(original.tags, restored.tags);

        // Cel metadata + pixel data
        assert_eq!(original.cels.len(), restored.cels.len());
        for (orig, rest) in original.cels.iter().zip(restored.cels.iter()) {
            assert_eq!(orig.id, rest.id, "cel id");
            assert_eq!(orig.frame_id, rest.frame_id, "cel frame_id");
            assert_eq!(orig.layer_id, rest.layer_id, "cel layer_id");
            assert_eq!(orig.linked_cel_id, rest.linked_cel_id, "cel linked_cel_id");
            if orig.linked_cel_id.is_none() {
                assert_eq!(
                    sorted_pixels(&orig.buffer),
                    sorted_pixels(&rest.buffer),
                    "pixel data for cel {}",
                    orig.id
                );
            }
        }
    }

    /// Atomic write: after success, target exists and the `.tmp` file is gone.
    #[test]
    fn atomic_write_cleans_up_temp() {
        let doc = build_test_doc();
        let dir = std::env::temp_dir();
        let path = dir.join(format!("drawkov_atomic_{}.drawkov", Uuid::new_v4()));

        let mut tmp_name = path.file_name().unwrap().to_os_string();
        tmp_name.push(".tmp");
        let tmp = path.with_file_name(tmp_name);

        assert!(!path.exists());
        assert!(!tmp.exists());

        write_drawkov(&path, &doc).unwrap();

        assert!(path.exists(), "target must exist after write");
        assert!(!tmp.exists(), "temp file must be removed after rename");

        let _ = std::fs::remove_file(&path);
    }

    /// pixel_buffer_to_png / png_to_pixel_buffer round-trip.
    #[test]
    fn pixel_buffer_png_round_trip() {
        let mut buf = PixelBuffer::new(8, 8);
        buf.set(0, 0, [255, 0, 0, 255]);
        buf.set(7, 7, [0, 255, 200, 128]);
        buf.set(3, 4, [10, 20, 30, 64]);

        let png = pixel_buffer_to_png(&buf, 8, 8).unwrap();
        let restored = png_to_pixel_buffer(&png, 8, 8).unwrap();

        assert_eq!(sorted_pixels(&buf), sorted_pixels(&restored));
    }
}
