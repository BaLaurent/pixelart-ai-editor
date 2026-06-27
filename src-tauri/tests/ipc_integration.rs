//! Integration test: drive commands through the real engine sink and verify
//! buffer changes + revision increments.
//!
//! No Tauri runtime required — we construct AppState directly and call the
//! underlying crates.

use std::sync::Arc;

use drawkov_core::{start_engine_blank, RollbackMode};
use drawkov_model::{Actor, Color, ColorMode, Command, CommandSink, Coord, DocRead, Settings};
use drawkov_persistence::Db;

fn make_db() -> Arc<Db> {
    // In-memory SQLite; the `open_in_memory` method is pub(crate) in the crate.
    // Use a temp file as a substitute for external tests.
    let tmp = tempfile::NamedTempFile::new().unwrap();
    Arc::new(Db::open(tmp.path()).unwrap())
}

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
            at: Coord { x: 0, y: 0 },
            color: Color::Rgba(1, 2, 3, 255),
        },
        None,
    )
    .unwrap();

    let after_draw = engine.snapshot().revision();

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
    sink.submit(Actor::Human, Command::DeleteLayer { layer: 1 }, None)
        .expect("delete_layer must succeed");

    let final_count = engine.snapshot().layers().len();
    assert_eq!(final_count, before, "layer count must return to original");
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
    let (engine, sink, updates) =
        start_engine_blank(8, 8, ColorMode::Rgba, None, settings.history_limit);

    // No notifications yet.
    assert!(updates.try_recv().is_err());

    sink.submit(
        Actor::Human,
        Command::DrawPixel {
            layer: None,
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
