//! Data-driven key, mouse, and gamepad action bindings shared by desktop and web.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use winit::keyboard::KeyCode;

const DEFAULT_DEADZONE: f32 = 0.25;

/// Logical game actions that can be bound to keyboard, mouse, or gamepad inputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    MoveLeft,
    MoveRight,
    MoveDown,
    MoveUp,
    Action,
    Start,
    Back,
    Secondary,
    Run,
    Interact,
    Sleep,
    ShoulderLeft,
    ShoulderRight,
}

/// Platform-independent mouse button identifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

/// Platform-independent standard gamepad button identifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PadButton {
    South,
    East,
    West,
    North,
    DPadUp,
    DPadDown,
    DPadLeft,
    DPadRight,
    LeftBumper,
    RightBumper,
    LeftTrigger,
    RightTrigger,
    Start,
    Select,
    LeftThumb,
    RightThumb,
}

/// A single physical input source bound to an `Action`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InputSource {
    Key(KeyCode),
    Mouse(MouseButton),
    Pad(PadButton),
}

/// Errors returned while loading, parsing, or editing an `ActionMap`.
#[derive(thiserror::Error, Debug)]
pub enum BindingsError {
    #[error("failed to read bindings file: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid bindings config: {0}")]
    Parse(String),
    #[error("player index {player} out of range (expected 0..4)")]
    InvalidPlayer { player: usize },
    #[error("player {player} action {action:?}: invalid input source {token:?}")]
    InvalidSource {
        player: usize,
        action: Action,
        token: String,
    },
    #[error("invalid deadzone {0}: must be finite and in 0.0..1.0")]
    InvalidDeadzone(f32),
}

const KEYS: &[(&str, KeyCode)] = &[
    ("KeyA", KeyCode::KeyA),
    ("KeyB", KeyCode::KeyB),
    ("KeyC", KeyCode::KeyC),
    ("KeyD", KeyCode::KeyD),
    ("KeyE", KeyCode::KeyE),
    ("KeyF", KeyCode::KeyF),
    ("KeyG", KeyCode::KeyG),
    ("KeyH", KeyCode::KeyH),
    ("KeyI", KeyCode::KeyI),
    ("KeyJ", KeyCode::KeyJ),
    ("KeyK", KeyCode::KeyK),
    ("KeyL", KeyCode::KeyL),
    ("KeyM", KeyCode::KeyM),
    ("KeyN", KeyCode::KeyN),
    ("KeyO", KeyCode::KeyO),
    ("KeyP", KeyCode::KeyP),
    ("KeyQ", KeyCode::KeyQ),
    ("KeyR", KeyCode::KeyR),
    ("KeyS", KeyCode::KeyS),
    ("KeyT", KeyCode::KeyT),
    ("KeyU", KeyCode::KeyU),
    ("KeyV", KeyCode::KeyV),
    ("KeyW", KeyCode::KeyW),
    ("KeyX", KeyCode::KeyX),
    ("KeyY", KeyCode::KeyY),
    ("KeyZ", KeyCode::KeyZ),
    ("Digit0", KeyCode::Digit0),
    ("Digit1", KeyCode::Digit1),
    ("Digit2", KeyCode::Digit2),
    ("Digit3", KeyCode::Digit3),
    ("Digit4", KeyCode::Digit4),
    ("Digit5", KeyCode::Digit5),
    ("Digit6", KeyCode::Digit6),
    ("Digit7", KeyCode::Digit7),
    ("Digit8", KeyCode::Digit8),
    ("Digit9", KeyCode::Digit9),
    ("ArrowUp", KeyCode::ArrowUp),
    ("ArrowDown", KeyCode::ArrowDown),
    ("ArrowLeft", KeyCode::ArrowLeft),
    ("ArrowRight", KeyCode::ArrowRight),
    ("Space", KeyCode::Space),
    ("Enter", KeyCode::Enter),
    ("NumpadEnter", KeyCode::NumpadEnter),
    ("Escape", KeyCode::Escape),
    ("Backspace", KeyCode::Backspace),
    ("Tab", KeyCode::Tab),
    ("ShiftLeft", KeyCode::ShiftLeft),
    ("ShiftRight", KeyCode::ShiftRight),
    ("ControlLeft", KeyCode::ControlLeft),
    ("ControlRight", KeyCode::ControlRight),
    ("AltLeft", KeyCode::AltLeft),
    ("AltRight", KeyCode::AltRight),
    ("Slash", KeyCode::Slash),
    ("Period", KeyCode::Period),
    ("Comma", KeyCode::Comma),
    ("Semicolon", KeyCode::Semicolon),
    ("Quote", KeyCode::Quote),
    ("BracketLeft", KeyCode::BracketLeft),
    ("BracketRight", KeyCode::BracketRight),
    ("Minus", KeyCode::Minus),
    ("Equal", KeyCode::Equal),
    ("Backquote", KeyCode::Backquote),
    ("Backslash", KeyCode::Backslash),
    ("Numpad0", KeyCode::Numpad0),
    ("Numpad1", KeyCode::Numpad1),
    ("Numpad2", KeyCode::Numpad2),
    ("Numpad3", KeyCode::Numpad3),
    ("Numpad4", KeyCode::Numpad4),
    ("Numpad5", KeyCode::Numpad5),
    ("Numpad6", KeyCode::Numpad6),
    ("Numpad7", KeyCode::Numpad7),
    ("Numpad8", KeyCode::Numpad8),
    ("Numpad9", KeyCode::Numpad9),
    ("F1", KeyCode::F1),
    ("F2", KeyCode::F2),
    ("F3", KeyCode::F3),
    ("F4", KeyCode::F4),
    ("F5", KeyCode::F5),
    ("F6", KeyCode::F6),
    ("F7", KeyCode::F7),
    ("F8", KeyCode::F8),
    ("F9", KeyCode::F9),
    ("F10", KeyCode::F10),
    ("F11", KeyCode::F11),
    ("F12", KeyCode::F12),
];

const MOUSE_BUTTONS: &[(&str, MouseButton)] = &[
    ("Left", MouseButton::Left),
    ("Right", MouseButton::Right),
    ("Middle", MouseButton::Middle),
];

const PAD_BUTTONS: &[(&str, PadButton)] = &[
    ("South", PadButton::South),
    ("East", PadButton::East),
    ("West", PadButton::West),
    ("North", PadButton::North),
    ("DPadUp", PadButton::DPadUp),
    ("DPadDown", PadButton::DPadDown),
    ("DPadLeft", PadButton::DPadLeft),
    ("DPadRight", PadButton::DPadRight),
    ("LeftBumper", PadButton::LeftBumper),
    ("RightBumper", PadButton::RightBumper),
    ("LeftTrigger", PadButton::LeftTrigger),
    ("RightTrigger", PadButton::RightTrigger),
    ("Start", PadButton::Start),
    ("Select", PadButton::Select),
    ("LeftThumb", PadButton::LeftThumb),
    ("RightThumb", PadButton::RightThumb),
];

impl InputSource {
    /// Parses a token of the form `"key:<KeyCode>"`, `"mouse:<MouseButton>"`, or `"pad:<PadButton>"`.
    pub fn parse(token: &str) -> Result<InputSource, BindingsError> {
        let Some((prefix, name)) = token.split_once(':') else {
            return Err(BindingsError::Parse(format!(
                "invalid input source {token:?}: expected key:, mouse:, or pad: prefix"
            )));
        };
        match prefix {
            "key" => KEYS
                .iter()
                .find(|&&(k, _)| k == name)
                .map(|&(_, code)| InputSource::Key(code)),
            "mouse" => MOUSE_BUTTONS
                .iter()
                .find(|&&(m, _)| m == name)
                .map(|&(_, btn)| InputSource::Mouse(btn)),
            "pad" => PAD_BUTTONS
                .iter()
                .find(|&&(p, _)| p == name)
                .map(|&(_, btn)| InputSource::Pad(btn)),
            _ => None,
        }
        .ok_or_else(|| BindingsError::Parse(format!("unknown input source {token:?}")))
    }

    /// Formats this source back into its config token string.
    pub fn format(self) -> String {
        match self {
            InputSource::Key(code) => format!("key:{code:?}"),
            InputSource::Mouse(btn) => format!("mouse:{btn:?}"),
            InputSource::Pad(btn) => format!("pad:{btn:?}"),
        }
    }
}

fn default_deadzone() -> f32 {
    DEFAULT_DEADZONE
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfigFile {
    #[serde(default = "default_deadzone")]
    deadzone: f32,
    players: Vec<BTreeMap<Action, Vec<String>>>,
}

const DEFAULT_CONFIG_JSON: &str = r#"{"deadzone":0.25,"players":[
  {"move_up":["key:KeyW","pad:DPadUp"],"move_down":["key:KeyS","pad:DPadDown"],
   "move_left":["key:KeyA","pad:DPadLeft"],"move_right":["key:KeyD","pad:DPadRight"],
   "action":["key:KeyJ","key:ShiftLeft","key:ShiftRight","mouse:Left","pad:South"],"secondary":["mouse:Right","pad:West"],
   "start":["key:Space","pad:Start"],"back":["key:Backspace","pad:Select"],
   "run":["key:ShiftLeft","pad:LeftTrigger"],"interact":["key:KeyE","pad:East"],"sleep":["key:KeyZ","pad:North"],
   "shoulder_left":["key:KeyQ","pad:LeftBumper"],"shoulder_right":["key:KeyR","pad:RightBumper"]},
  {"move_up":["key:ArrowUp","pad:DPadUp"],"move_down":["key:ArrowDown","pad:DPadDown"],
   "move_left":["key:ArrowLeft","pad:DPadLeft"],"move_right":["key:ArrowRight","pad:DPadRight"],
   "action":["key:Slash","pad:South"],"secondary":["pad:West"],
   "start":["key:Enter","key:NumpadEnter","pad:Start"],"back":["pad:Select"],
   "run":["pad:LeftTrigger"],"interact":["pad:East"],"sleep":["pad:North"],
   "shoulder_left":["pad:LeftBumper"],"shoulder_right":["pad:RightBumper"]},
  {"move_up":["pad:DPadUp"],"move_down":["pad:DPadDown"],"move_left":["pad:DPadLeft"],
   "move_right":["pad:DPadRight"],"action":["pad:South"],"secondary":["pad:West"],
   "start":["pad:Start"],"back":["pad:Select"],"run":["pad:LeftTrigger"],"interact":["pad:East"],"sleep":["pad:North"],
   "shoulder_left":["pad:LeftBumper"],"shoulder_right":["pad:RightBumper"]},
  {"move_up":["pad:DPadUp"],"move_down":["pad:DPadDown"],"move_left":["pad:DPadLeft"],
   "move_right":["pad:DPadRight"],"action":["pad:South"],"secondary":["pad:West"],
   "start":["pad:Start"],"back":["pad:Select"],"run":["pad:LeftTrigger"],"interact":["pad:East"],"sleep":["pad:North"],
   "shoulder_left":["pad:LeftBumper"],"shoulder_right":["pad:RightBumper"]}
]}"#;

/// Per-player mapping from logical `Action`s to physical `InputSource`s, plus stick deadzone.
#[derive(Clone, Debug, PartialEq)]
pub struct ActionMap {
    deadzone: f32,
    players: [BTreeMap<Action, Vec<InputSource>>; 4],
}

impl Default for ActionMap {
    fn default() -> ActionMap {
        ActionMap::from_json(DEFAULT_CONFIG_JSON).expect("built-in default bindings are valid")
    }
}

impl ActionMap {
    /// Parses an `ActionMap` from JSON text, validating player count, deadzone, and every source token.
    pub fn from_json(text: &str) -> Result<ActionMap, BindingsError> {
        let cfg: ConfigFile =
            serde_json::from_str(text).map_err(|e| BindingsError::Parse(e.to_string()))?;
        if !cfg.deadzone.is_finite() || !(0.0..1.0).contains(&cfg.deadzone) {
            return Err(BindingsError::InvalidDeadzone(cfg.deadzone));
        }
        if cfg.players.is_empty() || cfg.players.len() > 4 {
            return Err(BindingsError::Parse(format!(
                "{} players; there must be 1 to 4",
                cfg.players.len()
            )));
        }
        let mut players: [BTreeMap<Action, Vec<InputSource>>; 4] = Default::default();
        for (player, raw_map) in cfg.players.into_iter().enumerate() {
            for (action, tokens) in raw_map {
                let mut parsed = Vec::with_capacity(tokens.len());
                for token in tokens {
                    let src =
                        InputSource::parse(&token).map_err(|_| BindingsError::InvalidSource {
                            player,
                            action,
                            token,
                        })?;
                    parsed.push(src);
                }
                if !parsed.is_empty() {
                    players[player].insert(action, parsed);
                }
            }
        }
        Ok(ActionMap {
            deadzone: cfg.deadzone,
            players,
        })
    }

    /// Reads and parses an `ActionMap` from a JSON file on disk.
    pub fn from_file(path: &Path) -> Result<ActionMap, BindingsError> {
        let text = std::fs::read_to_string(path)?;
        ActionMap::from_json(&text)
    }

    /// Serializes this `ActionMap` to pretty-printed JSON.
    pub fn to_json(&self) -> Result<String, BindingsError> {
        let count = self
            .players
            .iter()
            .rposition(|m| !m.is_empty())
            .map_or(1, |idx| idx + 1);
        let players = self.players[..count]
            .iter()
            .map(|m| {
                m.iter()
                    .map(|(&action, srcs)| {
                        (action, srcs.iter().map(|s| s.format()).collect::<Vec<_>>())
                    })
                    .collect()
            })
            .collect();
        let cfg = ConfigFile {
            deadzone: self.deadzone,
            players,
        };
        serde_json::to_string_pretty(&cfg).map_err(|e| BindingsError::Parse(e.to_string()))
    }

    pub fn deadzone(&self) -> f32 {
        self.deadzone
    }

    pub fn sources(&self, player: usize, action: Action) -> &[InputSource] {
        self.players
            .get(player)
            .and_then(|m| m.get(&action))
            .map_or(&[], Vec::as_slice)
    }

    /// Adds `source` to what triggers `action` for `player`, after the sources it already has (a source it
    /// already has stays where it is).
    pub fn bind(
        &mut self,
        player: usize,
        action: Action,
        source: InputSource,
    ) -> Result<(), BindingsError> {
        let mut sources = self.sources(player, action).to_vec();
        if !sources.contains(&source) {
            sources.push(source);
        }
        self.rebind(player, action, sources)
    }

    pub fn rebind(
        &mut self,
        player: usize,
        action: Action,
        sources: Vec<InputSource>,
    ) -> Result<(), BindingsError> {
        let Some(slot) = self.players.get_mut(player) else {
            return Err(BindingsError::InvalidPlayer { player });
        };
        if sources.is_empty() {
            slot.remove(&action);
        } else {
            slot.insert(action, sources);
        }
        Ok(())
    }
}
