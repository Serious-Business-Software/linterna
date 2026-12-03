use crate::input_resolver::manifest;
use game::{Inputs, PlayerInput};
use runtime::input::{
    ActionMap, AxisSource, Binding, BindingResolver, ControlSnapshot, Controls, DigitalSource,
    KeyCode, PadAxis, RecordedControl, SignedAxis,
};

pub fn assert_named_targets(resolver: &dyn BindingResolver) {
    use DigitalSource::Key;

    let mut manifest = manifest();
    manifest.defaults[0].remove("action");
    manifest
        .targets
        .insert("jump".into(), RecordedControl::Button(12));
    manifest.defaults[0].insert(
        "jump".into(),
        Binding::Button(vec![
            Key(KeyCode::Space),
            Key(KeyCode::KeyJ),
            Key(KeyCode::Space),
        ]),
    );
    manifest.defaults[0].insert(
        "move_x".into(),
        Binding::Axis {
            negative: vec![Key(KeyCode::KeyA), Key(KeyCode::KeyA)],
            positive: vec![Key(KeyCode::KeyD)],
            analog: vec![
                SignedAxis {
                    source: AxisSource::Pad(PadAxis::RightX),
                    inverted: true,
                },
                SignedAxis {
                    source: AxisSource::Pad(PadAxis::RightX),
                    inverted: true,
                },
                SignedAxis {
                    source: AxisSource::Pad(PadAxis::LeftX),
                    inverted: false,
                },
            ],
        },
    );
    let mut players: [ControlSnapshot; 4] = Default::default();
    players[0]
        .down
        .extend([KeyCode::Space, KeyCode::KeyJ, KeyCode::KeyA, KeyCode::KeyD].map(Key));
    players[0]
        .directions
        .insert(AxisSource::Pad(PadAxis::RightX), 1);
    let map = ActionMap::from_profile(&manifest, &Default::default()).unwrap();
    let first = resolver.resolve(&map, &Controls::from_players(players));

    let mut players: [ControlSnapshot; 4] = Default::default();
    players[0]
        .down
        .extend([KeyCode::KeyJ, KeyCode::KeyA, KeyCode::KeyD].map(Key));
    players[0].directions.extend([
        (AxisSource::Pad(PadAxis::RightX), 1),
        (AxisSource::Pad(PadAxis::LeftX), 1),
    ]);
    let controls = Controls::from_players(players);
    let second = resolver.resolve(&map, &controls);

    manifest
        .targets
        .insert("jump".into(), RecordedControl::Button(1));
    let another_game = ActionMap::from_profile(&manifest, &Default::default()).unwrap();
    let third = resolver.resolve(&another_game, &controls);

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/input-contract/named-bindings.json");
    let expected: [Inputs; 3] = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let expected: [[PlayerInput; 4]; 3] = expected.map(|input| input.players);
    assert_eq!([first, second, third], expected);
}
