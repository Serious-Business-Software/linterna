//! Binding names map to stable recorded controls.

use runtime::input::{
    ActionManifest, ActionMap, AimSource, AxisSlot, AxisSource, Binding, DigitalSource, KeyCode,
    PadAxis, PlayerBindings, RecordedControl, SignedAxis,
};

#[test]
fn profiles_validate_targets_and_replace_whole_bindings() {
    let targets = [
        ("jump".into(), RecordedControl::Button(15)),
        ("turn".into(), RecordedControl::Axis(AxisSlot::X)),
        ("aim".into(), RecordedControl::Aim),
    ];
    let mut manifest = ActionManifest {
        targets: targets.into(),
        ..ActionManifest::default()
    };
    let turn = Binding::Axis {
        negative: vec![],
        positive: vec![],
        analog: vec![SignedAxis {
            source: AxisSource::Pad(PadAxis::LeftX),
            inverted: true,
        }],
    };
    let aim = Binding::Aim(vec![AimSource::Pad([PadAxis::RightX, PadAxis::RightY])]);
    let button = Binding::Button(vec![DigitalSource::Key(KeyCode::Space)]);
    manifest.defaults[0] = [
        ("jump".into(), button),
        ("turn".into(), turn.clone()),
        ("aim".into(), aim.clone()),
    ]
    .into();
    let mut overrides: [PlayerBindings; 4] = Default::default();
    let unbound = Binding::Button(vec![]);
    overrides[0].insert("jump".into(), unbound.clone());

    let map = ActionMap::from_profile(&manifest, &overrides).unwrap();
    assert_eq!(map.deadzone(), 0.25);
    assert_eq!(map.binding(0, "jump"), Some(&unbound));
    assert_eq!(map.binding(0, "turn"), Some(&turn));
    assert_eq!(map.binding(0, "aim"), Some(&aim));
    assert_eq!(map.bindings(0).count(), 3);
    assert_eq!(map.bindings(4).count(), 0);

    overrides[1].insert("missing".into(), unbound.clone());
    assert!(ActionMap::from_profile(&manifest, &overrides).is_err());
    overrides[1].clear();
    overrides[0].insert("turn".into(), unbound);
    assert!(ActionMap::from_profile(&manifest, &overrides).is_err());
    overrides[0].remove("turn");
    overrides[0].insert(
        "aim".into(),
        Binding::Aim(vec![AimSource::Pad([PadAxis::LeftX, PadAxis::RightY])]),
    );
    assert!(ActionMap::from_profile(&manifest, &overrides).is_err());
    overrides[0].remove("aim");

    manifest
        .targets
        .insert("bad".into(), RecordedControl::Button(16));
    assert!(ActionMap::from_profile(&manifest, &overrides).is_err());
    manifest
        .targets
        .insert("bad".into(), RecordedControl::Button(15));
    assert!(ActionMap::from_profile(&manifest, &overrides).is_err());
    manifest.targets.remove("bad");
    for deadzone in [-0.1, 1., f32::NAN, f32::INFINITY] {
        manifest.stick_deadzone = deadzone;
        assert!(ActionMap::from_profile(&manifest, &overrides).is_err());
    }
}
