//! Verifies `app::bindings` defines no macros and round-trips every supported input source token.

use app::bindings::{InputSource, MouseButton, PadButton};
use std::path::Path;
use winit::keyboard::KeyCode;

#[test]
fn bindings_source_uses_no_macros() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/bindings.rs");
    let src = std::fs::read_to_string(&path).expect("read bindings.rs");
    assert!(
        !src.contains("macro_rules!"),
        "bindings.rs must use plain const tables instead of macro_rules!"
    );
}

#[test]
fn all_key_mouse_and_pad_sources_round_trip() {
    let keys = [
        KeyCode::KeyA,
        KeyCode::KeyB,
        KeyCode::KeyC,
        KeyCode::KeyD,
        KeyCode::KeyE,
        KeyCode::KeyF,
        KeyCode::KeyG,
        KeyCode::KeyH,
        KeyCode::KeyI,
        KeyCode::KeyJ,
        KeyCode::KeyK,
        KeyCode::KeyL,
        KeyCode::KeyM,
        KeyCode::KeyN,
        KeyCode::KeyO,
        KeyCode::KeyP,
        KeyCode::KeyQ,
        KeyCode::KeyR,
        KeyCode::KeyS,
        KeyCode::KeyT,
        KeyCode::KeyU,
        KeyCode::KeyV,
        KeyCode::KeyW,
        KeyCode::KeyX,
        KeyCode::KeyY,
        KeyCode::KeyZ,
        KeyCode::Digit0,
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
        KeyCode::Digit6,
        KeyCode::Digit7,
        KeyCode::Digit8,
        KeyCode::Digit9,
        KeyCode::ArrowUp,
        KeyCode::ArrowDown,
        KeyCode::ArrowLeft,
        KeyCode::ArrowRight,
        KeyCode::Space,
        KeyCode::Enter,
        KeyCode::NumpadEnter,
        KeyCode::Escape,
        KeyCode::Backspace,
        KeyCode::Tab,
        KeyCode::ShiftLeft,
        KeyCode::ShiftRight,
        KeyCode::ControlLeft,
        KeyCode::ControlRight,
        KeyCode::AltLeft,
        KeyCode::AltRight,
        KeyCode::Slash,
        KeyCode::Period,
        KeyCode::Comma,
        KeyCode::Semicolon,
        KeyCode::Quote,
        KeyCode::BracketLeft,
        KeyCode::BracketRight,
        KeyCode::Minus,
        KeyCode::Equal,
        KeyCode::Backquote,
        KeyCode::Backslash,
        KeyCode::Numpad0,
        KeyCode::Numpad1,
        KeyCode::Numpad2,
        KeyCode::Numpad3,
        KeyCode::Numpad4,
        KeyCode::Numpad5,
        KeyCode::Numpad6,
        KeyCode::Numpad7,
        KeyCode::Numpad8,
        KeyCode::Numpad9,
        KeyCode::F1,
        KeyCode::F2,
        KeyCode::F3,
        KeyCode::F4,
        KeyCode::F5,
        KeyCode::F6,
        KeyCode::F7,
        KeyCode::F8,
        KeyCode::F9,
        KeyCode::F10,
        KeyCode::F11,
        KeyCode::F12,
    ];
    for key in keys {
        let src = InputSource::Key(key);
        assert_eq!(InputSource::parse(&src.format()).unwrap(), src);
    }

    for btn in [MouseButton::Left, MouseButton::Right, MouseButton::Middle] {
        let src = InputSource::Mouse(btn);
        assert_eq!(InputSource::parse(&src.format()).unwrap(), src);
    }

    let pads = [
        PadButton::South,
        PadButton::East,
        PadButton::West,
        PadButton::North,
        PadButton::DPadUp,
        PadButton::DPadDown,
        PadButton::DPadLeft,
        PadButton::DPadRight,
        PadButton::LeftBumper,
        PadButton::RightBumper,
        PadButton::LeftTrigger,
        PadButton::RightTrigger,
        PadButton::Start,
        PadButton::Select,
        PadButton::LeftThumb,
        PadButton::RightThumb,
    ];
    for pad in pads {
        let src = InputSource::Pad(pad);
        assert_eq!(InputSource::parse(&src.format()).unwrap(), src);
    }
}
