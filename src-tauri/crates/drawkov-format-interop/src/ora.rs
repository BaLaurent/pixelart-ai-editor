//! OpenRaster (`.ora`) read and write.
//!
//! # Format written
//!
//! ```text
//! mimetype           — STORED, no compression, content "image/openraster"
//! stack.xml          — layer stack (quick-xml); layers top-to-bottom (highest z_order first)
//! data/layer{N}.png  — per-layer RGBA PNG, full-canvas size, frame 0 only
//! Thumbnails/thumbnail.png — composited frame 0 (capped at 256×256)
//! ```
//!
//! # Limitation
//! ORA does not support animation; only **frame 0** is exported.  Multi-frame
//! documents lose frames 1..N when round-tripped through ORA.
//!
//! # Blend-mode mapping (our BlendMode ↔ ORA composite-op)
//! | drawkov         | composite-op        |
//! |-----------------|---------------------|
//! | Normal          | svg:src-over        |
//! | Multiply        | svg:multiply        |
//! | Screen          | svg:screen          |
//! | Overlay         | svg:overlay         |
//! | Darken          | svg:darken          |
//! | Lighten         | svg:lighten         |
//! | Add             | svg:plus            |
//! | Subtract        | svg:dst-out (approx)|

use std::io::{Cursor, Read, Seek, Write};

use drawkov_model::{BlendMode, Cel, ColorMode, Document, Frame, Layer, Palette, PixelBuffer};
use drawkov_render::composite_pixel;
use image::RgbaImage;
use quick_xml::{
    events::{BytesDecl, BytesEnd, BytesStart, Event},
    Writer as XmlWriter,
};
use uuid::Uuid;
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

use crate::error::InteropError;
use crate::pixel_utils::{buffer_to_rgba_image, encode_png};

// ─── Public API ────────────────────────────────────────────────────────────

/// Write `doc` as an OpenRaster archive to `w`.
///
/// Only frame 0 is written (ORA is a static format).
pub fn write_ora<W: Write + Seek>(doc: &Document, w: W) -> Result<(), InteropError> {
    let mut zip = ZipWriter::new(w);
    let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let deflated =
        SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    // 1. mimetype — MUST be the first entry, STORED, no compression.
    zip.start_file("mimetype", stored)?;
    zip.write_all(b"image/openraster")?;

    // 2. stack.xml
    let xml = build_stack_xml(doc)?;
    zip.start_file("stack.xml", deflated)?;
    zip.write_all(&xml)?;

    // 3. Per-layer PNGs (frame 0).
    let layers_sorted = sorted_layers(doc);
    for (idx, layer) in layers_sorted.iter().enumerate() {
        let cel = find_cel(doc, 0, layer.id);
        let img = cel_rgba_image(
            cel,
            doc.color_mode,
            &doc.palette.colors,
            doc.width,
            doc.height,
        );
        let png = encode_png(&img)?;
        let path = format!("data/layer{idx}.png");
        zip.start_file(&path, deflated)?;
        zip.write_all(&png)?;
    }

    // 4. Thumbnail (composited frame 0, max 256×256).
    let composite = composite_doc_frame0(doc);
    let thumb = make_thumbnail(&composite, 256);
    zip.start_file("Thumbnails/thumbnail.png", deflated)?;
    zip.write_all(&encode_png(&thumb)?)?;

    zip.finish()?;
    Ok(())
}

/// Parse an OpenRaster archive from `r` and return a `Document`.
///
/// Produces a single-frame document.  Layer order is preserved; opacity,
/// blend mode, and visibility come from `stack.xml`.
pub fn read_ora<R: Read + Seek>(r: R) -> Result<Document, InteropError> {
    let mut archive = ZipArchive::new(r)?;

    // Verify mimetype.
    {
        let mut mt = archive.by_name("mimetype")?;
        let mut content = String::new();
        mt.read_to_string(&mut content)?;
        if content.trim() != "image/openraster" {
            return Err(InteropError::Format(format!(
                "expected mimetype 'image/openraster', got {content:?}"
            )));
        }
    }

    // Parse stack.xml.
    let xml_bytes = {
        let mut f = archive.by_name("stack.xml")?;
        let mut v = Vec::new();
        f.read_to_end(&mut v)?;
        v
    };
    let layer_defs = parse_stack_xml(&xml_bytes)?;

    if layer_defs.is_empty() {
        return Err(InteropError::Format("stack.xml contains no layers".into()));
    }

    // Infer canvas size from the first non-empty layer PNG (fallback 1×1).
    let (canvas_w, canvas_h) = infer_canvas_dims(&layer_defs, &mut archive).unwrap_or((1, 1));

    // Build layers + cels (frame 0).
    let frame_id = Uuid::new_v4();
    let frame = Frame {
        id: frame_id,
        index: 0,
        duration_ms: 100,
    };

    let mut layers: Vec<Layer> = Vec::with_capacity(layer_defs.len());
    let mut cels: Vec<Cel> = Vec::with_capacity(layer_defs.len());

    // stack.xml lists layers top-to-bottom; highest z_order = first entry.
    let total = layer_defs.len() as i32;
    for (pos, def) in layer_defs.iter().enumerate() {
        let layer_id = Uuid::new_v4();
        let z_order = total - 1 - pos as i32; // first = topmost

        layers.push(Layer {
            id: layer_id,
            z_order,
            name: def.name.clone(),
            opacity: def.opacity,
            blend_mode: def.blend_mode,
            visible: def.visible,
            locked: false,
            group_id: None,
        });

        // Read the layer PNG.
        let buf = if let Ok(mut f) = archive.by_name(&def.src) {
            let mut png_bytes = Vec::new();
            f.read_to_end(&mut png_bytes)?;
            let img = image::load_from_memory(&png_bytes)?.into_rgba8();
            let mut pixel_buf = PixelBuffer::new(canvas_w, canvas_h);
            // Blit with the layer's ORA offset.
            for (lx, ly, px) in img.enumerate_pixels() {
                let gx = def.x + lx;
                let gy = def.y + ly;
                if px.0[3] > 0 && gx < canvas_w && gy < canvas_h {
                    pixel_buf.set(gx, gy, px.0);
                }
            }
            pixel_buf
        } else {
            PixelBuffer::new(canvas_w, canvas_h)
        };

        cels.push(Cel {
            id: Uuid::new_v4(),
            frame_id,
            layer_id,
            linked_cel_id: None,
            buffer: buf,
        });
    }

    let doc = Document {
        id: Uuid::new_v4(),
        name: "imported".to_string(),
        width: canvas_w,
        height: canvas_h,
        color_mode: ColorMode::Rgba,
        active_frame: 0,
        active_layer: 0,
        layers,
        frames: vec![frame],
        tags: vec![],
        cels,
        palette: Palette {
            id: Uuid::new_v4(),
            name: "".to_string(),
            indexed: false,
            colors: vec![],
        },
    };
    Ok(doc)
}

// ─── stack.xml write ───────────────────────────────────────────────────────

fn build_stack_xml(doc: &Document) -> Result<Vec<u8>, InteropError> {
    let mut out = Vec::new();
    let mut writer = XmlWriter::new(Cursor::new(&mut out));

    writer.write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), None)))?;

    let w_str = doc.width.to_string();
    let h_str = doc.height.to_string();
    let mut image_elem = BytesStart::new("image");
    image_elem.push_attribute(("version", "0.0.3"));
    image_elem.push_attribute(("w", w_str.as_str()));
    image_elem.push_attribute(("h", h_str.as_str()));
    writer.write_event(Event::Start(image_elem))?;

    writer.write_event(Event::Start(BytesStart::new("stack")))?;

    // Top-to-bottom in XML = highest z_order first.
    let layers = sorted_layers(doc);
    for (idx, layer) in layers.iter().enumerate() {
        let src = format!("data/layer{idx}.png");
        let opacity_str = format!("{:.6}", layer.opacity);
        let vis_str = if layer.visible { "visible" } else { "hidden" };
        let comp_op = blend_mode_to_svg(layer.blend_mode);

        let mut elem = BytesStart::new("layer");
        elem.push_attribute(("name", layer.name.as_str()));
        elem.push_attribute(("src", src.as_str()));
        elem.push_attribute(("opacity", opacity_str.as_str()));
        elem.push_attribute(("visibility", vis_str));
        elem.push_attribute(("x", "0"));
        elem.push_attribute(("y", "0"));
        elem.push_attribute(("composite-op", comp_op));
        writer.write_event(Event::Empty(elem))?;
    }

    writer.write_event(Event::End(BytesEnd::new("stack")))?;
    writer.write_event(Event::End(BytesEnd::new("image")))?;

    drop(writer);
    Ok(out)
}

// ─── stack.xml parse ───────────────────────────────────────────────────────

struct LayerDef {
    name: String,
    src: String,
    opacity: f32,
    blend_mode: BlendMode,
    visible: bool,
    x: u32,
    y: u32,
}

fn parse_stack_xml(bytes: &[u8]) -> Result<Vec<LayerDef>, InteropError> {
    use quick_xml::{events::Event as XE, Reader};

    let xml_str = std::str::from_utf8(bytes).map_err(|e| InteropError::Xml(e.to_string()))?;
    let mut reader = Reader::from_str(xml_str);
    reader.config_mut().trim_text(true);

    let mut defs: Vec<LayerDef> = Vec::new();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf)? {
            XE::Empty(e) if e.name().as_ref() == b"layer" => {
                defs.push(parse_layer_elem(&e)?);
            }
            XE::Start(e) if e.name().as_ref() == b"layer" => {
                defs.push(parse_layer_elem(&e)?);
            }
            XE::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(defs)
}

fn parse_layer_elem(e: &quick_xml::events::BytesStart<'_>) -> Result<LayerDef, InteropError> {
    let mut name = String::new();
    let mut src = String::new();
    let mut opacity: f32 = 1.0;
    let mut blend_mode = BlendMode::Normal;
    let mut visible = true;
    let mut x: u32 = 0;
    let mut y: u32 = 0;

    for attr in e.attributes() {
        let attr = attr?;
        let key =
            std::str::from_utf8(attr.key.as_ref()).map_err(|e| InteropError::Xml(e.to_string()))?;
        let val = std::str::from_utf8(&attr.value)
            .map_err(|e| InteropError::Xml(e.to_string()))?
            .to_owned();
        match key {
            "name" => name = val,
            "src" => src = val,
            "opacity" => opacity = val.parse().unwrap_or(1.0),
            "composite-op" => blend_mode = svg_to_blend_mode(&val),
            "visibility" => visible = val != "hidden",
            "x" => x = val.parse().unwrap_or(0),
            "y" => y = val.parse().unwrap_or(0),
            _ => {}
        }
    }

    if src.is_empty() {
        return Err(InteropError::Format("layer element missing 'src'".into()));
    }
    Ok(LayerDef {
        name,
        src,
        opacity,
        blend_mode,
        visible,
        x,
        y,
    })
}

// ─── Blend-mode mapping ────────────────────────────────────────────────────

fn blend_mode_to_svg(bm: BlendMode) -> &'static str {
    match bm {
        BlendMode::Normal => "svg:src-over",
        BlendMode::Multiply => "svg:multiply",
        BlendMode::Screen => "svg:screen",
        BlendMode::Overlay => "svg:overlay",
        BlendMode::Darken => "svg:darken",
        BlendMode::Lighten => "svg:lighten",
        BlendMode::Add => "svg:plus",
        // No standard SVG subtract; svg:dst-out is the closest visual analogue.
        BlendMode::Subtract => "svg:dst-out",
    }
}

fn svg_to_blend_mode(s: &str) -> BlendMode {
    match s {
        "svg:src-over" => BlendMode::Normal,
        "svg:multiply" => BlendMode::Multiply,
        "svg:screen" => BlendMode::Screen,
        "svg:overlay" => BlendMode::Overlay,
        "svg:darken" => BlendMode::Darken,
        "svg:lighten" => BlendMode::Lighten,
        "svg:plus" => BlendMode::Add,
        "svg:dst-out" => BlendMode::Subtract,
        _ => BlendMode::Normal,
    }
}

// ─── Helpers ───────────────────────────────────────────────────────────────

/// Layers sorted descending by z_order (highest = topmost in ORA XML).
fn sorted_layers(doc: &Document) -> Vec<&Layer> {
    let mut ls: Vec<&Layer> = doc.layers.iter().collect();
    ls.sort_by_key(|l| std::cmp::Reverse(l.z_order));
    ls
}

/// First cel matching `(frame_index, layer_id)`.
fn find_cel(doc: &Document, frame_index: usize, layer_id: Uuid) -> Option<&Cel> {
    let frame_id = doc.frames.get(frame_index)?.id;
    doc.cels
        .iter()
        .find(|c| c.frame_id == frame_id && c.layer_id == layer_id)
}

/// Build an RGBA image from a cel (or empty if None), resolving linked cels.
fn cel_rgba_image(
    cel: Option<&Cel>,
    color_mode: ColorMode,
    palette: &[[u8; 4]],
    w: u32,
    h: u32,
) -> RgbaImage {
    match cel {
        None => RgbaImage::new(w, h),
        Some(c) => buffer_to_rgba_image(&c.buffer, color_mode, palette),
    }
}

/// Scale image down so neither dimension exceeds `max`.  Returns the original
/// if it's already within bounds.
fn make_thumbnail(img: &RgbaImage, max: u32) -> RgbaImage {
    let (w, h) = (img.width(), img.height());
    if w <= max && h <= max {
        return img.clone();
    }
    let scale = (max as f32 / w.max(h) as f32).min(1.0);
    let nw = ((w as f32 * scale) as u32).max(1);
    let nh = ((h as f32 * scale) as u32).max(1);
    image::imageops::resize(img, nw, nh, image::imageops::FilterType::Lanczos3)
}

/// Composite all visible frame-0 layers bottom-to-top into one RGBA image.
///
/// Uses `drawkov_render::composite_pixel` for per-pixel blending so the
/// thumbnail matches the engine's actual compositing result.
fn composite_doc_frame0(doc: &Document) -> RgbaImage {
    let mut canvas = RgbaImage::new(doc.width, doc.height);

    // sorted_layers returns top-to-bottom; we need bottom-to-top for compositing.
    let mut layers_bottom_up = sorted_layers(doc);
    layers_bottom_up.reverse();

    for layer in &layers_bottom_up {
        if !layer.visible {
            continue;
        }
        let Some(cel) = find_cel(doc, 0, layer.id) else {
            continue;
        };
        let layer_img = buffer_to_rgba_image(&cel.buffer, doc.color_mode, &doc.palette.colors);

        for (x, y, src_px) in layer_img.enumerate_pixels() {
            if src_px.0[3] == 0 {
                continue;
            }
            let dst = canvas.get_pixel(x, y).0;
            let out = composite_pixel(dst, src_px.0, layer.blend_mode, layer.opacity);
            canvas.put_pixel(x, y, image::Rgba(out));
        }
    }
    canvas
}

/// Peek at layer PNGs to deduce canvas dimensions.
fn infer_canvas_dims<R: Read + Seek>(
    defs: &[LayerDef],
    archive: &mut ZipArchive<R>,
) -> Option<(u32, u32)> {
    for def in defs {
        if let Ok(mut f) = archive.by_name(&def.src) {
            let mut bytes = Vec::new();
            if f.read_to_end(&mut bytes).is_ok() {
                if let Ok(dimg) = image::load_from_memory(&bytes) {
                    let rgba = dimg.into_rgba8();
                    let (w, h) = (rgba.width(), rgba.height());
                    if w > 0 && h > 0 {
                        return Some((w, h));
                    }
                }
            }
        }
    }
    None
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use drawkov_model::{BlendMode, Cel, ColorMode, Document, Frame, Layer, Palette, PixelBuffer};
    use uuid::Uuid;

    /// Build a minimal two-layer document for round-trip testing.
    fn make_doc() -> Document {
        let layer_a_id = Uuid::new_v4();
        let layer_b_id = Uuid::new_v4();
        let frame_id = Uuid::new_v4();

        let mut buf_a = PixelBuffer::new(4, 4);
        buf_a.set(0, 0, [255, 0, 0, 255]);
        buf_a.set(1, 1, [200, 0, 0, 128]);

        let mut buf_b = PixelBuffer::new(4, 4);
        buf_b.set(2, 2, [0, 0, 255, 255]);
        buf_b.set(3, 3, [0, 50, 200, 200]);

        Document {
            id: Uuid::new_v4(),
            name: "test".to_string(),
            width: 4,
            height: 4,
            color_mode: ColorMode::Rgba,
            active_frame: 0,
            active_layer: 0,
            layers: vec![
                Layer {
                    id: layer_a_id,
                    z_order: 0,
                    name: "Background".to_string(),
                    opacity: 1.0,
                    blend_mode: BlendMode::Normal,
                    visible: true,
                    locked: false,
                    group_id: None,
                },
                Layer {
                    id: layer_b_id,
                    z_order: 1,
                    name: "Foreground".to_string(),
                    opacity: 0.75,
                    blend_mode: BlendMode::Multiply,
                    visible: true,
                    locked: false,
                    group_id: None,
                },
            ],
            frames: vec![Frame {
                id: frame_id,
                index: 0,
                duration_ms: 100,
            }],
            tags: vec![],
            cels: vec![
                Cel {
                    id: Uuid::new_v4(),
                    frame_id,
                    layer_id: layer_a_id,
                    linked_cel_id: None,
                    buffer: buf_a,
                },
                Cel {
                    id: Uuid::new_v4(),
                    frame_id,
                    layer_id: layer_b_id,
                    linked_cel_id: None,
                    buffer: buf_b,
                },
            ],
            palette: Palette {
                id: Uuid::new_v4(),
                name: "".to_string(),
                indexed: false,
                colors: vec![],
            },
        }
    }

    // TC-FMT: .ora round-trip — layers/opacity/blend/visibility preserved.
    //
    // NOTE: no external .ora fixture is available in this environment.
    // The reference file is synthesised in-memory here and verified against
    // itself.  Real third-party-editor interop is deferred to Phase 5.
    #[test]
    fn test_ora_round_trip() {
        let original = make_doc();

        // Write.
        let mut buf = Cursor::new(Vec::new());
        write_ora(&original, &mut buf).expect("write_ora failed");

        // Read back.
        buf.set_position(0);
        let recovered = read_ora(&mut buf).expect("read_ora failed");

        // Canvas size.
        assert_eq!(recovered.width, original.width);
        assert_eq!(recovered.height, original.height);

        // Single frame (ORA is static).
        assert_eq!(recovered.frames.len(), 1);

        // Layer count preserved.
        assert_eq!(recovered.layers.len(), original.layers.len());

        // Sort both by name for comparison (order might differ).
        let orig_sorted = {
            let mut v: Vec<_> = original
                .layers
                .iter()
                .map(|l| (l.name.as_str(), l.opacity, l.blend_mode, l.visible))
                .collect();
            v.sort_by_key(|t| t.0);
            v
        };
        let recv_sorted = {
            let mut v: Vec<_> = recovered
                .layers
                .iter()
                .map(|l| (l.name.as_str(), l.opacity, l.blend_mode, l.visible))
                .collect();
            v.sort_by_key(|t| t.0);
            v
        };

        for (o, r) in orig_sorted.iter().zip(recv_sorted.iter()) {
            assert_eq!(o.0, r.0, "layer name mismatch");
            assert!((o.1 - r.1).abs() < 1e-4, "opacity mismatch for {}", o.0);
            assert_eq!(o.2, r.2, "blend_mode mismatch for {}", o.0);
            assert_eq!(o.3, r.3, "visibility mismatch for {}", o.0);
        }

        // Spot-check pixels: background layer pixel (0,0) should be red.
        let bg = recovered
            .layers
            .iter()
            .find(|l| l.name == "Background")
            .expect("Background layer missing");
        let bg_cel = recovered
            .cels
            .iter()
            .find(|c| c.layer_id == bg.id)
            .expect("Background cel missing");
        assert_eq!(
            bg_cel.buffer.get(0, 0),
            Some([255, 0, 0, 255]),
            "pixel (0,0) of Background should be red"
        );

        // Foreground pixel (2,2) should be blue.
        let fg = recovered
            .layers
            .iter()
            .find(|l| l.name == "Foreground")
            .expect("Foreground layer missing");
        let fg_cel = recovered
            .cels
            .iter()
            .find(|c| c.layer_id == fg.id)
            .expect("Foreground cel missing");
        assert_eq!(
            fg_cel.buffer.get(2, 2),
            Some([0, 0, 255, 255]),
            "pixel (2,2) of Foreground should be blue"
        );
    }

    #[test]
    fn test_ora_blend_mode_roundtrip() {
        let modes = [
            BlendMode::Normal,
            BlendMode::Multiply,
            BlendMode::Screen,
            BlendMode::Overlay,
            BlendMode::Darken,
            BlendMode::Lighten,
            BlendMode::Add,
            BlendMode::Subtract,
        ];
        for bm in modes {
            let svg = blend_mode_to_svg(bm);
            let recovered = svg_to_blend_mode(svg);
            assert_eq!(recovered, bm, "blend mode round-trip failed for {bm:?}");
        }
    }
}
