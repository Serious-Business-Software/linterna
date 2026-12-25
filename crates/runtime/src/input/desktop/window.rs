//! Translation of the winit window reports the contract carries.

use winit::event::{ElementState, MouseButton as WinitMouseButton, MouseScrollDelta, WindowEvent};
use winit::keyboard::{KeyCode as WinitKeyCode, PhysicalKey};

use crate::input::{DeviceEvent, HostEvent, KeyCode, MouseButton};

/// One recorded winit window report. Fixtures drive this seam without a window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WindowInput {
    Key {
        code: WinitKeyCode,
        down: bool,
        repeat: bool,
    },
    Cursor([f64; 2]),
    CursorLeft,
    RawMouseDelta([f64; 2]),
    MouseButton {
        button: WinitMouseButton,
        down: bool,
    },
    WheelLines(f32),
    WheelPixels([f64; 2]),
    Focus(bool),
    Viewport([u32; 2]),
}

/// The engine key for a winit physical key, or `None` for keys the contract does not carry.
pub fn key_code(code: WinitKeyCode) -> Option<KeyCode> {
    const KEYS: &[(WinitKeyCode, KeyCode)] = &[
        (WinitKeyCode::KeyA, KeyCode::KeyA),
        (WinitKeyCode::KeyB, KeyCode::KeyB),
        (WinitKeyCode::KeyC, KeyCode::KeyC),
        (WinitKeyCode::KeyD, KeyCode::KeyD),
        (WinitKeyCode::KeyE, KeyCode::KeyE),
        (WinitKeyCode::KeyF, KeyCode::KeyF),
        (WinitKeyCode::KeyG, KeyCode::KeyG),
        (WinitKeyCode::KeyH, KeyCode::KeyH),
        (WinitKeyCode::KeyI, KeyCode::KeyI),
        (WinitKeyCode::KeyJ, KeyCode::KeyJ),
        (WinitKeyCode::KeyK, KeyCode::KeyK),
        (WinitKeyCode::KeyL, KeyCode::KeyL),
        (WinitKeyCode::KeyM, KeyCode::KeyM),
        (WinitKeyCode::KeyN, KeyCode::KeyN),
        (WinitKeyCode::KeyO, KeyCode::KeyO),
        (WinitKeyCode::KeyP, KeyCode::KeyP),
        (WinitKeyCode::KeyQ, KeyCode::KeyQ),
        (WinitKeyCode::KeyR, KeyCode::KeyR),
        (WinitKeyCode::KeyS, KeyCode::KeyS),
        (WinitKeyCode::KeyT, KeyCode::KeyT),
        (WinitKeyCode::KeyU, KeyCode::KeyU),
        (WinitKeyCode::KeyV, KeyCode::KeyV),
        (WinitKeyCode::KeyW, KeyCode::KeyW),
        (WinitKeyCode::KeyX, KeyCode::KeyX),
        (WinitKeyCode::KeyY, KeyCode::KeyY),
        (WinitKeyCode::KeyZ, KeyCode::KeyZ),
        (WinitKeyCode::Digit0, KeyCode::Digit0),
        (WinitKeyCode::Digit1, KeyCode::Digit1),
        (WinitKeyCode::Digit2, KeyCode::Digit2),
        (WinitKeyCode::Digit3, KeyCode::Digit3),
        (WinitKeyCode::Digit4, KeyCode::Digit4),
        (WinitKeyCode::Digit5, KeyCode::Digit5),
        (WinitKeyCode::Digit6, KeyCode::Digit6),
        (WinitKeyCode::Digit7, KeyCode::Digit7),
        (WinitKeyCode::Digit8, KeyCode::Digit8),
        (WinitKeyCode::Digit9, KeyCode::Digit9),
        (WinitKeyCode::ArrowUp, KeyCode::ArrowUp),
        (WinitKeyCode::ArrowDown, KeyCode::ArrowDown),
        (WinitKeyCode::ArrowLeft, KeyCode::ArrowLeft),
        (WinitKeyCode::ArrowRight, KeyCode::ArrowRight),
        (WinitKeyCode::Space, KeyCode::Space),
        (WinitKeyCode::Enter, KeyCode::Enter),
        (WinitKeyCode::NumpadEnter, KeyCode::NumpadEnter),
        (WinitKeyCode::Escape, KeyCode::Escape),
        (WinitKeyCode::Backspace, KeyCode::Backspace),
        (WinitKeyCode::Tab, KeyCode::Tab),
        (WinitKeyCode::ShiftLeft, KeyCode::ShiftLeft),
        (WinitKeyCode::ShiftRight, KeyCode::ShiftRight),
        (WinitKeyCode::ControlLeft, KeyCode::ControlLeft),
        (WinitKeyCode::ControlRight, KeyCode::ControlRight),
        (WinitKeyCode::AltLeft, KeyCode::AltLeft),
        (WinitKeyCode::AltRight, KeyCode::AltRight),
        (WinitKeyCode::Slash, KeyCode::Slash),
        (WinitKeyCode::Period, KeyCode::Period),
        (WinitKeyCode::Comma, KeyCode::Comma),
        (WinitKeyCode::Semicolon, KeyCode::Semicolon),
        (WinitKeyCode::Quote, KeyCode::Quote),
        (WinitKeyCode::BracketLeft, KeyCode::BracketLeft),
        (WinitKeyCode::BracketRight, KeyCode::BracketRight),
        (WinitKeyCode::Minus, KeyCode::Minus),
        (WinitKeyCode::Equal, KeyCode::Equal),
        (WinitKeyCode::Backquote, KeyCode::Backquote),
        (WinitKeyCode::Backslash, KeyCode::Backslash),
        (WinitKeyCode::Numpad0, KeyCode::Numpad0),
        (WinitKeyCode::Numpad1, KeyCode::Numpad1),
        (WinitKeyCode::Numpad2, KeyCode::Numpad2),
        (WinitKeyCode::Numpad3, KeyCode::Numpad3),
        (WinitKeyCode::Numpad4, KeyCode::Numpad4),
        (WinitKeyCode::Numpad5, KeyCode::Numpad5),
        (WinitKeyCode::Numpad6, KeyCode::Numpad6),
        (WinitKeyCode::Numpad7, KeyCode::Numpad7),
        (WinitKeyCode::Numpad8, KeyCode::Numpad8),
        (WinitKeyCode::Numpad9, KeyCode::Numpad9),
        (WinitKeyCode::F1, KeyCode::F1),
        (WinitKeyCode::F2, KeyCode::F2),
        (WinitKeyCode::F3, KeyCode::F3),
        (WinitKeyCode::F4, KeyCode::F4),
        (WinitKeyCode::F5, KeyCode::F5),
        (WinitKeyCode::F6, KeyCode::F6),
        (WinitKeyCode::F7, KeyCode::F7),
        (WinitKeyCode::F8, KeyCode::F8),
        (WinitKeyCode::F9, KeyCode::F9),
        (WinitKeyCode::F10, KeyCode::F10),
        (WinitKeyCode::F11, KeyCode::F11),
        (WinitKeyCode::F12, KeyCode::F12),
    ];
    KEYS.iter()
        .find(|(native, _)| *native == code)
        .map(|&(_, engine)| engine)
}

/// The engine mouse button for a winit button, or `None` for buttons the contract does not carry.
pub fn mouse_button(button: WinitMouseButton) -> Option<MouseButton> {
    match button {
        WinitMouseButton::Left => Some(MouseButton::Left),
        WinitMouseButton::Right => Some(MouseButton::Right),
        WinitMouseButton::Middle => Some(MouseButton::Middle),
        WinitMouseButton::Back | WinitMouseButton::Forward | WinitMouseButton::Other(_) => None,
    }
}

/// Translate one recorded window report into the ordered host stream.
///
/// Keys are non-repeat edges, wheel reports keep only the vertical axis, and non-finite
/// positions or deltas are dropped.
pub fn translate(input: WindowInput) -> Option<HostEvent> {
    Some(HostEvent::Device(match input {
        WindowInput::Key { code, down, repeat } => {
            if repeat {
                return None;
            }
            DeviceEvent::Key(key_code(code)?, down)
        }
        WindowInput::Cursor([x, y]) => {
            if !x.is_finite() || !y.is_finite() {
                return None;
            }
            DeviceEvent::Pointer([x as f32, y as f32])
        }
        WindowInput::CursorLeft => DeviceEvent::PointerLeft,
        WindowInput::RawMouseDelta([dx, dy]) => {
            if !dx.is_finite() || !dy.is_finite() {
                return None;
            }
            DeviceEvent::RawMouseDelta([dx as f32, dy as f32])
        }
        WindowInput::MouseButton { button, down } => {
            DeviceEvent::MouseButton(mouse_button(button)?, down)
        }
        WindowInput::WheelLines(y) => {
            if !y.is_finite() {
                return None;
            }
            DeviceEvent::WheelLines(y)
        }
        WindowInput::WheelPixels([_, y]) => {
            if !y.is_finite() {
                return None;
            }
            DeviceEvent::WheelPixels(y as f32)
        }
        WindowInput::Focus(focused) => DeviceEvent::Focus(focused),
        WindowInput::Viewport(viewport) => return Some(HostEvent::Viewport(viewport)),
    }))
}

/// Extract the contract's window reports from a winit event, ignoring the rest.
pub fn window_input(event: &WindowEvent) -> Option<WindowInput> {
    match event {
        WindowEvent::KeyboardInput { event, .. } => match event.physical_key {
            PhysicalKey::Code(code) => Some(WindowInput::Key {
                code,
                down: event.state == ElementState::Pressed,
                repeat: event.repeat,
            }),
            PhysicalKey::Unidentified(_) => None,
        },
        WindowEvent::CursorMoved { position, .. } => {
            Some(WindowInput::Cursor([position.x, position.y]))
        }
        WindowEvent::CursorLeft { .. } => Some(WindowInput::CursorLeft),
        WindowEvent::MouseInput { state, button, .. } => Some(WindowInput::MouseButton {
            button: *button,
            down: *state == ElementState::Pressed,
        }),
        WindowEvent::MouseWheel { delta, .. } => Some(match delta {
            MouseScrollDelta::LineDelta(_, y) => WindowInput::WheelLines(*y),
            MouseScrollDelta::PixelDelta(position) => {
                WindowInput::WheelPixels([position.x, position.y])
            }
        }),
        // A trackpad pinch turns the wheel at about the rate of two fingers on a touch screen.
        WindowEvent::PinchGesture { delta, .. } if delta.is_finite() => {
            Some(WindowInput::WheelLines(*delta as f32 * 3.0))
        }
        WindowEvent::Focused(focused) => Some(WindowInput::Focus(*focused)),
        WindowEvent::Resized(size) => Some(WindowInput::Viewport([size.width, size.height])),
        _ => None,
    }
}
