//! Legacy browser bindings import into the shared live map without losing sleep or players.

use game::{Inputs, Space, WorldPos, buttons};
use render::present::Camera;
use runtime::bindings::ActionMap as LegacyMap;
use runtime::input::{DefaultResolver, DeviceEvent as D, HostEvent as H, KeyCode, LiveInput};
use runtime::input_state::InputState;

const VIEWPORT: [u32; 2] = [1280, 720];

fn camera() -> Camera {
    Camera::follow(WorldPos::default(), 10., 16. / 9.)
}

fn old_inputs(legacy: &LegacyMap, shell: bool) -> Inputs {
    let map = if shell {
        runtime::game_runner::shell_bindings(legacy.clone()).unwrap()
    } else {
        legacy.clone()
    };
    let mut old = InputState::new(map);
    for key in [
        winit::keyboard::KeyCode::KeyD,
        winit::keyboard::KeyCode::KeyJ,
        winit::keyboard::KeyCode::ShiftLeft,
        winit::keyboard::KeyCode::KeyZ,
        winit::keyboard::KeyCode::KeyE,
        winit::keyboard::KeyCode::Escape,
        winit::keyboard::KeyCode::ArrowLeft,
    ] {
        old.set_key(key, true);
    }
    old.set_cursor_px([640., 360.]);
    old.set_mouse_button(runtime::bindings::MouseButton::Left, true);
    old.set_mouse_button(runtime::bindings::MouseButton::Right, true);
    old.add_wheel_pixels(8.);
    old.take_tick_inputs_in(&camera(), VIEWPORT, Space::Screen)
}

fn new_inputs(legacy: &LegacyMap, shell: bool) -> Inputs {
    let map = web::live_bindings(legacy, shell).unwrap();
    let mut live = LiveInput::new(map, VIEWPORT);
    live.ingest(&[
        H::Device(D::Key(KeyCode::KeyD, true)),
        H::Device(D::Key(KeyCode::KeyJ, true)),
        H::Device(D::Key(KeyCode::ShiftLeft, true)),
        H::Device(D::Key(KeyCode::KeyZ, true)),
        H::Device(D::Key(KeyCode::KeyE, true)),
        H::Device(D::Key(KeyCode::Escape, true)),
        H::Device(D::Key(KeyCode::ArrowLeft, true)),
        H::Device(D::Pointer([640., 360.])),
        H::Device(D::MouseButton(runtime::input::MouseButton::Left, true)),
        H::Device(D::MouseButton(runtime::input::MouseButton::Right, true)),
        H::Device(D::WheelPixels(8.)),
    ]);
    live.sample(&DefaultResolver, &camera(), Space::Screen)
}

#[test]
fn live_bindings_keep_the_legacy_map_buttons_axes_mouse_and_sleep() {
    let legacy = LegacyMap::default();
    let map = web::live_bindings(&legacy, false).unwrap();
    assert_eq!(map.deadzone(), legacy.deadzone());
    assert!(map.binding(0, "sleep").is_some());
    assert!(map.binding(0, "action").is_some());

    for shell in [false, true] {
        let expected = old_inputs(&legacy, shell);
        assert_ne!(expected.players[0].buttons & buttons::SLEEP, 0);
        assert_ne!(expected.players[0].buttons & buttons::RUN, 0);
        assert_ne!(expected.players[1].axis[0], 0);
        assert!(expected.mouse.is_some());
        assert_eq!(new_inputs(&legacy, shell), expected, "shell {shell}");
    }
}
