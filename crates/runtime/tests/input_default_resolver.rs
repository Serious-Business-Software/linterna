//! The production resolver maps named bindings onto the recorded player slots.

use game::PlayerInput;
use runtime::input::{
    ActionManifest, ActionMap, AxisSlot, AxisSource, Binding, BindingResolver, ControlSnapshot,
    Controls, DefaultResolver, DigitalSource, KeyCode, PadAxis, RecordedControl, SignedAxis,
};

fn map() -> ActionMap {
    use DigitalSource::Key;
    let mut manifest = ActionManifest {
        targets: [
            ("jump".into(), RecordedControl::Button(0)),
            ("move_x".into(), RecordedControl::Axis(AxisSlot::X)),
        ]
        .into(),
        ..ActionManifest::default()
    };
    manifest.defaults[0].insert(
        "jump".into(),
        Binding::Button(vec![Key(KeyCode::Space), Key(KeyCode::KeyJ)]),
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
    ActionMap::from_profile(&manifest, &Default::default()).unwrap()
}

#[test]
fn digital_sources_or_and_analog_signs_add_once_per_binding() {
    let mut players: [ControlSnapshot; 4] = Default::default();
    players[0].down.extend([
        DigitalSource::Key(KeyCode::Space),
        DigitalSource::Key(KeyCode::KeyA),
        DigitalSource::Key(KeyCode::KeyD),
    ]);
    players[0]
        .directions
        .insert(AxisSource::Pad(PadAxis::RightX), 1);
    players[0]
        .directions
        .insert(AxisSource::Pad(PadAxis::LeftX), 1);
    let out = DefaultResolver.resolve(&map(), &Controls::from_players(players));
    assert_eq!(out[0].buttons, 1);
    // Right is inverted to -1, the duplicate is ignored, left is +1: the sum clamps to 0.
    assert_eq!(out[0].axis, [0, 0]);
    assert_eq!(out[1], PlayerInput::default());
}

#[test]
fn analog_sign_alone_reaches_the_axis_and_clamps() {
    let mut players: [ControlSnapshot; 4] = Default::default();
    players[0]
        .directions
        .insert(AxisSource::Pad(PadAxis::LeftX), -1);
    let out = DefaultResolver.resolve(&map(), &Controls::from_players(players));
    assert_eq!(out[0].axis, [-1, 0]);
    assert_eq!(out[0].buttons, 0);
}

#[test]
fn aim_uses_the_strongest_bound_stick() {
    use game::PlayerInput;
    use runtime::input::{AimSource, Binding};
    let mut manifest = ActionManifest {
        targets: [("aim".into(), RecordedControl::Aim)].into(),
        ..ActionManifest::default()
    };
    manifest.defaults[0].insert(
        "aim".into(),
        Binding::Aim(vec![
            AimSource::Pad([PadAxis::LeftX, PadAxis::LeftY]),
            AimSource::Pad([PadAxis::RightX, PadAxis::RightY]),
        ]),
    );
    let map = ActionMap::from_profile(&manifest, &Default::default()).unwrap();
    let mut players: [ControlSnapshot; 4] = Default::default();
    players[0]
        .aim
        .insert(AimSource::Pad([PadAxis::LeftX, PadAxis::LeftY]), [1, 0]);
    players[0].aim.insert(
        AimSource::Pad([PadAxis::RightX, PadAxis::RightY]),
        [300, -400],
    );
    let controls = Controls::from_players(players);
    let out = DefaultResolver.resolve_aim(&map, &controls);
    assert_eq!(out, [Some([300, -400]), None, None, None]);
    assert_eq!(
        DefaultResolver.resolve(&map, &controls),
        [PlayerInput::default(); 4]
    );
}
