//! Winit keyboard and mouse reports become ordered shared host events.

use runtime::input::{
    DeviceEvent as D, HostEvent as H, InputBackend, KeyCode, MouseButton, PadButton, Rumble,
    RumbleError, TextEvent,
};
use web::input::{
    WebInput, cursor_event, focus_event, key, key_event, mouse_button, mouse_button_event,
    viewport_event, wheel_event,
};
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton as WinitMouseButton, MouseScrollDelta};
use winit::keyboard::{KeyCode as WinitKeyCode, PhysicalKey};

#[test]
fn physical_keys_and_mouse_buttons_translate_without_guessing() {
    for (winit, engine) in [
        (WinitKeyCode::KeyA, KeyCode::KeyA),
        (WinitKeyCode::ArrowUp, KeyCode::ArrowUp),
        (WinitKeyCode::NumpadEnter, KeyCode::NumpadEnter),
        (WinitKeyCode::Escape, KeyCode::Escape),
        (WinitKeyCode::F12, KeyCode::F12),
    ] {
        assert_eq!(key(winit), Some(engine));
        assert_eq!(
            key_event(&PhysicalKey::Code(winit), ElementState::Pressed, false),
            Some(D::Key(engine, true))
        );
    }
    assert_eq!(key(WinitKeyCode::F13), None);
    assert_eq!(
        key_event(
            &PhysicalKey::Code(WinitKeyCode::F13),
            ElementState::Released,
            false
        ),
        None
    );

    assert_eq!(
        mouse_button(WinitMouseButton::Left),
        Some(MouseButton::Left)
    );
    assert_eq!(
        mouse_button_event(WinitMouseButton::Right, ElementState::Released),
        Some(D::MouseButton(MouseButton::Right, false))
    );
    assert_eq!(mouse_button(WinitMouseButton::Back), None);
}

#[test]
fn wheel_cursor_focus_and_viewport_become_canonical_events() {
    assert_eq!(
        wheel_event(&MouseScrollDelta::LineDelta(3., -2.5)),
        Some(D::WheelLines(-2.5))
    );
    assert_eq!(
        wheel_event(&MouseScrollDelta::PixelDelta(PhysicalPosition {
            x: 11.,
            y: 8.,
        })),
        Some(D::WheelPixels(8.))
    );
    assert_eq!(cursor_event(1.5, 2.25), Some(D::Pointer([1.5, 2.25])));
    assert_eq!(focus_event(false), D::Focus(false));
    assert_eq!(viewport_event([640, 360]), H::Viewport([640, 360]));
}

#[test]
fn the_queue_keeps_delivery_order_and_offers_the_device_extension_point() {
    let mut input = WebInput::new();
    assert!(input.key(WinitKeyCode::KeyW, true));
    assert!(!input.key(WinitKeyCode::F13, true));
    input.pointer([2., 3.]);
    input.pointer_left();
    assert!(input.mouse_button(WinitMouseButton::Middle, true));
    input.wheel_lines(1.);
    input.wheel_pixels(16.);
    input.focus(false);
    input.viewport([800, 600]);
    input.push(H::Device(D::PadConnected(7)));
    input.push(H::Device(D::PadButton(7, PadButton::South, true)));
    input.push(H::Text(TextEvent::Commit("é".into())));

    let mut out = vec![];
    input.drain(&mut out);
    assert_eq!(
        out,
        [
            H::Device(D::Key(KeyCode::KeyW, true)),
            H::Device(D::Pointer([2., 3.])),
            H::Device(D::PointerLeft),
            H::Device(D::MouseButton(MouseButton::Middle, true)),
            H::Device(D::WheelLines(1.)),
            H::Device(D::WheelPixels(16.)),
            H::Device(D::Focus(false)),
            H::Viewport([800, 600]),
            H::Device(D::PadConnected(7)),
            H::Device(D::PadButton(7, PadButton::South, true)),
            H::Text(TextEvent::Commit("é".into())),
        ]
    );
    let mut again = vec![H::Viewport([1, 1])];
    input.drain(&mut again);
    assert_eq!(again, [H::Viewport([1, 1])]);
    assert_eq!(
        input.rumble(
            7,
            Rumble {
                low: 0,
                high: 0,
                duration_ms: 0,
            }
        ),
        Err(RumbleError::Unsupported)
    );
}
