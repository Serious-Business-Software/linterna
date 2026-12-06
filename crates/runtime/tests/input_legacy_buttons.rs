//! Legacy full-map imports keep bound buttons, pad buttons and a second player's keys, not only axes.

#[allow(dead_code)]
mod input_fixture;
#[allow(dead_code)]
mod input_resolver;
#[allow(dead_code)]
mod input_script;
#[allow(dead_code)]
mod input_settings_store;

use game::Inputs;
use input_fixture::fixture;
use input_settings_store::import_legacy;
use runtime::input::{DeviceEvent as D, HostEvent as H, KeyCode, PadButton};

/// A version-1 bindings file with bound keys, a pad button and a second player.
const LEGACY_BINDINGS: &str = r#"{"deadzone":0.3,"players":[{"move_down":["key:KeyT"],"action":["key:KeyJ"],"start":["pad:South"]},{"move_left":["key:ArrowLeft"],"back":["key:Backspace"]}]}"#;

#[test]
fn legacy_import_keeps_bound_buttons_pads_and_second_player() {
    let desktop_map = runtime::bindings::ActionMap::from_json(LEGACY_BINDINGS).unwrap();
    let web_map = runtime::bindings::ActionMap::from_json(&desktop_map.to_json().unwrap()).unwrap();

    let mut old = runtime::input_state::InputState::new(desktop_map.clone());
    old.set_key(winit::keyboard::KeyCode::KeyT, true);
    old.set_key(winit::keyboard::KeyCode::KeyJ, true);
    old.set_key(winit::keyboard::KeyCode::ArrowLeft, true);
    old.set_key(winit::keyboard::KeyCode::Backspace, true);
    old.set_pad_button(0, runtime::bindings::PadButton::South, true);
    let camera = fixture().camera;
    let expected = old.take_tick_inputs(&camera, input_fixture::VIEWPORT);

    // The legacy path must actually press something on both players, or the comparison proves nothing.
    assert_ne!(expected.players[0].buttons, 0);
    assert_ne!(
        expected.players[0].buttons & (expected.players[0].buttons - 1),
        0,
        "action and start both bound"
    );
    assert_ne!(expected.players[1].buttons, 0);
    assert_eq!(expected.players[1].axis[0], -1);
    assert_ne!(expected, Inputs::default());

    for map in [desktop_map, web_map] {
        let mut input = fixture();
        input.live.set_map(import_legacy(&map).unwrap());
        let actual = input.tick(&[
            H::Device(D::PadConnected(7)),
            H::Device(D::PadButton(7, PadButton::South, true)),
            H::Device(D::Key(KeyCode::KeyT, true)),
            H::Device(D::Key(KeyCode::KeyJ, true)),
            H::Device(D::Key(KeyCode::ArrowLeft, true)),
            H::Device(D::Key(KeyCode::Backspace, true)),
        ]);
        assert_eq!(actual, expected);
    }
}
