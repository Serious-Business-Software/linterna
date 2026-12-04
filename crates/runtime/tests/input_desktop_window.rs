//! Desktop window translation: physical keys, mouse reports, focus, and viewport.

use runtime::input::desktop::{DesktopBackend, WindowInput, translate, window_input};
use runtime::input::{
    Capture, DeviceEvent as D, HostEvent as H, InputBackend, KeyCode, MouseButton, Rumble,
    RumbleError,
};
use winit::dpi::PhysicalSize;
use winit::event::MouseButton as WinitMouseButton;
use winit::event::WindowEvent;
use winit::keyboard::KeyCode as WinitKeyCode;

fn device(input: WindowInput) -> Option<D> {
    match translate(input) {
        Some(H::Device(device)) => Some(device),
        _ => None,
    }
}

#[test]
fn physical_keys_translate_to_non_repeat_edges() {
    for (native, engine) in [
        (WinitKeyCode::KeyA, KeyCode::KeyA),
        (WinitKeyCode::Digit7, KeyCode::Digit7),
        (WinitKeyCode::ArrowUp, KeyCode::ArrowUp),
        (WinitKeyCode::NumpadEnter, KeyCode::NumpadEnter),
        (WinitKeyCode::ShiftLeft, KeyCode::ShiftLeft),
        (WinitKeyCode::Backquote, KeyCode::Backquote),
        (WinitKeyCode::Equal, KeyCode::Equal),
        (WinitKeyCode::F12, KeyCode::F12),
    ] {
        assert_eq!(
            device(WindowInput::Key {
                code: native,
                down: true,
                repeat: false,
            }),
            Some(D::Key(engine, true))
        );
        assert_eq!(
            device(WindowInput::Key {
                code: native,
                down: false,
                repeat: false,
            }),
            Some(D::Key(engine, false))
        );
    }
    assert_eq!(
        device(WindowInput::Key {
            code: WinitKeyCode::KeyA,
            down: true,
            repeat: true,
        }),
        None
    );
    assert_eq!(
        device(WindowInput::Key {
            code: WinitKeyCode::SuperLeft,
            down: true,
            repeat: false,
        }),
        None
    );
}

#[test]
fn mouse_reports_match_the_current_conversion() {
    assert_eq!(
        device(WindowInput::Cursor([12.5, 7.25])),
        Some(D::Pointer([12.5, 7.25]))
    );
    assert_eq!(device(WindowInput::Cursor([f64::NAN, 1.0])), None);
    assert_eq!(device(WindowInput::Cursor([0.0, f64::INFINITY])), None);
    assert_eq!(device(WindowInput::CursorLeft), Some(D::PointerLeft));
    assert_eq!(
        device(WindowInput::MouseButton {
            button: WinitMouseButton::Left,
            down: true,
        }),
        Some(D::MouseButton(MouseButton::Left, true))
    );
    assert_eq!(
        device(WindowInput::MouseButton {
            button: WinitMouseButton::Middle,
            down: false,
        }),
        Some(D::MouseButton(MouseButton::Middle, false))
    );
    assert_eq!(
        device(WindowInput::MouseButton {
            button: WinitMouseButton::Back,
            down: true,
        }),
        None
    );
    assert_eq!(
        device(WindowInput::WheelLines(-1.5)),
        Some(D::WheelLines(-1.5))
    );
    assert_eq!(device(WindowInput::WheelLines(f32::NAN)), None);
    assert_eq!(
        device(WindowInput::WheelPixels([3.0, -32.0])),
        Some(D::WheelPixels(-32.0))
    );
    assert_eq!(device(WindowInput::WheelPixels([3.0, f64::INFINITY])), None);
}

#[test]
fn focus_and_viewport_reach_the_host_stream_in_order() {
    assert_eq!(
        translate(WindowInput::Focus(false)),
        Some(H::Device(D::Focus(false)))
    );
    assert_eq!(
        translate(WindowInput::Viewport([800, 600])),
        Some(H::Viewport([800, 600]))
    );
    assert_eq!(
        window_input(&WindowEvent::Focused(true)),
        Some(WindowInput::Focus(true))
    );
    assert_eq!(
        window_input(&WindowEvent::Resized(PhysicalSize::new(1024u32, 768u32))),
        Some(WindowInput::Viewport([1024, 768]))
    );
    assert_eq!(window_input(&WindowEvent::CloseRequested), None);

    let mut backend = DesktopBackend::new();
    assert!(backend.push(WindowInput::Focus(true)));
    assert!(backend.push(WindowInput::Key {
        code: WinitKeyCode::KeyW,
        down: true,
        repeat: false,
    }));
    assert!(!backend.push(WindowInput::Key {
        code: WinitKeyCode::KeyW,
        down: true,
        repeat: true,
    }));
    assert!(backend.push(WindowInput::WheelLines(1.0)));

    let mut out = vec![H::Capture(Capture::Play)];
    backend.drain(&mut out);
    assert_eq!(
        &out[1..],
        &[
            H::Device(D::Focus(true)),
            H::Device(D::Key(KeyCode::KeyW, true)),
            H::Device(D::WheelLines(1.0)),
        ]
    );
    let mut again = Vec::new();
    backend.drain(&mut again);
    assert!(again.is_empty());
    assert_eq!(
        backend.rumble(0, Rumble::default()),
        Err(RumbleError::Unavailable)
    );
}
