use serde::{Deserialize, Serialize};

pub use crate::bindings::{MouseButton, PadButton};

/// An engine-owned physical key. The variant name is the legacy binding token after `key:`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum KeyCode {
    KeyA,
    KeyB,
    KeyC,
    KeyD,
    KeyE,
    KeyF,
    KeyG,
    KeyH,
    KeyI,
    KeyJ,
    KeyK,
    KeyL,
    KeyM,
    KeyN,
    KeyO,
    KeyP,
    KeyQ,
    KeyR,
    KeyS,
    KeyT,
    KeyU,
    KeyV,
    KeyW,
    KeyX,
    KeyY,
    KeyZ,
    Digit0,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
    Digit5,
    Digit6,
    Digit7,
    Digit8,
    Digit9,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    Space,
    Enter,
    NumpadEnter,
    Escape,
    Backspace,
    Tab,
    ShiftLeft,
    ShiftRight,
    ControlLeft,
    ControlRight,
    AltLeft,
    AltRight,
    Slash,
    Period,
    Comma,
    Semicolon,
    Quote,
    BracketLeft,
    BracketRight,
    Minus,
    Equal,
    Backquote,
    Backslash,
    Numpad0,
    Numpad1,
    Numpad2,
    Numpad3,
    Numpad4,
    Numpad5,
    Numpad6,
    Numpad7,
    Numpad8,
    Numpad9,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
}

/// An opaque identifier for one pad connection.
pub type PadId = u64;
/// An opaque identifier for one touch contact.
pub type ContactId = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PadAxis {
    LeftX,
    LeftY,
    RightX,
    RightY,
    LeftTrigger,
    RightTrigger,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchPhase {
    Start,
    Move,
    End,
    Cancel,
}

/// Normalized controls. Pixels are relative to the drawable and keys are non-repeat edges.
#[derive(Clone, Debug, PartialEq)]
pub enum DeviceEvent {
    Key(KeyCode, bool),
    Pointer([f32; 2]),
    PointerLeft,
    RawMouseDelta([f32; 2]),
    MouseButton(MouseButton, bool),
    WheelLines(f32),
    WheelPixels(f32),
    PadConnected(PadId),
    PadDisconnected(PadId),
    PadButton(PadId, PadButton, bool),
    /// Positive right, up, or trigger travel.
    PadAxis(PadId, PadAxis, f32),
    Touch {
        id: ContactId,
        phase: TouchPhase,
        px: [f32; 2],
    },
    Focus(bool),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextEvent {
    Preedit(String),
    Commit(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Capture {
    #[default]
    Play,
    TextField,
    Rebind,
}

/// One ordered host stream with a separate payload for focused text fields.
#[derive(Clone, Debug, PartialEq)]
pub enum HostEvent {
    Device(DeviceEvent),
    Text(TextEvent),
    Capture(Capture),
    Viewport([u32; 2]),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rumble {
    pub low: u16,
    pub high: u16,
    pub duration_ms: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RumbleError {
    #[error("rumble is unsupported")]
    Unsupported,
    #[error("pad is disconnected")]
    Disconnected,
    #[error("rumble is unavailable")]
    Unavailable,
}

pub trait InputBackend {
    /// Append queued events in delivery order, including changes found by polling.
    fn drain(&mut self, out: &mut Vec<HostEvent>);

    /// Submit a best-effort effect. A zero duration requests a stop.
    fn rumble(&mut self, pad: PadId, effect: Rumble) -> Result<(), RumbleError>;

    /// Queue every connected pad's current axis positions for the next drain. Pads report axes only when they
    /// change, so after the runner clears its controls (the console was open) a stick held all along reads its
    /// real position again on the next frame. Adapters without pads ignore it.
    fn resync_pads(&mut self) {}
}
