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
}

/// Platform-independent mouse button identifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

/// Platform-independent standard gamepad button identifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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

macro_rules! name_table {
    ($ty:ident; $($v:ident),* $(,)?) => {
        &[$((stringify!($v), $ty::$v)),*]
    };
}

const KEYS: &[(&str, KeyCode)] = name_table! { KeyCode;
    KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM,
    KeyN, KeyO, KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ,
    Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9,
    ArrowUp, ArrowDown, ArrowLeft, ArrowRight, Space, Enter, NumpadEnter, Escape,
    Backspace, Tab, ShiftLeft, ShiftRight, ControlLeft, ControlRight, AltLeft, AltRight,
    Slash, Period, Comma, Semicolon, Quote, BracketLeft, BracketRight, Minus, Equal,
    Backquote, Backslash, Numpad0, Numpad1, Numpad2, Numpad3, Numpad4, Numpad5,
    Numpad6, Numpad7, Numpad8, Numpad9, F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12
};

const MOUSE_BUTTONS: &[(&str, MouseButton)] = name_table! { MouseButton; Left, Right, Middle };

const PAD_BUTTONS: &[(&str, PadButton)] = name_table! { PadButton;
    South, East, West, North, DPadUp, DPadDown, DPadLeft, DPadRight,
    LeftBumper, RightBumper, LeftTrigger, RightTrigger, Start, Select, LeftThumb, RightThumb
};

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
   "run":["key:ShiftLeft","pad:LeftTrigger"],"interact":["key:KeyE","pad:East"]},
  {"move_up":["key:ArrowUp","pad:DPadUp"],"move_down":["key:ArrowDown","pad:DPadDown"],
   "move_left":["key:ArrowLeft","pad:DPadLeft"],"move_right":["key:ArrowRight","pad:DPadRight"],
   "action":["key:Slash","pad:South"],"secondary":["pad:West"],
   "start":["key:Enter","key:NumpadEnter","pad:Start"],"back":["pad:Select"],
   "run":["pad:LeftTrigger"],"interact":["pad:East"]},
  {"move_up":["pad:DPadUp"],"move_down":["pad:DPadDown"],"move_left":["pad:DPadLeft"],
   "move_right":["pad:DPadRight"],"action":["pad:South"],"secondary":["pad:West"],
   "start":["pad:Start"],"back":["pad:Select"],"run":["pad:LeftTrigger"],"interact":["pad:East"]},
  {"move_up":["pad:DPadUp"],"move_down":["pad:DPadDown"],"move_left":["pad:DPadLeft"],
   "move_right":["pad:DPadRight"],"action":["pad:South"],"secondary":["pad:West"],
   "start":["pad:Start"],"back":["pad:Select"],"run":["pad:LeftTrigger"],"interact":["pad:East"]}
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
