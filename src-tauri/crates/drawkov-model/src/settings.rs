//! Application settings data transfer object.
//!
//! `Settings` is persisted to disk by `drawkov-persistence` and loaded by the
//! app-shell on startup.  All fields have sensible defaults so a missing settings
//! file does not prevent the application from launching.

use serde::{Deserialize, Serialize};

/// Whether the MCP server binds to a random port or a fixed one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PortMode {
    /// OS picks an ephemeral port (default; reduces firewall friction).
    Random,
    /// Bind to a specific port number.
    Fixed(u16),
}

/// Controls how much pixel feedback the MCP layer includes in tool responses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackVerbosity {
    /// Return only the bounding box of the dirty region.
    Region,
    /// Return the full updated canvas as a flat pixel array.
    Full,
    /// Return only the changed pixels (sparse diff).
    Diff,
}

/// Default onion-skin configuration stored in settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OnionSkinDefaults {
    pub enabled: bool,
    /// Number of preceding and following frames to display as ghosts.
    pub count: u32,
    /// Ghost opacity in \[0.0, 1.0\].
    pub opacity: f32,
}

/// Persistent application settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Controls the MCP server's listening port.
    pub port_mode: PortMode,
    /// How often to auto-save the document (in seconds). 0 = disabled.
    pub autosave_interval_secs: u32,
    /// How much pixel data to include in MCP tool response feedback.
    pub feedback_verbosity: FeedbackVerbosity,
    /// Default onion-skin parameters for new sessions.
    pub default_onion: OnionSkinDefaults,
    /// Maximum number of undo steps retained per actor.
    pub history_limit: usize,
    /// Whether the user has acknowledged the privacy notice.
    #[serde(default)]
    pub privacy_acked: bool,
    /// User keyboard-shortcut overrides: action id -> canonical key string.
    /// Empty by default (built-in defaults apply); only overrides are stored.
    #[serde(default)]
    pub keybindings: std::collections::BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            // Fixed by default so the MCP endpoint URL is stable across launches
            // (a changing port breaks the operator's saved client configuration).
            port_mode: PortMode::Fixed(33135),
            autosave_interval_secs: 300, // 5 minutes
            feedback_verbosity: FeedbackVerbosity::Region,
            default_onion: OnionSkinDefaults {
                enabled: false,
                count: 2,
                opacity: 0.5,
            },
            history_limit: 100,
            privacy_acked: false,
            keybindings: std::collections::BTreeMap::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_default_round_trip() {
        let s = Settings::default();
        let json = serde_json::to_string(&s).unwrap();
        let s2: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(s, s2);
    }

    #[test]
    fn port_mode_fixed_serde() {
        let pm = PortMode::Fixed(8080);
        let json = serde_json::to_string(&pm).unwrap();
        let pm2: PortMode = serde_json::from_str(&json).unwrap();
        assert_eq!(pm, pm2);
    }

    #[test]
    fn feedback_verbosity_snake_case() {
        assert_eq!(
            serde_json::to_string(&FeedbackVerbosity::Region).unwrap(),
            r#""region""#
        );
        assert_eq!(
            serde_json::to_string(&FeedbackVerbosity::Full).unwrap(),
            r#""full""#
        );
        assert_eq!(
            serde_json::to_string(&FeedbackVerbosity::Diff).unwrap(),
            r#""diff""#
        );
    }

    #[test]
    fn default_port_mode_is_fixed_33135() {
        assert_eq!(Settings::default().port_mode, PortMode::Fixed(33135));
    }

    #[test]
    fn deserializes_persisted_fixed_port_settings() {
        // The exact JSON shape persisted in the settings KV store; a fixed port
        // must round-trip so the MCP server binds the stable port on startup.
        let json = r#"{"port_mode":{"fixed":33135},"autosave_interval_secs":300,"feedback_verbosity":"region","default_onion":{"enabled":false,"count":2,"opacity":0.5},"history_limit":100,"privacy_acked":true}"#;
        let s: Settings = serde_json::from_str(json).unwrap();
        assert_eq!(s.port_mode, PortMode::Fixed(33135));
    }

    #[test]
    fn default_history_limit_is_nonzero() {
        assert!(Settings::default().history_limit > 0);
    }

    #[test]
    fn keybindings_default_empty_and_round_trip() {
        let mut s = Settings::default();
        assert!(s.keybindings.is_empty());
        s.keybindings.insert("tool.eraser".into(), "X".into());
        let json = serde_json::to_string(&s).unwrap();
        let s2: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(s, s2);
        assert_eq!(
            s2.keybindings.get("tool.eraser").map(String::as_str),
            Some("X")
        );
    }

    #[test]
    fn legacy_settings_without_keybindings_default_empty() {
        // Settings persisted before this field existed must still load, with an
        // empty keybindings map (built-in defaults apply).
        let json = r#"{"port_mode":{"fixed":33135},"autosave_interval_secs":300,"feedback_verbosity":"region","default_onion":{"enabled":false,"count":2,"opacity":0.5},"history_limit":100,"privacy_acked":true}"#;
        let s: Settings = serde_json::from_str(json).unwrap();
        assert!(s.keybindings.is_empty());
    }
}
