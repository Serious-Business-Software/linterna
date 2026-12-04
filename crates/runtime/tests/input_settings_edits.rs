//! Editing a saved profile validates first, so a rejected edit leaves the document untouched.

use runtime::input::{
    ActionManifest, ActionMap, AxisSlot, AxisSource, Binding, ControlsSettings, DigitalSource,
    KeyCode, PadAxis, PlayerBindings, RecordedControl, SignedAxis,
};

fn manifest() -> ActionManifest {
    let mut defaults = PlayerBindings::new();
    defaults.insert(
        "action".into(),
        Binding::Button(vec![DigitalSource::Key(KeyCode::KeyJ)]),
    );
    defaults.insert(
        "move_x".into(),
        Binding::Axis {
            negative: vec![DigitalSource::Key(KeyCode::KeyA)],
            positive: vec![DigitalSource::Key(KeyCode::KeyD)],
            analog: vec![SignedAxis {
                source: AxisSource::Pad(PadAxis::LeftX),
                inverted: false,
            }],
        },
    );
    ActionManifest {
        targets: [
            ("action", RecordedControl::Button(0)),
            ("move_x", RecordedControl::Axis(AxisSlot::X)),
        ]
        .into_iter()
        .map(|(name, target)| (name.to_owned(), target))
        .collect(),
        defaults: std::array::from_fn(|_| defaults.clone()),
        stick_deadzone: 0.25,
    }
}

fn key(code: KeyCode) -> Option<Binding> {
    Some(Binding::Button(vec![DigitalSource::Key(code)]))
}

#[test]
fn edits_replace_clear_and_reset_saved_entries() {
    let manifest = manifest();
    let mut settings = ControlsSettings::default();
    settings
        .edit("pong", &manifest, 0, "action", key(KeyCode::KeyE))
        .unwrap();
    assert_eq!(
        settings.encode(),
        r#"{"pong":{"version":1,"overrides":[{"action":{"Button":[{"Key":"KeyE"}]}},{},{},{}]}}"#
    );
    settings
        .edit("pong", &manifest, 2, "action", key(KeyCode::KeyQ))
        .unwrap();
    let profile = settings.profile("pong").unwrap();
    assert_eq!(profile.version, 1);
    assert_eq!(
        profile.overrides[2]["action"],
        Binding::Button(vec![DigitalSource::Key(KeyCode::KeyQ)])
    );
    settings
        .edit("pong", &manifest, 0, "action", key(KeyCode::KeyR))
        .unwrap();
    let first = &settings.profile("pong").unwrap().overrides[0];
    assert_eq!(
        first["action"],
        Binding::Button(vec![DigitalSource::Key(KeyCode::KeyR)])
    );
    assert_eq!(first.len(), 1);
    settings.edit("pong", &manifest, 0, "action", None).unwrap();
    assert_eq!(
        settings.encode(),
        r#"{"pong":{"version":1,"overrides":[{},{},{"action":{"Button":[{"Key":"KeyQ"}]}},{}]}}"#
    );
    settings.reset("pong", &manifest, 2).unwrap();
    assert!(settings.profile("pong").is_none());
    assert!(settings.is_empty());
    let (overrides, diagnostics) = settings.overrides("pong", &manifest);
    assert!(diagnostics.is_empty());
    let map = ActionMap::from_profile(&manifest, &overrides).unwrap();
    assert_eq!(
        map.binding(0, "action"),
        Some(&Binding::Button(vec![DigitalSource::Key(KeyCode::KeyJ)]))
    );
    settings
        .edit("pong", &manifest, 1, "action", key(KeyCode::KeyE))
        .unwrap();
    settings
        .edit("pong", &manifest, 2, "action", key(KeyCode::KeyQ))
        .unwrap();
    settings.reset("pong", &manifest, 2).unwrap();
    assert_eq!(
        settings.encode(),
        r#"{"pong":{"version":1,"overrides":[{},{"action":{"Button":[{"Key":"KeyE"}]}},{},{}]}}"#
    );
}

#[test]
fn a_rejected_edit_keeps_the_saved_document() {
    let manifest = manifest();
    let mut settings = ControlsSettings::default();
    settings
        .edit("pong", &manifest, 0, "action", key(KeyCode::KeyE))
        .unwrap();
    let before = settings.encode();
    let axis = Some(Binding::Axis {
        negative: vec![],
        positive: vec![DigitalSource::Key(KeyCode::KeyW)],
        analog: vec![],
    });
    assert!(
        settings
            .edit("pong", &manifest, 0, "action", axis.clone())
            .is_err()
    );
    assert!(
        settings
            .edit("pong", &manifest, 0, "move_x", key(KeyCode::KeyW))
            .is_err()
    );
    assert!(
        settings
            .edit("pong", &manifest, 0, "look", key(KeyCode::KeyW))
            .is_err()
    );
    assert!(
        settings
            .edit("pong", &manifest, 4, "action", key(KeyCode::KeyW))
            .is_err()
    );
    assert!(settings.reset("pong", &manifest, 4).is_err());
    assert_eq!(settings.encode(), before);
    assert!(
        settings
            .edit("lantern", &manifest, 0, "look", key(KeyCode::KeyW))
            .is_err()
    );
    assert_eq!(settings.encode(), before);
    let mut repaired = ControlsSettings::decode(&before).0;
    repaired.edit("pong", &manifest, 1, "move_x", axis).unwrap();
    assert_eq!(
        repaired.profile("pong").unwrap().overrides[1]["move_x"],
        Binding::Axis {
            negative: vec![],
            positive: vec![DigitalSource::Key(KeyCode::KeyW)],
            analog: vec![],
        }
    );
    assert!(repaired.reset("survival", &manifest, 0).is_ok());
    assert!(repaired.profile("survival").is_none());
    assert!(repaired.profile("pong").is_some());
}
