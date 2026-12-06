//! Winit window events to the shared device stream.

use runtime::input::{DeviceEvent, HostEvent, KeyCode, MouseButton};
use winit::event::{ElementState, MouseButton as WinitMouseButton, MouseScrollDelta, WindowEvent};
use winit::keyboard::{KeyCode as WinitKeyCode, PhysicalKey};

/// A press or release of a physical key. Repeated presses are dropped: the shared state records
/// edges, so a browser auto-repeat is not a new press.
pub fn key_event(physical: &PhysicalKey, state: ElementState, repeat: bool) -> Option<DeviceEvent> {
    let PhysicalKey::Code(code) = physical else {
        return None;
    };
    if state == ElementState::Pressed && repeat {
        return None;
    }
    key(*code).map(|key| DeviceEvent::Key(key, state == ElementState::Pressed))
}

/// The engine token for a winit physical key, or `None` when no binding can name it.
pub fn key(code: WinitKeyCode) -> Option<KeyCode> {
    use WinitKeyCode as W;
    Some(match code {
        W::KeyA => KeyCode::KeyA,
        W::KeyB => KeyCode::KeyB,
        W::KeyC => KeyCode::KeyC,
        W::KeyD => KeyCode::KeyD,
        W::KeyE => KeyCode::KeyE,
        W::KeyF => KeyCode::KeyF,
        W::KeyG => KeyCode::KeyG,
        W::KeyH => KeyCode::KeyH,
        W::KeyI => KeyCode::KeyI,
        W::KeyJ => KeyCode::KeyJ,
        W::KeyK => KeyCode::KeyK,
        W::KeyL => KeyCode::KeyL,
        W::KeyM => KeyCode::KeyM,
        W::KeyN => KeyCode::KeyN,
        W::KeyO => KeyCode::KeyO,
        W::KeyP => KeyCode::KeyP,
        W::KeyQ => KeyCode::KeyQ,
        W::KeyR => KeyCode::KeyR,
        W::KeyS => KeyCode::KeyS,
        W::KeyT => KeyCode::KeyT,
        W::KeyU => KeyCode::KeyU,
        W::KeyV => KeyCode::KeyV,
        W::KeyW => KeyCode::KeyW,
        W::KeyX => KeyCode::KeyX,
        W::KeyY => KeyCode::KeyY,
        W::KeyZ => KeyCode::KeyZ,
        W::Digit0 => KeyCode::Digit0,
        W::Digit1 => KeyCode::Digit1,
        W::Digit2 => KeyCode::Digit2,
        W::Digit3 => KeyCode::Digit3,
        W::Digit4 => KeyCode::Digit4,
        W::Digit5 => KeyCode::Digit5,
        W::Digit6 => KeyCode::Digit6,
        W::Digit7 => KeyCode::Digit7,
        W::Digit8 => KeyCode::Digit8,
        W::Digit9 => KeyCode::Digit9,
        W::ArrowUp => KeyCode::ArrowUp,
        W::ArrowDown => KeyCode::ArrowDown,
        W::ArrowLeft => KeyCode::ArrowLeft,
        W::ArrowRight => KeyCode::ArrowRight,
        W::Space => KeyCode::Space,
        W::Enter => KeyCode::Enter,
        W::NumpadEnter => KeyCode::NumpadEnter,
        W::Escape => KeyCode::Escape,
        W::Backspace => KeyCode::Backspace,
        W::Tab => KeyCode::Tab,
        W::ShiftLeft => KeyCode::ShiftLeft,
        W::ShiftRight => KeyCode::ShiftRight,
        W::ControlLeft => KeyCode::ControlLeft,
        W::ControlRight => KeyCode::ControlRight,
        W::AltLeft => KeyCode::AltLeft,
        W::AltRight => KeyCode::AltRight,
        W::Slash => KeyCode::Slash,
        W::Period => KeyCode::Period,
        W::Comma => KeyCode::Comma,
        W::Semicolon => KeyCode::Semicolon,
        W::Quote => KeyCode::Quote,
        W::BracketLeft => KeyCode::BracketLeft,
        W::BracketRight => KeyCode::BracketRight,
        W::Minus => KeyCode::Minus,
        W::Equal => KeyCode::Equal,
        W::Backquote => KeyCode::Backquote,
        W::Backslash => KeyCode::Backslash,
        W::Numpad0 => KeyCode::Numpad0,
        W::Numpad1 => KeyCode::Numpad1,
        W::Numpad2 => KeyCode::Numpad2,
        W::Numpad3 => KeyCode::Numpad3,
        W::Numpad4 => KeyCode::Numpad4,
        W::Numpad5 => KeyCode::Numpad5,
        W::Numpad6 => KeyCode::Numpad6,
        W::Numpad7 => KeyCode::Numpad7,
        W::Numpad8 => KeyCode::Numpad8,
        W::Numpad9 => KeyCode::Numpad9,
        W::F1 => KeyCode::F1,
        W::F2 => KeyCode::F2,
        W::F3 => KeyCode::F3,
        W::F4 => KeyCode::F4,
        W::F5 => KeyCode::F5,
        W::F6 => KeyCode::F6,
        W::F7 => KeyCode::F7,
        W::F8 => KeyCode::F8,
        W::F9 => KeyCode::F9,
        W::F10 => KeyCode::F10,
        W::F11 => KeyCode::F11,
        W::F12 => KeyCode::F12,
        _ => return None,
    })
}

/// The engine mouse button, or `None` for browser buttons the bindings cannot name.
pub fn mouse_button(button: WinitMouseButton) -> Option<MouseButton> {
    match button {
        WinitMouseButton::Left => Some(MouseButton::Left),
        WinitMouseButton::Right => Some(MouseButton::Right),
        WinitMouseButton::Middle => Some(MouseButton::Middle),
        _ => None,
    }
}

/// A press or release of a mouse button, in stream order.
pub fn mouse_button_event(button: WinitMouseButton, state: ElementState) -> Option<DeviceEvent> {
    mouse_button(button)
        .map(|button| DeviceEvent::MouseButton(button, state == ElementState::Pressed))
}

/// Vertical wheel travel only: line deltas stay lines, pixel deltas stay pixels, and a report with
/// no vertical movement is dropped.
pub fn wheel_event(delta: &MouseScrollDelta) -> Option<DeviceEvent> {
    match *delta {
        MouseScrollDelta::LineDelta(notches, lines) => {
            (notches.is_finite() && lines.is_finite() && lines != 0.0)
                .then_some(DeviceEvent::WheelLines(lines))
        }
        MouseScrollDelta::PixelDelta(pixels) => {
            let y = pixels.y;
            (pixels.x.is_finite() && y.is_finite() && y != 0.0)
                .then_some(DeviceEvent::WheelPixels(y as f32))
        }
    }
}

/// A cursor position in drawable pixels, ignoring non-finite reports.
pub fn cursor_event(x: f64, y: f64) -> Option<DeviceEvent> {
    (x.is_finite() && y.is_finite()).then_some(DeviceEvent::Pointer([x as f32, y as f32]))
}

/// A window focus change. Losing focus clears every held control in the shared state.
pub fn focus_event(focused: bool) -> DeviceEvent {
    DeviceEvent::Focus(focused)
}

/// A drawable size change, in drawable pixels.
pub fn viewport_event(size: [u32; 2]) -> HostEvent {
    HostEvent::Viewport(size)
}

/// A page visibility change. Hiding the page behaves like losing focus; showing it waits for the
/// next focus event so fresh key presses are required.
pub fn visibility_event(hidden: bool) -> Option<DeviceEvent> {
    hidden.then_some(focus_event(false))
}

/// Translates one winit window event, or `None` when it carries no device report.
pub fn window_event(event: &WindowEvent) -> Option<DeviceEvent> {
    match event {
        WindowEvent::Focused(focused) => Some(focus_event(*focused)),
        WindowEvent::CursorLeft { .. } => Some(DeviceEvent::PointerLeft),
        WindowEvent::CursorMoved { position, .. } => cursor_event(position.x, position.y),
        WindowEvent::MouseInput { state, button, .. } => mouse_button_event(*button, *state),
        WindowEvent::MouseWheel { delta, .. } => wheel_event(delta),
        WindowEvent::KeyboardInput { event, .. } => {
            key_event(&event.physical_key, event.state, event.repeat)
        }
        _ => None,
    }
}
