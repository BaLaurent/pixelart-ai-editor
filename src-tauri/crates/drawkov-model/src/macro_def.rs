//! Macro definition: a named, replayable sequence of `Command`s.
//!
//! `MacroDef` is persisted by `drawkov-persistence` and played back by
//! `drawkov-macros`.  The command list is an ordered, serialised slice — macro
//! playback feeds each `Command` through `CommandSink::submit` in sequence.

use serde::{Deserialize, Serialize};

use crate::command::Command;

/// A named sequence of commands that can be recorded and replayed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MacroDef {
    /// Human-readable name shown in the macro list (must be unique per session).
    pub name: String,
    /// The recorded commands in execution order.
    pub commands: Vec<Command>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{Color, Coord};

    #[test]
    fn macro_def_serde_round_trip() {
        let m = MacroDef {
            name: "draw-cross".into(),
            commands: vec![
                Command::DrawPixel {
                    layer: None,
                    layer_id: None,
                    layer_name: None,
                    frame: None,
                    at: Coord { x: 8, y: 7 },
                    color: Color::Rgba(255, 255, 255, 255),
                },
                Command::DrawPixel {
                    layer: None,
                    layer_id: None,
                    layer_name: None,
                    frame: None,
                    at: Coord { x: 7, y: 8 },
                    color: Color::Rgba(255, 255, 255, 255),
                },
            ],
        };
        let json = serde_json::to_string(&m).unwrap();
        let m2: MacroDef = serde_json::from_str(&json).unwrap();
        assert_eq!(m2.name, "draw-cross");
        assert_eq!(m2.commands.len(), 2);
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["commands"][0]["type"], "draw_pixel");
        assert_eq!(v["commands"][0]["color"], "#ffffffff");
    }

    #[test]
    fn empty_macro_serde() {
        let m = MacroDef {
            name: "noop".into(),
            commands: vec![],
        };
        let json = serde_json::to_string(&m).unwrap();
        let m2: MacroDef = serde_json::from_str(&json).unwrap();
        assert!(m2.commands.is_empty());
    }
}
