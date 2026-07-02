//! Deterministic macro replay through a [`CommandSink`].
//!
//! [`play`] iterates the recorded command list of a [`MacroDef`] and submits
//! each entry to the provided sink in order, stopping and propagating the first
//! [`CoreError`].  The `expected_revision` field is always `None` — the macro
//! trusts the engine's current revision.  Callers that want optimistic-concurrency
//! should snapshot the revision before calling and re-read it after.

use drawkov_model::{Actor, CommandSink, CoreError, MacroDef};

/// Replay every command in `m` through `sink` as `actor`.
///
/// Commands are submitted in recorded order.  On the first `Err`, replay stops
/// immediately and the error is returned; subsequent commands are not submitted.
///
/// Returns `Ok(())` when the full sequence completes without error (including
/// when `m.commands` is empty).
pub fn play(sink: &dyn CommandSink, m: &MacroDef, actor: Actor) -> Result<(), CoreError> {
    for cmd in &m.commands {
        sink.submit(actor.clone(), cmd.clone(), None)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use drawkov_model::ids::{Color, Coord, Revision};
    use drawkov_model::{Command, MacroDef, PixelEntry, Receipt};
    use parking_lot::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering};
    use uuid::Uuid;

    // ── Test double ──────────────────────────────────────────────────────────

    /// A minimal `CommandSink` that records every submission and simulates a
    /// tiny 16×16 pixel buffer for `DrawPixel` / `SetPixels` commands.
    ///
    /// `fail_on_nth`: when `Some(n)`, the sink returns
    /// `CoreError::InvalidParams` on the `n`-th submission (0-indexed), letting
    /// tests verify that replay stops at the first error.
    struct RecordingSink {
        submitted: Mutex<Vec<(Actor, Command)>>,
        /// Flat 16×16 RGBA buffer; `None` = transparent (unset).
        buffer: Mutex<Vec<Option<Color>>>,
        revision: AtomicU64,
        fail_on_nth: Option<usize>,
    }

    impl RecordingSink {
        fn new() -> Self {
            RecordingSink {
                submitted: Mutex::new(Vec::new()),
                buffer: Mutex::new(vec![None; 16 * 16]),
                revision: AtomicU64::new(0),
                fail_on_nth: None,
            }
        }

        fn with_failure_on(n: usize) -> Self {
            RecordingSink {
                fail_on_nth: Some(n),
                ..Self::new()
            }
        }

        fn submitted_count(&self) -> usize {
            self.submitted.lock().len()
        }

        /// Read back the colour at `(x, y)` in the simulated 16×16 buffer.
        fn pixel_at(&self, x: u32, y: u32) -> Option<Color> {
            let buf = self.buffer.lock();
            buf.get((y * 16 + x) as usize).copied().flatten()
        }
    }

    // Safety: all internal state uses parking_lot::Mutex (no poisoning); AtomicU64
    // is Sync.  Both are required for `&dyn CommandSink` trait objects.
    unsafe impl Sync for RecordingSink {}
    unsafe impl Send for RecordingSink {}

    impl CommandSink for RecordingSink {
        fn submit(
            &self,
            actor: Actor,
            cmd: Command,
            _expected_revision: Option<Revision>,
        ) -> Result<Receipt, CoreError> {
            let mut log = self.submitted.lock();
            if let Some(n) = self.fail_on_nth {
                if log.len() == n {
                    return Err(CoreError::InvalidParams("injected failure".into()));
                }
            }
            // Apply draw commands to the tiny buffer.
            {
                let mut buf = self.buffer.lock();
                match &cmd {
                    Command::DrawPixel { at, color, .. } => {
                        let idx = (at.y * 16 + at.x) as usize;
                        if idx < buf.len() {
                            buf[idx] = Some(*color);
                        }
                    }
                    Command::SetPixels { pixels, .. } => {
                        for p in pixels {
                            let idx = (p.at.y * 16 + p.at.x) as usize;
                            if idx < buf.len() {
                                buf[idx] = Some(p.color);
                            }
                        }
                    }
                    _ => {}
                }
            }
            let rev = self.revision.fetch_add(1, Ordering::SeqCst) + 1;
            log.push((actor, cmd));
            Ok(Receipt {
                revision: rev,
                affected: 1,
                history_id: Uuid::new_v4(),
            })
        }
    }

    // ── Reference macro ──────────────────────────────────────────────────────

    /// Reference macro: an L-shaped 3-pixel stroke in red on a 16×16 doc.
    ///
    ///   (0,0) ■
    ///   (0,1) ■
    ///   (1,1) ■
    fn reference_macro() -> MacroDef {
        MacroDef {
            name: "l-shape-red".into(),
            commands: vec![
                Command::DrawPixel {
                    layer: None,
                    layer_id: None,
                    layer_name: None,
                    frame: None,
                    at: Coord { x: 0, y: 0 },
                    color: Color::Rgba(255, 0, 0, 255),
                },
                Command::DrawPixel {
                    layer: None,
                    layer_id: None,
                    layer_name: None,
                    frame: None,
                    at: Coord { x: 0, y: 1 },
                    color: Color::Rgba(255, 0, 0, 255),
                },
                Command::DrawPixel {
                    layer: None,
                    layer_id: None,
                    layer_name: None,
                    frame: None,
                    at: Coord { x: 1, y: 1 },
                    color: Color::Rgba(255, 0, 0, 255),
                },
            ],
        }
    }

    // ── TC-MACRO: golden replay test ─────────────────────────────────────────

    /// Play the reference macro and assert the simulated buffer matches the
    /// committed golden pattern.
    #[test]
    fn tc_macro_replay_reproduces_expected_buffer() {
        let sink = RecordingSink::new();
        let m = reference_macro();

        play(&sink, &m, Actor::Human).expect("play must succeed");

        assert_eq!(
            sink.submitted_count(),
            3,
            "all three commands must be submitted"
        );

        let red = Color::Rgba(255, 0, 0, 255);
        assert_eq!(sink.pixel_at(0, 0), Some(red), "(0,0) must be red");
        assert_eq!(sink.pixel_at(0, 1), Some(red), "(0,1) must be red");
        assert_eq!(sink.pixel_at(1, 1), Some(red), "(1,1) must be red");
        // Adjacent pixels must be untouched.
        assert_eq!(sink.pixel_at(1, 0), None, "(1,0) must be empty");
        assert_eq!(sink.pixel_at(2, 2), None, "(2,2) must be empty");
    }

    /// Replay stops at the first error; later commands must not be submitted.
    #[test]
    fn replay_stops_on_first_error() {
        // Fail on submission index 1 (the second command).
        let sink = RecordingSink::with_failure_on(1);
        let m = reference_macro();

        let err = play(&sink, &m, Actor::Human).unwrap_err();
        assert!(matches!(err, CoreError::InvalidParams(_)));
        // Only the first command got through before the error.
        assert_eq!(sink.submitted_count(), 1);
    }

    #[test]
    fn replay_empty_macro_is_ok() {
        let sink = RecordingSink::new();
        let m = MacroDef {
            name: "noop".into(),
            commands: vec![],
        };
        play(&sink, &m, Actor::Ai("test-client".into())).expect("empty replay must succeed");
        assert_eq!(sink.submitted_count(), 0);
    }

    /// Every command must reach the sink attributed to the actor passed to `play`.
    #[test]
    fn actor_propagated_to_all_commands() {
        let sink = RecordingSink::new();
        let m = reference_macro();
        let actor = Actor::Ai("painter-bot".into());

        play(&sink, &m, actor.clone()).unwrap();

        let log = sink.submitted.lock();
        assert_eq!(log.len(), 3);
        for (a, _) in log.iter() {
            assert_eq!(a, &actor, "actor must match on every submission");
        }
    }

    /// TC-MACRO variant: `SetPixels` batch — buffer reflects all entries.
    #[test]
    fn tc_macro_set_pixels_batch() {
        let sink = RecordingSink::new();
        let m = MacroDef {
            name: "batch-blue".into(),
            commands: vec![Command::SetPixels {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                pixels: vec![
                    PixelEntry {
                        at: Coord { x: 3, y: 3 },
                        color: Color::Rgba(0, 0, 255, 255),
                    },
                    PixelEntry {
                        at: Coord { x: 4, y: 4 },
                        color: Color::Rgba(0, 0, 255, 255),
                    },
                ],
            }],
        };
        play(&sink, &m, Actor::Human).unwrap();

        let blue = Color::Rgba(0, 0, 255, 255);
        assert_eq!(sink.pixel_at(3, 3), Some(blue));
        assert_eq!(sink.pixel_at(4, 4), Some(blue));
        assert_eq!(sink.pixel_at(0, 0), None, "untouched pixel must be empty");
    }

    /// Fail on the very first command (index 0): nothing goes through.
    #[test]
    fn replay_fails_on_first_command() {
        let sink = RecordingSink::with_failure_on(0);
        let m = reference_macro();
        let err = play(&sink, &m, Actor::Human).unwrap_err();
        assert!(matches!(err, CoreError::InvalidParams(_)));
        assert_eq!(sink.submitted_count(), 0);
    }
}
