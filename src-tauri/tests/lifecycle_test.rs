//! Integration test: auto-save recovery file and panic rollback.

use std::sync::Arc;

use arc_swap::ArcSwap;
use drawkov_core::{start_engine_blank, RollbackMode};
use drawkov_format_native::read_drawkov;
use drawkov_model::{Actor, Color, ColorMode, Command, CommandSink, Coord, DocRead, Settings};

use drawkov_lib::lifecycle::write_recovery;
use drawkov_lib::state::EngineHandles;

/// Verify that a crash (process kill simulation) leaves a restorable recovery file.
///
/// We simulate a "kill" by writing the recovery file without a clean cleanup.
/// The test then reads it back and verifies the document round-trips correctly.
#[test]
fn recovery_file_survives_simulated_crash() {
    let tmp_dir = tempfile::tempdir().unwrap();
    let recovery_path = tmp_dir.path().join("recovery.drawkov");

    let settings = Settings::default();
    let (engine, sink, _updates) =
        start_engine_blank(16, 16, ColorMode::Rgba, None, settings.history_limit);

    // Draw a pixel so the document is non-trivial.
    sink.submit(
        Actor::Human,
        Command::DrawPixel {
            layer_id: None,
            layer_name: None,
            layer: None,
            frame: None,
            at: Coord { x: 3, y: 4 },
            color: Color::Rgba(100, 150, 200, 255),
        },
        None,
    )
    .unwrap();

    let handles = Arc::new(ArcSwap::new(Arc::new(EngineHandles { engine, sink })));

    // Write the recovery file (simulates what the autosave task does).
    write_recovery(&handles, &recovery_path);

    assert!(
        recovery_path.exists(),
        "recovery file must exist after write"
    );

    // Read it back and check the pixel survived.
    let doc = read_drawkov(&recovery_path).expect("recovery file must be readable");

    // The pixel we drew should be in the document.
    assert_eq!(doc.width, 16);
    assert_eq!(doc.height, 16);

    // Verify the pixel is in the cel buffer.
    let has_pixel = doc
        .cels
        .iter()
        .any(|cel| cel.buffer.get(3, 4) == Some([100, 150, 200, 255]));
    assert!(has_pixel, "drawn pixel must survive recovery round-trip");
}

/// Verify that panic rollback reverts AI patches deterministically.
#[test]
fn panic_reverts_ai_patches_deterministically() {
    let settings = Settings::default();
    let (engine, sink, _updates) =
        start_engine_blank(16, 16, ColorMode::Rgba, None, settings.history_limit);

    // Human patch.
    sink.submit(
        Actor::Human,
        Command::DrawPixel {
            layer_id: None,
            layer_name: None,
            layer: None,
            frame: None,
            at: Coord { x: 0, y: 0 },
            color: Color::Rgba(255, 0, 0, 255),
        },
        None,
    )
    .unwrap();

    // AI patch.
    let ai = "panic-test-client".to_string();
    sink.submit(
        Actor::Ai(ai.clone()),
        Command::DrawPixel {
            layer_id: None,
            layer_name: None,
            layer: None,
            frame: None,
            at: Coord { x: 8, y: 8 },
            color: Color::Rgba(0, 255, 0, 255),
        },
        None,
    )
    .unwrap();

    // Verify before rollback.
    {
        let snap = engine.snapshot();
        let ai_px = snap.get_pixels(8, 8, 1, 1).unwrap();
        assert_eq!(
            ai_px,
            vec![Color::Rgba(0, 255, 0, 255)],
            "AI pixel must be set before rollback"
        );
    }

    // Panic rollback.
    sink.rollback_actor(Actor::Ai(ai), RollbackMode::Aggressive);

    // Verify after rollback: AI patch gone, human patch intact.
    let snap = engine.snapshot();
    let ai_px = snap.get_pixels(8, 8, 1, 1).unwrap();
    assert!(
        ai_px.is_empty() || ai_px[0] == Color::Rgba(0, 0, 0, 0),
        "AI pixel must be reverted: {ai_px:?}"
    );

    let human_px = snap.get_pixels(0, 0, 1, 1).unwrap();
    assert_eq!(
        human_px,
        vec![Color::Rgba(255, 0, 0, 255)],
        "human pixel must survive rollback"
    );
}

/// Verify that has_recovery_slot and clear_recovery_slot work correctly.
#[test]
fn recovery_slot_detection_and_clearing() {
    let tmp_dir = tempfile::tempdir().unwrap();
    let path = tmp_dir.path().join("recovery.drawkov");

    assert!(
        !drawkov_lib::lifecycle::has_recovery_slot(&path),
        "slot must not exist initially"
    );

    // Create the file.
    std::fs::write(&path, b"placeholder").unwrap();
    assert!(
        drawkov_lib::lifecycle::has_recovery_slot(&path),
        "slot must exist after creation"
    );

    // Clear it.
    drawkov_lib::lifecycle::clear_recovery_slot(&path);
    assert!(
        !drawkov_lib::lifecycle::has_recovery_slot(&path),
        "slot must be gone after clear"
    );
}
