//! Integration test: drive commands through the real engine sink and verify
//! buffer changes + revision increments.
//!
//! No Tauri runtime required — we construct AppState directly and call the
//! underlying crates.

use drawkov_core::{start_engine_blank, RollbackMode};
use drawkov_model::{
    Actor, Color, ColorMode, Command, CommandSink, Coord, DocRead, PixelBuffer, Settings,
};

/// Verify that draw_pixel advances the revision and sets the pixel.
#[test]
fn draw_pixel_increments_revision_and_sets_pixel() {
    let settings = Settings::default();
    let (engine, sink, _updates) =
        start_engine_blank(16, 16, ColorMode::Rgba, None, settings.history_limit);

    let rev0 = engine.snapshot().revision();

    let receipt = sink
        .submit(
            Actor::Human,
            Command::DrawPixel {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                at: Coord { x: 3, y: 7 },
                color: Color::Rgba(255, 0, 128, 255),
            },
            None,
        )
        .expect("draw_pixel must succeed");

    assert!(receipt.revision > rev0, "revision must advance");
    assert_eq!(receipt.affected, 1, "exactly one pixel affected");

    // Verify pixel value through DocRead.
    let snap = engine.snapshot();
    let pixels = snap.get_pixels(3, 7, 1, 1).expect("get_pixels");
    assert_eq!(pixels, vec![Color::Rgba(255, 0, 128, 255)]);
}

/// Verify undo/redo round-trip.
#[test]
fn undo_redo_reverts_and_reapplies() {
    let settings = Settings::default();
    let (engine, sink, _updates) =
        start_engine_blank(16, 16, ColorMode::Rgba, None, settings.history_limit);

    // Draw a pixel.
    sink.submit(
        Actor::Human,
        Command::DrawPixel {
            layer: None,
            layer_id: None,
            layer_name: None,
            frame: None,
            at: Coord { x: 0, y: 0 },
            color: Color::Rgba(1, 2, 3, 255),
        },
        None,
    )
    .unwrap();

    let _after_draw = engine.snapshot().revision();

    // Undo — pixel should be gone.
    sink.submit(Actor::Human, Command::Undo, None).unwrap();
    let snap = engine.snapshot();
    let pixels = snap.get_pixels(0, 0, 1, 1).unwrap();
    // After undo the pixel is transparent → Color::Rgba(0,0,0,0) or not in the buffer.
    // The composited view returns 0-alpha for unset pixels.
    assert!(
        pixels.is_empty() || pixels[0] == Color::Rgba(0, 0, 0, 0),
        "pixel must be transparent after undo: {pixels:?}"
    );

    // Redo — pixel should be back.
    sink.submit(Actor::Human, Command::Redo, None).unwrap();
    let snap2 = engine.snapshot();
    let pixels2 = snap2.get_pixels(0, 0, 1, 1).unwrap();
    assert_eq!(
        pixels2,
        vec![Color::Rgba(1, 2, 3, 255)],
        "pixel must be restored after redo"
    );
}

/// Verify a metadata command reports a non-zero `affected` count, and that the
/// same count is reported consistently across do / undo / redo (the core
/// guarantee of the "affected = units affected" semantics).
#[test]
fn metadata_command_affected_is_consistent_across_do_undo_redo() {
    let settings = Settings::default();
    let (_engine, sink, _updates) =
        start_engine_blank(8, 8, ColorMode::Rgba, None, settings.history_limit);

    // Do: a pure-metadata command must report 1 affected unit (not 0).
    let do_receipt = sink
        .submit(
            Actor::Human,
            Command::NewLayer {
                name: Some("Meta".into()),
                above: None,
            },
            None,
        )
        .expect("new_layer must succeed");
    assert_eq!(
        do_receipt.affected, 1,
        "metadata command must report 1 affected unit on do, not 0"
    );

    // Undo must report the same count, not 0 (was the misleading-signal bug).
    let undo_receipt = sink
        .submit(Actor::Human, Command::Undo, None)
        .expect("undo must succeed");
    assert_eq!(
        undo_receipt.affected, 1,
        "undo of a metadata command must report the same affected count"
    );

    // Redo must also report the same count.
    let redo_receipt = sink
        .submit(Actor::Human, Command::Redo, None)
        .expect("redo must succeed");
    assert_eq!(
        redo_receipt.affected, 1,
        "redo of a metadata command must report the same affected count"
    );
}

/// Verify layer commands affect layer count.
#[test]
fn new_layer_and_delete_layer_change_count() {
    let settings = Settings::default();
    let (engine, sink, _updates) =
        start_engine_blank(8, 8, ColorMode::Rgba, None, settings.history_limit);

    let before = engine.snapshot().layers().len();

    sink.submit(
        Actor::Human,
        Command::NewLayer {
            name: Some("Layer 2".into()),
            above: None,
        },
        None,
    )
    .expect("new_layer must succeed");

    let after = engine.snapshot().layers().len();
    assert_eq!(after, before + 1, "layer count must increase");

    // Delete the newly added layer (index 1).
    sink.submit(
        Actor::Human,
        Command::DeleteLayer {
            layer: None,
            layer_id: None,
            layer_name: Some("Layer 2".into()),
        },
        None,
    )
    .expect("delete_layer must succeed");

    let final_count = engine.snapshot().layers().len();
    assert_eq!(final_count, before, "layer count must return to original");
}

/// Verify ImportLayer adds a filled top layer that a single undo removes.
#[test]
fn import_layer_adds_filled_layer_and_undo_removes_it() {
    let settings = Settings::default();
    let (engine, sink, _updates) =
        start_engine_blank(8, 8, ColorMode::Rgba, None, settings.history_limit);

    let before = engine.snapshot().layers().len();

    let mut buffer = PixelBuffer::new(8, 8);
    buffer.set(2, 2, [12, 34, 56, 255]);
    buffer.set(5, 6, [200, 100, 50, 255]);

    let receipt = sink
        .submit(
            Actor::Human,
            Command::ImportLayer {
                name: Some("ref".into()),
                above: None,
                frame: None,
                buffer,
            },
            None,
        )
        .expect("import_layer must succeed");
    assert_eq!(receipt.affected, 2, "affected = non-empty pixel count");

    let snap = engine.snapshot();
    assert_eq!(snap.layers().len(), before + 1, "layer added");
    let doc = snap.document();
    let new_layer_id = doc.layers[doc.layers.len() - 1].id;
    let cel = doc
        .cels
        .iter()
        .find(|c| c.layer_id == new_layer_id)
        .expect("new layer cel");
    assert_eq!(cel.buffer.get(2, 2), Some([12, 34, 56, 255]));
    assert_eq!(cel.buffer.get(5, 6), Some([200, 100, 50, 255]));
    drop(snap);

    // One undo removes the entire imported layer.
    sink.submit(Actor::Human, Command::Undo, None)
        .expect("undo must succeed");
    assert_eq!(
        engine.snapshot().layers().len(),
        before,
        "single undo removes the imported layer"
    );
}

/// Verify AI rollback reverts AI patches while preserving human patches.
#[test]
fn ai_panic_rollback_reverts_ai_patches() {
    let settings = Settings::default();
    let (engine, sink, _updates) =
        start_engine_blank(16, 16, ColorMode::Rgba, None, settings.history_limit);

    // Human draws a pixel.
    sink.submit(
        Actor::Human,
        Command::DrawPixel {
            layer: None,
            layer_id: None,
            layer_name: None,
            frame: None,
            at: Coord { x: 0, y: 0 },
            color: Color::Rgba(255, 0, 0, 255),
        },
        None,
    )
    .unwrap();

    // AI draws another pixel.
    let ai_id = "test-client-1".to_string();
    sink.submit(
        Actor::Ai(ai_id.clone()),
        Command::DrawPixel {
            layer: None,
            layer_id: None,
            layer_name: None,
            frame: None,
            at: Coord { x: 5, y: 5 },
            color: Color::Rgba(0, 255, 0, 255),
        },
        None,
    )
    .unwrap();

    // Confirm both pixels are set.
    {
        let snap = engine.snapshot();
        let p0 = snap.get_pixels(0, 0, 1, 1).unwrap();
        let p5 = snap.get_pixels(5, 5, 1, 1).unwrap();
        assert_eq!(p0, vec![Color::Rgba(255, 0, 0, 255)]);
        assert_eq!(p5, vec![Color::Rgba(0, 255, 0, 255)]);
    }

    // Panic rollback for the AI client.
    sink.rollback_actor(Actor::Ai(ai_id), RollbackMode::Aggressive);

    // AI pixel should be gone; human pixel should remain.
    let snap = engine.snapshot();
    let p5 = snap.get_pixels(5, 5, 1, 1).unwrap();
    assert!(
        p5.is_empty() || p5[0] == Color::Rgba(0, 0, 0, 0),
        "AI pixel must be reverted: {p5:?}"
    );

    let p0 = snap.get_pixels(0, 0, 1, 1).unwrap();
    assert_eq!(
        p0,
        vec![Color::Rgba(255, 0, 0, 255)],
        "human pixel must be preserved"
    );
}

/// Verify the update channel receives notifications after each command.
#[test]
fn update_channel_receives_notification() {
    let settings = Settings::default();
    let (_engine, sink, updates) =
        start_engine_blank(8, 8, ColorMode::Rgba, None, settings.history_limit);

    // No notifications yet.
    assert!(updates.try_recv().is_err());

    sink.submit(
        Actor::Human,
        Command::DrawPixel {
            layer: None,
            layer_id: None,
            layer_name: None,
            frame: None,
            at: Coord { x: 1, y: 1 },
            color: Color::Rgba(10, 20, 30, 255),
        },
        None,
    )
    .unwrap();

    // Should have exactly one notification.
    let notif = updates
        .try_recv()
        .expect("must receive update notification");
    assert!(
        notif.revision > 0,
        "notification must carry positive revision"
    );
}

/// The frontend sends every mutation as a JSON `Command` through `submit_command`.
/// Verify the exact wire payload the pencil tool emits deserializes into the
/// `Command` enum and applies to the engine.  This is the path that was broken
/// when `submit_command` was missing: clicks produced commands that hit no
/// backend handler.
#[test]
fn frontend_wire_payload_deserializes_and_applies() {
    let settings = Settings::default();
    let (engine, sink, _updates) =
        start_engine_blank(16, 16, ColorMode::Rgba, None, settings.history_limit);

    // Exactly what `submitCommand({ type: 'set_pixels', ... })` serializes.
    let wire = r##"{"type":"set_pixels","layer":null,"pixels":[{"at":{"x":3,"y":7},"color":"#ff0080ff"}]}"##;
    let cmd: Command = serde_json::from_str(wire).expect("frontend payload must deserialize");

    let receipt = sink
        .submit(Actor::Human, cmd, None)
        .expect("dispatched command must apply");
    assert_eq!(receipt.affected, 1, "one pixel affected");

    let snap = engine.snapshot();
    let pixels = snap.get_pixels(3, 7, 1, 1).expect("get_pixels");
    assert_eq!(pixels, vec![Color::Rgba(255, 0, 128, 255)]);
}

// ── Selection: mask-based constraint + actions ───────────────────────────────

/// A draw spanning in/out of the selection only paints inside it.
#[test]
fn selection_constrains_drawing() {
    let settings = Settings::default();
    let (engine, sink, _u) =
        start_engine_blank(16, 16, ColorMode::Rgba, None, settings.history_limit);

    sink.submit(
        Actor::Human,
        Command::SelectRegion {
            layer: None,
            layer_id: None,
            layer_name: None,
            from: Coord { x: 2, y: 2 },
            to: Coord { x: 5, y: 5 },
        },
        None,
    )
    .unwrap();

    // Draw a full-width line across row y=3.
    sink.submit(
        Actor::Human,
        Command::DrawLine {
            layer: None,
            layer_id: None,
            layer_name: None,
            frame: None,
            from: Coord { x: 0, y: 3 },
            to: Coord { x: 15, y: 3 },
            color: Color::Rgba(255, 0, 0, 255),
        },
        None,
    )
    .unwrap();

    let snap = engine.snapshot();
    for x in 2..=5 {
        assert_eq!(
            snap.get_pixels(x, 3, 1, 1).unwrap(),
            vec![Color::Rgba(255, 0, 0, 255)],
            "x={x} inside selection must be painted"
        );
    }
    for x in [0u32, 1, 6, 15] {
        let p = snap.get_pixels(x, 3, 1, 1).unwrap();
        assert!(
            p.is_empty() || p[0] == Color::Rgba(0, 0, 0, 0),
            "x={x} outside selection must stay clear: {p:?}"
        );
    }
}

/// A freeform mask constrains drawing to exactly the masked pixels.
#[test]
fn freeform_mask_constrains_drawing() {
    let settings = Settings::default();
    let (engine, sink, _u) =
        start_engine_blank(16, 16, ColorMode::Rgba, None, settings.history_limit);

    sink.submit(
        Actor::Human,
        Command::SelectMask {
            layer: None,
            layer_id: None,
            layer_name: None,
            pixels: vec![Coord { x: 4, y: 4 }, Coord { x: 5, y: 4 }],
        },
        None,
    )
    .unwrap();

    sink.submit(
        Actor::Human,
        Command::DrawRect {
            layer: None,
            layer_id: None,
            layer_name: None,
            frame: None,
            from: Coord { x: 0, y: 0 },
            to: Coord { x: 15, y: 15 },
            color: Color::Rgba(0, 255, 0, 255),
            filled: true,
        },
        None,
    )
    .unwrap();

    let snap = engine.snapshot();
    assert_eq!(
        snap.get_pixels(4, 4, 1, 1).unwrap(),
        vec![Color::Rgba(0, 255, 0, 255)]
    );
    assert_eq!(
        snap.get_pixels(5, 4, 1, 1).unwrap(),
        vec![Color::Rgba(0, 255, 0, 255)]
    );
    let other = snap.get_pixels(0, 0, 1, 1).unwrap();
    assert!(
        other.is_empty() || other[0] == Color::Rgba(0, 0, 0, 0),
        "unmasked pixel must stay clear: {other:?}"
    );
}

/// Clearing the selection lifts the drawing constraint.
#[test]
fn clear_selection_lifts_constraint() {
    let settings = Settings::default();
    let (engine, sink, _u) =
        start_engine_blank(16, 16, ColorMode::Rgba, None, settings.history_limit);

    sink.submit(
        Actor::Human,
        Command::SelectRegion {
            layer: None,
            layer_id: None,
            layer_name: None,
            from: Coord { x: 0, y: 0 },
            to: Coord { x: 0, y: 0 },
        },
        None,
    )
    .unwrap();
    sink.submit(Actor::Human, Command::ClearSelection, None)
        .unwrap();

    sink.submit(
        Actor::Human,
        Command::DrawPixel {
            layer: None,
            layer_id: None,
            layer_name: None,
            frame: None,
            at: Coord { x: 9, y: 9 },
            color: Color::Rgba(1, 2, 3, 255),
        },
        None,
    )
    .unwrap();

    let snap = engine.snapshot();
    assert_eq!(
        snap.get_pixels(9, 9, 1, 1).unwrap(),
        vec![Color::Rgba(1, 2, 3, 255)]
    );
}

/// Copy a selection then paste it at a new location.
#[test]
fn copy_then_paste_round_trip() {
    let settings = Settings::default();
    let (engine, sink, _u) =
        start_engine_blank(16, 16, ColorMode::Rgba, None, settings.history_limit);

    sink.submit(
        Actor::Human,
        Command::DrawPixel {
            layer: None,
            layer_id: None,
            layer_name: None,
            frame: None,
            at: Coord { x: 1, y: 1 },
            color: Color::Rgba(7, 8, 9, 255),
        },
        None,
    )
    .unwrap();
    sink.submit(
        Actor::Human,
        Command::SelectRegion {
            layer: None,
            layer_id: None,
            layer_name: None,
            from: Coord { x: 1, y: 1 },
            to: Coord { x: 1, y: 1 },
        },
        None,
    )
    .unwrap();
    sink.submit(Actor::Human, Command::Copy, None).unwrap();
    sink.submit(
        Actor::Human,
        Command::Paste {
            at: Some(Coord { x: 10, y: 10 }),
            layer: None,
            layer_id: None,
            layer_name: None,
        },
        None,
    )
    .unwrap();

    let snap = engine.snapshot();
    assert_eq!(
        snap.get_pixels(10, 10, 1, 1).unwrap(),
        vec![Color::Rgba(7, 8, 9, 255)]
    );
    assert_eq!(
        snap.get_pixels(1, 1, 1, 1).unwrap(),
        vec![Color::Rgba(7, 8, 9, 255)]
    );
}
