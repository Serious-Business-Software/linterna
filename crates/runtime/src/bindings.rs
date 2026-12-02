//! Data-driven key, mouse, and gamepad action bindings shared by desktop and web.

use serde::{Deserialize, Serialize};
use winit::keyboard::KeyCode;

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
