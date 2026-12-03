use crate::input_fixture::{Fixture, VIEWPORT, fixture};
use crate::input_resolver::manifest;
use crate::input_script::Script;
use crate::input_settings_store::{MemoryProfiles, Profiles};
use game::{Inputs, PlayerInput};
use runtime::input::{
    ActionManifest, Binding, DeviceEvent as D, DigitalSource, HostEvent as H, KeyCode, PadAxis,
};

fn confirm_keys(input: &mut Fixture, expected: [u16; 2]) {
    for (key, buttons) in [KeyCode::KeyJ, KeyCode::KeyE].into_iter().zip(expected) {
        assert_eq!(
            input.tick(&[H::Device(D::Key(key, true))]).players[0].buttons,
            buttons
        );
        input.tick(&[H::Device(D::Key(key, false))]);
    }
}

fn rebound() -> Binding {
    Binding::Button(vec![DigitalSource::Key(KeyCode::KeyE)])
}

pub fn changes_at_tick_boundary(
    manifest: &ActionManifest,
    input: &mut Fixture,
    records: &mut impl Profiles,
) {
    let game = "pong";
    confirm_keys(input, [1, 0]);
    for (replacement, before, after) in [
        (Some(rebound()), [1, 0], [0, 1]),
        (Some(Binding::Button(vec![])), [0, 1], [0, 0]),
        (None, [0, 0], [1, 0]),
    ] {
        confirm_keys(input, before);
        records
            .edit(game, manifest, 0, "action", replacement.clone())
            .unwrap();
        assert!(input.frame(&mut Script::new(), 0).is_empty());
        assert!(records.apply(&mut input.live));
        assert!(!records.apply(&mut input.live));
        confirm_keys(input, after);

        let saved: serde_json::Value = serde_json::from_slice(records.bytes()).unwrap();
        let stored = &saved[game]["overrides"][0]["action"];
        match replacement {
            Some(binding) => assert_eq!(*stored, serde_json::to_value(binding).unwrap()),
            None => assert!(saved[game]["overrides"][0].get("action").is_none()),
        }
        let mut restarted = fixture();
        let mut reloaded = MemoryProfiles::from_bytes(records.bytes().to_vec());
        assert!(reloaded.load(game, manifest).is_empty());
        assert!(reloaded.apply(&mut restarted.live));
        confirm_keys(&mut restarted, after);
        assert!(reloaded.load("lantern", manifest).is_empty());
        reloaded.apply(&mut restarted.live);
        confirm_keys(&mut restarted, [1, 0]);
    }
}

pub fn invalid_profile_case<P: Profiles>(records: impl FnOnce(Vec<u8>) -> P) {
    let manifest = manifest();
    let saved = serde_json::json!({
        "pong": {"version":1,"overrides":[
            {"action":{"Button":[{"Key":"Bogus"}]},"move_x":{"Button":[]}},
            {"action":{"Button":[{"Key":"KeyE"}]}}, {}, {}
        ]},
        "lantern": {"version":99,"overrides":[{},{},{},{}]}
    });
    let mut records = records(serde_json::to_vec(&saved).unwrap());
    let mut input = fixture();
    assert_eq!(records.load("pong", &manifest), ["0/action", "0/move_x"]);
    assert!(records.apply(&mut input.live));
    confirm_keys(&mut input, [1, 0]);
    let out = input.tick(&[H::Device(D::Key(KeyCode::KeyE, true))]);
    assert_eq!(out.players[1].buttons, 1);
    input.tick(&[H::Device(D::Key(KeyCode::KeyE, false))]);
    assert_eq!(
        input
            .tick(&[H::Device(D::Key(KeyCode::KeyD, true))])
            .players[0]
            .axis,
        [1, 0]
    );

    let before = records.bytes().to_vec();
    records.fail_writes(true);
    assert!(
        records
            .edit("pong", &manifest, 0, "action", Some(rebound()))
            .is_err()
    );
    assert_eq!(records.bytes(), before);
    assert!(!records.apply(&mut input.live));
    confirm_keys(&mut input, [1, 0]);
    records.fail_writes(false);
    assert!(
        records
            .edit("pong", &manifest, 0, "move_x", Some(rebound()))
            .is_err()
    );
    assert!(!records.apply(&mut input.live));
    assert_eq!(records.load("lantern", &manifest), ["profile"]);
    assert!(records.apply(&mut input.live));
    assert_eq!(
        input
            .tick(&[H::Device(D::Key(KeyCode::KeyE, true))])
            .players[1]
            .buttons,
        0
    );
}

pub fn legacy_parity_cases(
    import: impl Fn(
        &runtime::bindings::ActionMap,
    ) -> Result<runtime::input::ActionMap, runtime::input::BindingsError>,
) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/input-contract/legacy-bindings.json");
    let bytes = std::fs::read_to_string(path).unwrap();
    let desktop_map = runtime::bindings::ActionMap::from_json(&bytes).unwrap();
    let web_map = runtime::bindings::ActionMap::from_json(&desktop_map.to_json().unwrap()).unwrap();
    let mut expected = Inputs::default();
    expected.players[0] = PlayerInput {
        axis: [1, -1],
        buttons: 0,
    };
    let mut old = runtime::input_state::InputState::new(desktop_map.clone());
    old.set_pad_stick(0, [0.75, 0.]);
    old.set_key(winit::keyboard::KeyCode::KeyT, true);
    old.set_key(winit::keyboard::KeyCode::KeyJ, true);
    old.set_key(winit::keyboard::KeyCode::Space, true);
    let camera = fixture().camera;
    assert_eq!(old.take_tick_inputs(&camera, VIEWPORT), expected);
    for map in [desktop_map, web_map] {
        let mut input = fixture();
        input.live.set_map(import(&map).unwrap());
        let actual = input.tick(&[
            H::Device(D::PadConnected(7)),
            H::Device(D::PadAxis(7, PadAxis::LeftX, 0.75)),
            H::Device(D::Key(KeyCode::KeyT, true)),
            H::Device(D::Key(KeyCode::KeyJ, true)),
            H::Device(D::Key(KeyCode::Space, true)),
        ]);
        assert_eq!(actual, expected);
    }
}
