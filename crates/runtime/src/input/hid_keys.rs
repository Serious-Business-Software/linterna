//! Keys named by USB HID usage (page 7), as Apple's GameController framework reports a hardware keyboard on iOS
//! (F-148). winit's iOS view gives typed text but no key presses or releases, so the iOS runner polls the held keys
//! and `HidKeys` turns each poll into the same key events a desktop keyboard gives.

use std::collections::BTreeSet;

use super::{DeviceEvent, KeyCode};

/// Every usage with an engine key, in usage order; the keys worth polling.
pub const HID_KEYS: [u16; 85] = [
    0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f, 0x10, 0x11, 0x12, 0x13,
    0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23,
    0x24, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x2b, 0x2c, 0x2d, 0x2e, 0x2f, 0x30, 0x31, 0x33, 0x34,
    0x35, 0x36, 0x37, 0x38, 0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45,
    0x4f, 0x50, 0x51, 0x52, 0x58, 0x59, 0x5a, 0x5b, 0x5c, 0x5d, 0x5e, 0x5f, 0x60, 0x61, 0x62, 0xe0,
    0xe1, 0xe2, 0xe4, 0xe5, 0xe6,
];

const LETTERS: [KeyCode; 26] = [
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
];
/// 1 to 9, then 0, as both the number row and the keypad order them.
const DIGITS: [KeyCode; 10] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
    KeyCode::Digit0,
];
const KEYPAD: [KeyCode; 10] = [
    KeyCode::Numpad1,
    KeyCode::Numpad2,
    KeyCode::Numpad3,
    KeyCode::Numpad4,
    KeyCode::Numpad5,
    KeyCode::Numpad6,
    KeyCode::Numpad7,
    KeyCode::Numpad8,
    KeyCode::Numpad9,
    KeyCode::Numpad0,
];
const FUNCTION: [KeyCode; 12] = [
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

/// The engine key for a HID keyboard usage, if it has one.
pub fn key_for_hid(usage: u16) -> Option<KeyCode> {
    let at = |table: &[KeyCode], first: u16| table.get(usize::from(usage - first)).copied();
    Some(match usage {
        0x04..=0x1d => return at(&LETTERS, 0x04),
        0x1e..=0x27 => return at(&DIGITS, 0x1e),
        0x3a..=0x45 => return at(&FUNCTION, 0x3a),
        0x59..=0x62 => return at(&KEYPAD, 0x59),
        0x28 => KeyCode::Enter,
        0x29 => KeyCode::Escape,
        0x2a => KeyCode::Backspace,
        0x2b => KeyCode::Tab,
        0x2c => KeyCode::Space,
        0x2d => KeyCode::Minus,
        0x2e => KeyCode::Equal,
        0x2f => KeyCode::BracketLeft,
        0x30 => KeyCode::BracketRight,
        0x31 => KeyCode::Backslash,
        0x33 => KeyCode::Semicolon,
        0x34 => KeyCode::Quote,
        0x35 => KeyCode::Backquote,
        0x36 => KeyCode::Comma,
        0x37 => KeyCode::Period,
        0x38 => KeyCode::Slash,
        0x4f => KeyCode::ArrowRight,
        0x50 => KeyCode::ArrowLeft,
        0x51 => KeyCode::ArrowDown,
        0x52 => KeyCode::ArrowUp,
        0x58 => KeyCode::NumpadEnter,
        0xe0 => KeyCode::ControlLeft,
        0xe1 => KeyCode::ShiftLeft,
        0xe2 => KeyCode::AltLeft,
        0xe4 => KeyCode::ControlRight,
        0xe5 => KeyCode::ShiftRight,
        0xe6 => KeyCode::AltRight,
        _ => return None,
    })
}

/// The mapped keys held at the last poll, by usage.
#[derive(Debug, Default)]
pub struct HidKeys {
    held: BTreeSet<u16>,
}

impl HidKeys {
    /// Appends a release for each key let go and a press for each newly held key, in usage order, given the
    /// usages held now. Usages with no engine key are ignored.
    pub fn update(&mut self, usages: &[u16], out: &mut Vec<DeviceEvent>) {
        let now: BTreeSet<u16> = usages
            .iter()
            .copied()
            .filter(|&u| key_for_hid(u).is_some())
            .collect();
        let event = |down| move |&u: &u16| key_for_hid(u).map(|k| DeviceEvent::Key(k, down));
        out.extend(self.held.difference(&now).filter_map(event(false)));
        out.extend(now.difference(&self.held).filter_map(event(true)));
        self.held = now;
    }

    /// Lets every held key go, as when the app leaves the foreground.
    pub fn release_all(&mut self, out: &mut Vec<DeviceEvent>) {
        self.update(&[], out);
    }
}
