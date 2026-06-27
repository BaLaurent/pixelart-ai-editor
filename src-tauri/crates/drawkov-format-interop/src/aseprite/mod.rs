//! Aseprite (`.aseprite`) read and write support.

mod read;
mod write;

pub use read::read_aseprite;
pub use write::write_aseprite;

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use drawkov_model::{
        BlendMode, Cel, ColorMode, Document, Frame, FrameTag, Layer, Palette, PixelBuffer,
        TagDirection,
    };
    use uuid::Uuid;

    use super::{read_aseprite, write_aseprite};

    /// Build a two-layer, two-frame document with a linked cel and tags.
    fn make_doc() -> Document {
        let layer_a_id = Uuid::new_v4();
        let layer_b_id = Uuid::new_v4();
        let frame0_id = Uuid::new_v4();
        let frame1_id = Uuid::new_v4();

        let mut buf_a0 = PixelBuffer::new(8, 8);
        buf_a0.set(0, 0, [255, 0, 0, 255]);
        buf_a0.set(1, 0, [200, 100, 0, 200]);
        buf_a0.set(0, 1, [100, 200, 0, 150]);

        let mut buf_b0 = PixelBuffer::new(8, 8);
        buf_b0.set(4, 4, [0, 0, 255, 255]);
        buf_b0.set(5, 5, [0, 100, 200, 180]);

        // Cel A at frame 1 will be a linked cel back to (frame 0, layer A).
        let cel_a0_id = Uuid::new_v4();

        Document {
            id: Uuid::new_v4(),
            name: "rt_test".to_string(),
            width: 8,
            height: 8,
            color_mode: ColorMode::Rgba,
            active_frame: 0,
            active_layer: 0,
            layers: vec![
                Layer {
                    id: layer_a_id,
                    z_order: 0,
                    name: "Bottom".to_string(),
                    opacity: 1.0,
                    blend_mode: BlendMode::Normal,
                    visible: true,
                    locked: false,
                    group_id: None,
                },
                Layer {
                    id: layer_b_id,
                    z_order: 1,
                    name: "Top".to_string(),
                    // NOTE: asefile bakes layer opacity into the cel pixel alpha when
                    // returning per-layer images via `Cel::image()`.  For pixel
                    // round-trip assertions to be exact, layers must have opacity = 1.0.
                    // Opacity values < 1.0 are preserved in the layer chunk on disk and
                    // survive the file format round-trip, but the in-memory `PixelBuffer`
                    // after reading will have the opacity pre-baked into the pixel alpha.
                    opacity: 1.0,
                    blend_mode: BlendMode::Multiply,
                    visible: true,
                    locked: false,
                    group_id: None,
                },
            ],
            frames: vec![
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
            ],
            tags: vec![FrameTag {
                id: Uuid::new_v4(),
                name: "Idle".to_string(),
                from_frame: 0,
                to_frame: 1,
                direction: TagDirection::Forward,
            }],
            cels: vec![
                // Frame 0, layer A — real pixels.
                Cel {
                    id: cel_a0_id,
                    frame_id: frame0_id,
                    layer_id: layer_a_id,
                    linked_cel_id: None,
                    buffer: buf_a0,
                },
                // Frame 0, layer B — real pixels.
                Cel {
                    id: Uuid::new_v4(),
                    frame_id: frame0_id,
                    layer_id: layer_b_id,
                    linked_cel_id: None,
                    buffer: buf_b0,
                },
                // Frame 1, layer A — linked back to frame 0's cel.
                Cel {
                    id: Uuid::new_v4(),
                    frame_id: frame1_id,
                    layer_id: layer_a_id,
                    linked_cel_id: Some(cel_a0_id), // same layer → type-1 linked cel
                    buffer: PixelBuffer::new(8, 8),
                },
                // Frame 1, layer B — empty (transparent).
                Cel {
                    id: Uuid::new_v4(),
                    frame_id: frame1_id,
                    layer_id: layer_b_id,
                    linked_cel_id: None,
                    buffer: PixelBuffer::new(8, 8),
                },
            ],
            palette: Palette {
                id: Uuid::new_v4(),
                name: String::new(),
                indexed: false,
                colors: vec![
                    [0, 0, 0, 255],
                    [255, 0, 0, 255],
                    [0, 255, 0, 255],
                    [0, 0, 255, 255],
                ],
            },
        }
    }

    // ── TC-FMT: .aseprite round-trip ─────────────────────────────────────
    //
    // NOTE: No external .aseprite fixtures are available in this environment.
    // This test uses our own writer's output as the round-trip source.
    // Real third-party-editor verification (opening in Aseprite) is deferred
    // to Phase 5 interop checks.

    #[test]
    fn test_aseprite_round_trip_structure() {
        let original = make_doc();

        // Write.
        let mut buf = Vec::new();
        write_aseprite(&original, &mut buf).expect("write_aseprite failed");
        assert!(!buf.is_empty(), "output must not be empty");

        // Verify the file magic before handing to asefile.
        assert_eq!(&buf[4..6], &[0xE0, 0xA5], "frame/file magic mismatch");

        // Read back.
        let cursor = Cursor::new(&buf);
        let recovered = read_aseprite(cursor).expect("read_aseprite failed");

        // Canvas.
        assert_eq!(recovered.width, original.width);
        assert_eq!(recovered.height, original.height);

        // Frames: count and durations.
        assert_eq!(
            recovered.frames.len(),
            original.frames.len(),
            "frame count mismatch"
        );
        let orig_durs: Vec<u32> = {
            let mut f = original.frames.clone();
            f.sort_by_key(|fr| fr.index);
            f.iter().map(|fr| fr.duration_ms).collect()
        };
        let recv_durs: Vec<u32> = {
            let mut f = recovered.frames.clone();
            f.sort_by_key(|fr| fr.index);
            f.iter().map(|fr| fr.duration_ms).collect()
        };
        assert_eq!(orig_durs, recv_durs, "frame duration mismatch");

        // Layers: count, names, opacity, blend_mode, visibility (ascending z_order).
        assert_eq!(
            recovered.layers.len(),
            original.layers.len(),
            "layer count mismatch"
        );
        let orig_layers: Vec<_> = {
            let mut ls = original.layers.clone();
            ls.sort_by_key(|l| l.z_order);
            ls.into_iter()
                .map(|l| (l.name.clone(), l.opacity, l.blend_mode, l.visible))
                .collect()
        };
        let recv_layers: Vec<_> = {
            let mut ls = recovered.layers.clone();
            ls.sort_by_key(|l| l.z_order);
            ls.into_iter()
                .map(|l| (l.name.clone(), l.opacity, l.blend_mode, l.visible))
                .collect()
        };
        for (o, r) in orig_layers.iter().zip(recv_layers.iter()) {
            assert_eq!(o.0, r.0, "layer name");
            assert!(
                (o.1 - r.1).abs() < 2.0 / 255.0,
                "opacity drift for '{}': {:.4} vs {:.4}",
                o.0,
                o.1,
                r.1
            );
            assert_eq!(o.2, r.2, "blend mode for '{}'", o.0);
            assert_eq!(o.3, r.3, "visibility for '{}'", o.0);
        }

        // Tags.
        assert_eq!(
            recovered.tags.len(),
            original.tags.len(),
            "tag count mismatch"
        );
        let orig_tags: Vec<_> = original
            .tags
            .iter()
            .map(|t| (t.name.as_str(), t.from_frame, t.to_frame, t.direction))
            .collect();
        let recv_tags: Vec<_> = recovered
            .tags
            .iter()
            .map(|t| (t.name.as_str(), t.from_frame, t.to_frame, t.direction))
            .collect();
        assert_eq!(orig_tags, recv_tags, "tag mismatch");

        // Pixel content — frame 0, layer 0 ("Bottom").
        let bottom_recv = recovered
            .layers
            .iter()
            .find(|l| l.name == "Bottom")
            .expect("Bottom layer missing in recovered doc");
        let frame0_recv = &recovered.frames[0];
        let cel_a0 = recovered
            .cels
            .iter()
            .find(|c| c.frame_id == frame0_recv.id && c.layer_id == bottom_recv.id)
            .expect("cel (frame0, Bottom) missing");
        assert_eq!(
            cel_a0.buffer.get(0, 0),
            Some([255, 0, 0, 255]),
            "pixel (0,0) of Bottom@frame0 should be red"
        );
        assert_eq!(
            cel_a0.buffer.get(1, 0),
            Some([200, 100, 0, 200]),
            "pixel (1,0) of Bottom@frame0 mismatch"
        );

        // Frame 1, layer "Bottom" — linked to frame 0 in the written file;
        // asefile resolves the link so pixels must equal frame 0.
        let frame1_recv = &recovered.frames[1];
        let cel_a1 = recovered
            .cels
            .iter()
            .find(|c| c.frame_id == frame1_recv.id && c.layer_id == bottom_recv.id)
            .expect("cel (frame1, Bottom) missing");
        assert_eq!(
            cel_a1.buffer.get(0, 0),
            Some([255, 0, 0, 255]),
            "linked cel (frame1, Bottom) pixel (0,0) must equal frame0"
        );

        // Frame 0, layer "Top" — blue pixel.
        let top_recv = recovered
            .layers
            .iter()
            .find(|l| l.name == "Top")
            .expect("Top layer missing");
        let cel_b0 = recovered
            .cels
            .iter()
            .find(|c| c.frame_id == frame0_recv.id && c.layer_id == top_recv.id)
            .expect("cel (frame0, Top) missing");
        assert_eq!(
            cel_b0.buffer.get(4, 4),
            Some([0, 0, 255, 255]),
            "pixel (4,4) of Top@frame0 should be blue"
        );
    }

    #[test]
    fn test_aseprite_palette_round_trip() {
        let original = make_doc();

        let mut buf = Vec::new();
        write_aseprite(&original, &mut buf).expect("write failed");

        let recovered = read_aseprite(Cursor::new(&buf)).expect("read failed");

        // Palette colors must round-trip (asefile returns them as RGBA).
        assert_eq!(
            recovered.palette.colors.len(),
            original.palette.colors.len(),
            "palette entry count mismatch"
        );
        for (i, (o, r)) in original
            .palette
            .colors
            .iter()
            .zip(recovered.palette.colors.iter())
            .enumerate()
        {
            assert_eq!(o, r, "palette[{i}] mismatch");
        }
    }

    #[test]
    fn test_blend_mode_numeric_values() {
        use super::write::blend_mode_to_ase;
        assert_eq!(blend_mode_to_ase(BlendMode::Normal), 0u16);
        assert_eq!(blend_mode_to_ase(BlendMode::Multiply), 1u16);
        assert_eq!(blend_mode_to_ase(BlendMode::Screen), 2u16);
        assert_eq!(blend_mode_to_ase(BlendMode::Overlay), 3u16);
        assert_eq!(blend_mode_to_ase(BlendMode::Darken), 4u16);
        assert_eq!(blend_mode_to_ase(BlendMode::Lighten), 5u16);
        assert_eq!(blend_mode_to_ase(BlendMode::Add), 16u16);
        assert_eq!(blend_mode_to_ase(BlendMode::Subtract), 17u16);
    }
}
