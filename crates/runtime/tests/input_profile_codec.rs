//! The controls profile codec is versioned, round-trips, and rejects corrupt input.

use runtime::input::{
    AxisSource, Binding, BindingProfile, DigitalSource, KeyCode, MouseButton, PadAxis, PadButton,
    PlayerBindings, ProfileError, SignedAxis,
};

fn profile() -> BindingProfile {
    let mut first = PlayerBindings::new();
    first.insert(
        "action".into(),
        Binding::Button(vec![
            DigitalSource::Key(KeyCode::KeyE),
            DigitalSource::Mouse(MouseButton::Left),
            DigitalSource::Pad(PadButton::South),
            DigitalSource::Tap,
        ]),
    );
    first.insert(
        "move_x".into(),
        Binding::Axis {
            negative: vec![DigitalSource::Key(KeyCode::KeyA)],
            positive: vec![DigitalSource::Key(KeyCode::KeyD)],
            analog: vec![
                SignedAxis {
                    source: AxisSource::Pad(PadAxis::LeftX),
                    inverted: false,
                },
                SignedAxis {
                    source: AxisSource::DragX,
                    inverted: true,
                },
            ],
        },
    );
    let mut second = PlayerBindings::new();
    second.insert("aim".into(), Binding::Aim(vec![]));
    BindingProfile {
        version: 1,
        overrides: [first, second, Default::default(), Default::default()],
    }
}

#[test]
fn profiles_round_trip_through_their_own_text() {
    let profile = profile();
    let text = profile.encode();
    assert_eq!(BindingProfile::decode(&text).unwrap(), profile);
    assert_eq!(profile.encode(), text);
    let empty = BindingProfile::default();
    assert_eq!(empty.encode(), r#"{"version":1,"overrides":[{},{},{},{}]}"#);
    assert_eq!(BindingProfile::decode(&empty.encode()).unwrap(), empty);
}

#[test]
fn a_new_profile_is_the_current_version_with_no_overrides() {
    let profile = BindingProfile::default();
    assert_eq!(profile.version, runtime::input::PROFILE_VERSION);
    let none: [PlayerBindings; 4] = Default::default();
    assert_eq!(profile.overrides, none);
}

#[test]
fn corrupt_profiles_are_rejected() {
    for text in [
        "",
        "{",
        "[]",
        "null",
        r#"{"version":1}"#,
        r#"{"version":1,"overrides":[{},{},{}]}"#,
        r#"{"version":1,"overrides":[{},{},{},{},{}]}"#,
        r#"{"version":1,"overrides":[null,{},{},{}]}"#,
        r#"{"version":1,"overrides":[{},{},{},{}],"extra":0}"#,
        r#"{"version":1,"overrides":[{"action":{"Bogus":[]}},{},{},{}]}"#,
        r#"{"version":1,"overrides":[{"action":{"Button":[{"Key":"KeyBogus"}]}},{},{},{}]}"#,
        r#"{"version":1,"overrides":[{"action":{"Button":[]}},{},{},{}],"version":1}"#,
    ] {
        assert!(
            matches!(BindingProfile::decode(text), Err(ProfileError::Corrupt(_))),
            "accepted corrupt profile: {text}"
        );
    }
}

#[test]
fn other_versions_are_rejected() {
    for version in [0, 2, u32::MAX] {
        let text = format!(r#"{{"version":{version},"overrides":[{{}},{{}},{{}},{{}}]}}"#);
        assert_eq!(
            BindingProfile::decode(&text),
            Err(ProfileError::Version(version))
        );
    }
}
