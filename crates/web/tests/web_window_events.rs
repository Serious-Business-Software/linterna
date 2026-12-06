//! The web build translates winit window events into the shared device stream.

use runtime::input::{DeviceEvent, KeyCode, MouseButton};
use web::input::{
    cursor_event, focus_event, key, key_event, mouse_button_event, visibility_event, wheel_event,
    window_event,
};
use winit::dpi::PhysicalPosition;
use winit::event::{DeviceId, ElementState, MouseScrollDelta, WindowEvent};
use winit::keyboard::{KeyCode as WinitKeyCode, PhysicalKey};

#[test]
fn physical_keys_map_to_the_engine_tokens() {
    let cases = [
        (WinitKeyCode::KeyW, KeyCode::KeyW),
        (WinitKeyCode::KeyA, KeyCode::KeyA),
        (WinitKeyCode::Digit0, KeyCode::Digit0),
        (WinitKeyCode::Digit9, KeyCode::Digit9),
        (WinitKeyCode::ArrowUp, KeyCode::ArrowUp),
        (WinitKeyCode::Space, KeyCode::Space),
        (WinitKeyCode::Enter, KeyCode::Enter),
        (WinitKeyCode::NumpadEnter, KeyCode::NumpadEnter),
        (WinitKeyCode::Escape, KeyCode::Escape),
        (WinitKeyCode::ShiftLeft, KeyCode::ShiftLeft),
        (WinitKeyCode::ControlRight, KeyCode::ControlRight),
        (WinitKeyCode::Slash, KeyCode::Slash),
        (WinitKeyCode::Numpad7, KeyCode::Numpad7),
        (WinitKeyCode::F12, KeyCode::F12),
    ];
    for (winit, engine) in cases {
        assert_eq!(key(winit), Some(engine), "{winit:?}");
    }
}

#[test]
fn keys_absent_from_the_binding_tokens_are_dropped() {
    for winit in [
        WinitKeyCode::F13,
        WinitKeyCode::IntlBackslash,
        WinitKeyCode::SuperLeft,
    ] {
        assert_eq!(key(winit), None, "{winit:?}");
    }
    assert_eq!(
        key_event(
            &PhysicalKey::Unidentified(winit::keyboard::NativeKeyCode::Unidentified),
            ElementState::Pressed,
            false,
        ),
        None
    );
}

#[test]
fn key_presses_are_edges_and_repeats_are_dropped() {
    let w = PhysicalKey::Code(WinitKeyCode::KeyD);
    assert_eq!(
        key_event(&w, ElementState::Pressed, false),
        Some(DeviceEvent::Key(KeyCode::KeyD, true))
    );
    assert_eq!(key_event(&w, ElementState::Pressed, true), None);
    assert_eq!(
        key_event(&w, ElementState::Released, false),
        Some(DeviceEvent::Key(KeyCode::KeyD, false))
    );
    assert_eq!(
        key_event(
            &PhysicalKey::Code(WinitKeyCode::F13),
            ElementState::Pressed,
            false
        ),
        None
    );
}

#[test]
fn mouse_buttons_translate_without_extra_buttons() {
    assert_eq!(
        mouse_button_event(winit::event::MouseButton::Left, ElementState::Pressed),
        Some(DeviceEvent::MouseButton(MouseButton::Left, true))
    );
    assert_eq!(
        mouse_button_event(winit::event::MouseButton::Right, ElementState::Released),
        Some(DeviceEvent::MouseButton(MouseButton::Right, false))
    );
    assert_eq!(
        mouse_button_event(winit::event::MouseButton::Middle, ElementState::Pressed),
        Some(DeviceEvent::MouseButton(MouseButton::Middle, true))
    );
    assert_eq!(
        mouse_button_event(winit::event::MouseButton::Back, ElementState::Pressed),
        None
    );
    assert_eq!(
        mouse_button_event(winit::event::MouseButton::Forward, ElementState::Pressed),
        None
    );
}

#[test]
fn wheel_reports_vertical_notches_and_pixels_only() {
    assert_eq!(
        wheel_event(&MouseScrollDelta::LineDelta(0.0, 1.5)),
        Some(DeviceEvent::WheelLines(1.5))
    );
    assert_eq!(
        wheel_event(&MouseScrollDelta::LineDelta(-3.0, -2.0)),
        Some(DeviceEvent::WheelLines(-2.0))
    );
    assert_eq!(wheel_event(&MouseScrollDelta::LineDelta(2.0, 0.0)), None);
    assert_eq!(
        wheel_event(&MouseScrollDelta::PixelDelta(PhysicalPosition::new(
            12.0, -120.0
        ))),
        Some(DeviceEvent::WheelPixels(-120.0))
    );
    assert_eq!(
        wheel_event(&MouseScrollDelta::PixelDelta(PhysicalPosition::new(
            f64::NAN,
            40.0
        ))),
        None
    );
}

#[test]
fn cursor_reports_ignore_non_finite_positions() {
    assert_eq!(
        cursor_event(320.0, 180.0),
        Some(DeviceEvent::Pointer([320.0, 180.0]))
    );
    assert_eq!(cursor_event(f32::NAN as f64, 0.0), None);
    assert_eq!(cursor_event(0.0, f64::INFINITY), None);
    assert_eq!(
        window_event(&WindowEvent::CursorLeft {
            device_id: DeviceId::dummy()
        }),
        Some(DeviceEvent::PointerLeft)
    );
}

#[test]
fn focus_and_page_visibility_clear_held_input() {
    assert_eq!(focus_event(true), DeviceEvent::Focus(true));
    assert_eq!(focus_event(false), DeviceEvent::Focus(false));
    assert_eq!(
        window_event(&WindowEvent::Focused(false)),
        Some(DeviceEvent::Focus(false))
    );
    assert_eq!(
        window_event(&WindowEvent::Focused(true)),
        Some(DeviceEvent::Focus(true))
    );
    assert_eq!(visibility_event(false), None);
    assert_eq!(visibility_event(true), Some(DeviceEvent::Focus(false)));
}

#[test]
fn window_events_share_the_same_translation() {
    let moved = WindowEvent::CursorMoved {
        device_id: DeviceId::dummy(),
        position: PhysicalPosition::new(64.0, 32.0),
    };
    assert_eq!(
        window_event(&moved),
        Some(DeviceEvent::Pointer([64.0, 32.0]))
    );
    let pressed = WindowEvent::MouseInput {
        device_id: DeviceId::dummy(),
        state: ElementState::Pressed,
        button: winit::event::MouseButton::Left,
    };
    assert_eq!(
        window_event(&pressed),
        Some(DeviceEvent::MouseButton(MouseButton::Left, true))
    );
    assert_eq!(window_event(&WindowEvent::RedrawRequested), None);
}
