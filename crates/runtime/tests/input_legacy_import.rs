//! Legacy full-map bindings import into the shared map without losing buttons or players.

use fixed::WorldPos;
use game::Inputs;
use render::present::Camera;
use runtime::bindings::ActionMap as LegacyMap;
use runtime::input::{
    ActionMap, DefaultResolver, DeviceEvent as D, HostEvent as H, KeyCode, LiveInput, PadAxis,
    PadButton, import_legacy,
};
use runtime::input_state::InputState;

const VIEWPORT: [u32; 2] = [1280, 720];
const LEGACY: &str = r#"{"deadzone":0.3,"players":[{"move_down":["key:KeyT"],"action":["key:KeyJ"],"start":["pad:South"]},{"move_left":["key:ArrowLeft"],"back":["key:Backspace"]}]}"#;

fn camera() -> Camera {
    Camera::follow(WorldPos::default(), 10., 16. / 9.)
}

#[test]
fn legacy_import_keeps_buttons_pads_and_the_second_player() {
    let desktop = LegacyMap::from_json(LEGACY).unwrap();
    let web = LegacyMap::from_json(&desktop.to_json().unwrap()).unwrap();

    let mut old = InputState::new(desktop.clone());
    old.set_key(winit::keyboard::KeyCode::KeyT, true);
    old.set_key(winit::keyboard::KeyCode::KeyJ, true);
    old.set_key(winit::keyboard::KeyCode::ArrowLeft, true);
    old.set_key(winit::keyboard::KeyCode::Backspace, true);
    old.set_pad_button(0, runtime::bindings::PadButton::South, true);
    let expected = old.take_tick_inputs(&camera(), VIEWPORT);
    assert_ne!(expected.players[0].buttons, 0);
    assert_ne!(expected.players[1].buttons, 0);
    assert_eq!(expected.players[1].axis[0], -1);
    assert_ne!(expected, Inputs::default());

    for legacy in [desktop, web] {
        let mut live = LiveInput::new(import_legacy(&legacy).unwrap(), VIEWPORT);
        let actual = {
            live.ingest(&[
                H::Device(D::PadConnected(7)),
                H::Device(D::PadButton(7, PadButton::South, true)),
                H::Device(D::Key(KeyCode::KeyT, true)),
                H::Device(D::Key(KeyCode::KeyJ, true)),
                H::Device(D::Key(KeyCode::ArrowLeft, true)),
                H::Device(D::Key(KeyCode::Backspace, true)),
            ]);
            live.sample(&DefaultResolver, &camera(), game::Space::Screen)
        };
        assert_eq!(actual, expected);
    }
}

#[test]
fn legacy_import_adds_the_left_stick_and_keeps_omitted_actions_unbound() {
    let legacy = LegacyMap::from_json(LEGACY).unwrap();
    let map: ActionMap = import_legacy(&legacy).unwrap();
    assert_eq!(map.deadzone(), 0.3);
    let mut live = LiveInput::new(map, VIEWPORT);
    live.ingest(&[
        H::Device(D::PadConnected(7)),
        H::Device(D::PadAxis(7, PadAxis::LeftX, 0.75)),
        H::Device(D::PadAxis(7, PadAxis::LeftY, -0.75)),
    ]);
    let out = live.sample(&DefaultResolver, &camera(), game::Space::Screen);
    assert_eq!(out.players[0].axis, [1, -1]);
    assert_eq!(out.players[0].buttons, 0);
}
