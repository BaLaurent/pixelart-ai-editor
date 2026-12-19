//! Command recorder: captures a live `Command` stream into a named [`MacroDef`].
//!
//! # Usage
//! ```ignore
//! let mut rec = Recorder::new();
//! rec.start();
//! rec.push(Command::DrawPixel { .. });
//! rec.stop();
//! let macro_def = rec.into_macro("my-brush-stroke");
//! ```
//!
//! [`push`](Recorder::push) is a no-op while the recorder is stopped, so it is safe
//! to call it unconditionally from an event handler and toggle recording with
//! [`start`](Recorder::start) / [`stop`](Recorder::stop).

use drawkov_model::{Command, MacroDef};

/// Records a sequence of [`Command`]s for later replay.
///
/// Commands are captured in exact submission order regardless of whether they
/// originate from a human or an AI actor — the actor is bound at replay time
/// (see [`crate::replay::play`]).
#[derive(Debug, Default)]
pub struct Recorder {
    recording: bool,
    commands: Vec<Command>,
}

impl Recorder {
    /// Create a new recorder in the *stopped* state.
    pub fn new() -> Self {
        Recorder {
            recording: false,
            commands: Vec::new(),
        }
    }

    /// Begin capturing commands.
    ///
    /// If already recording this is a no-op.
    pub fn start(&mut self) {
        self.recording = true;
    }

    /// Stop capturing commands.
    ///
    /// Previously recorded commands are preserved; call [`into_macro`](Self::into_macro)
    /// to consume them.
    pub fn stop(&mut self) {
        self.recording = false;
    }

    /// Returns `true` if the recorder is actively capturing.
    pub fn is_recording(&self) -> bool {
        self.recording
    }

    /// Append `cmd` to the recording.
    ///
    /// **No-op** when the recorder is stopped (not yet started, or after
    /// [`stop`](Self::stop) has been called).
    pub fn push(&mut self, cmd: Command) {
        if self.recording {
            self.commands.push(cmd);
        }
    }

    /// Number of commands captured so far.
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    /// `true` when no commands have been captured.
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    /// Consume the recorder and produce a named [`MacroDef`].
    ///
    /// All commands captured while recording was active are included in the
    /// returned definition, in recorded order.  The recorder need not be stopped
    /// first; calling this while still recording simply freezes the sequence at
    /// the current point.
    pub fn into_macro(self, name: impl Into<String>) -> MacroDef {
        MacroDef {
            name: name.into(),
            commands: self.commands,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use drawkov_model::ids::{Color, Coord};
    use drawkov_model::PixelEntry;

    #[test]
    fn records_commands_in_exact_order() {
        let mut rec = Recorder::new();
        rec.start();
        rec.push(Command::DrawPixel {
            layer: None,
            layer_id: None,
            layer_name: None,
            frame: None,
            at: Coord { x: 0, y: 0 },
            color: Color::Rgba(255, 0, 0, 255),
        });
        rec.push(Command::DrawPixel {
            layer: None,
            layer_id: None,
            layer_name: None,
            frame: None,
            at: Coord { x: 1, y: 0 },
            color: Color::Rgba(0, 255, 0, 255),
        });
        rec.push(Command::DrawPixel {
            layer: None,
            layer_id: None,
            layer_name: None,
            frame: None,
            at: Coord { x: 2, y: 0 },
            color: Color::Rgba(0, 0, 255, 255),
        });
        let m = rec.into_macro("rgb-row");

        assert_eq!(m.name, "rgb-row");
        assert_eq!(m.commands.len(), 3);

        let expected_colors = [
            Color::Rgba(255, 0, 0, 255),
            Color::Rgba(0, 255, 0, 255),
            Color::Rgba(0, 0, 255, 255),
        ];
        for (i, (cmd, expected_color)) in m.commands.iter().zip(expected_colors).enumerate() {
            if let Command::DrawPixel {
                at, color, layer, ..
            } = cmd
            {
                assert_eq!(at.x, i as u32, "x coord mismatch at index {i}");
                assert_eq!(*color, expected_color, "color mismatch at index {i}");
                assert_eq!(*layer, None, "layer must be None at index {i}");
            } else {
                panic!("index {i} is not DrawPixel");
            }
        }
    }

    #[test]
    fn push_ignored_when_not_recording() {
        let mut rec = Recorder::new();
        // Before start: ignored.
        rec.push(Command::Undo);
        assert_eq!(rec.len(), 0);

        rec.start();
        rec.push(Command::Undo);
        assert_eq!(rec.len(), 1);

        rec.stop();
        // After stop: ignored.
        rec.push(Command::Redo);
        assert_eq!(rec.len(), 1);

        let m = rec.into_macro("stop-test");
        assert_eq!(m.commands.len(), 1);
        assert!(matches!(m.commands[0], Command::Undo));
    }

    #[test]
    fn into_macro_empty() {
        let rec = Recorder::new();
        let m = rec.into_macro("empty");
        assert_eq!(m.name, "empty");
        assert!(m.commands.is_empty());
    }

    #[test]
    fn start_start_is_idempotent() {
        let mut rec = Recorder::new();
        rec.start();
        rec.start(); // double-start must not corrupt state
        rec.push(Command::Undo);
        rec.stop();
        let m = rec.into_macro("idem");
        assert_eq!(m.commands.len(), 1);
    }

    #[test]
    fn set_pixels_params_preserved_exactly() {
        let mut rec = Recorder::new();
        rec.start();
        rec.push(Command::SetPixels {
            layer: Some(2),
            layer_id: None,
            layer_name: None,
            frame: None,
            pixels: vec![
                PixelEntry {
                    at: Coord { x: 5, y: 5 },
                    color: Color::Rgba(128, 64, 32, 200),
                },
                PixelEntry {
                    at: Coord { x: 6, y: 5 },
                    color: Color::Rgba(128, 64, 32, 200),
                },
            ],
        });
        let m = rec.into_macro("ai-batch");

        assert_eq!(m.commands.len(), 1);
        if let Command::SetPixels { layer, pixels, .. } = &m.commands[0] {
            assert_eq!(*layer, Some(2));
            assert_eq!(pixels.len(), 2);
            assert_eq!(pixels[0].at.x, 5);
            assert_eq!(pixels[1].at.x, 6);
            assert_eq!(pixels[0].color, Color::Rgba(128, 64, 32, 200));
        } else {
            panic!("unexpected variant");
        }
    }

    #[test]
    fn mixed_human_ai_commands_identical_in_macro() {
        // The actor is NOT part of Command; both human and AI produce the same
        // Command variants, so there is no distinction in the recorded sequence.
        let mut rec = Recorder::new();
        rec.start();
        rec.push(Command::DrawPixel {
            layer: None,
            layer_id: None,
            layer_name: None,
            frame: None,
            at: Coord { x: 0, y: 0 },
            color: Color::Rgba(1, 2, 3, 4),
        });
        // Simulate an AI command — same Command enum, same storage.
        rec.push(Command::DrawPixel {
            layer: None,
            layer_id: None,
            layer_name: None,
            frame: None,
            at: Coord { x: 1, y: 0 },
            color: Color::Rgba(5, 6, 7, 8),
        });
        let m = rec.into_macro("mixed");
        assert_eq!(m.commands.len(), 2);
    }
}
