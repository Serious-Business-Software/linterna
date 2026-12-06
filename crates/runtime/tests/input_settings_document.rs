//! The settings document decodes entry by entry, so one bad entry never hides a good one.

use runtime::input::{
    ActionManifest, ActionMap, AimSource, AxisSlot, AxisSource, Binding, BindingProfile,
    ControlsSettings, Diagnostic, DigitalSource, KeyCode, PadAxis, PlayerBindings, RecordedControl,
    SignedAxis,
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
    defaults.insert(
        "aim".into(),
        Binding::Aim(vec![AimSource::Pad([PadAxis::RightX, PadAxis::RightY])]),
    );
    ActionManifest {
        targets: [
            ("action", RecordedControl::Button(0)),
            ("move_x", RecordedControl::Axis(AxisSlot::X)),
            ("aim", RecordedControl::Aim),
        ]
        .into_iter()
        .map(|(name, target)| (name.to_owned(), target))
        .collect(),
        defaults: std::array::from_fn(|_| defaults.clone()),
        stick_deadzone: 0.25,
    }
}

fn pong_profile() -> BindingProfile {
    let mut overrides: [PlayerBindings; 4] = Default::default();
    overrides[0].insert(
        "action".into(),
        Binding::Button(vec![DigitalSource::Key(KeyCode::KeyE)]),
    );
    BindingProfile {
        version: 1,
        overrides,
    }
}

fn render(diagnostics: &[Diagnostic]) -> Vec<String> {
    diagnostics.iter().map(ToString::to_string).collect()
}

const EXPECTED: [&str; 4] = [
    "pong/0/look",
    "pong/0/move_x",
    "pong/2/action",
    "pong/2/aim",
];

fn damaged_pong() -> String {
    r#"{"version":1,"overrides":[
        {"action":{"Button":[{"Key":"KeyE"}]},
         "move_x":{"Button":[]},
         "look":{"Button":[]}},
        {"action":{"Button":[]},"aim":{"Aim":[{"Pad":["LeftX","LeftY"]}]}},
        {"action":{"Axis":{"negative":[],"positive":[],"analog":[]}},
         "move_x":{"Axis":{"negative":[{"Key":"KeyA"}],"positive":[{"Key":"KeyW"}],
            "analog":[{"source":"DragY","inverted":true}]}},
         "aim":{"Button":[]}},
        {"action":{"Button":[{"Key":"KeyBogus"}]}}
    ]}"#
    .to_owned()
}

#[test]
fn a_written_document_reads_back_unchanged() {
    let mut settings = ControlsSettings::default();
    assert!(settings.is_empty());
    assert_eq!(settings.encode(), "{}");
    settings.insert("pong", pong_profile());
    settings.insert("lantern", BindingProfile::default());
    let text = settings.encode();
    assert_eq!(
        text,
        r#"{"lantern":{"version":1,"overrides":[{},{},{},{}]},"pong":{"version":1,"overrides":[{"action":{"Button":[{"Key":"KeyE"}]}},{},{},{}]}}"#
    );
    let (decoded, diagnostics) = ControlsSettings::decode(&text);
    assert!(diagnostics.is_empty());
    assert_eq!(decoded, settings);
    assert_eq!(decoded.profile("pong"), Some(&pong_profile()));
    assert_eq!(decoded.profile("survival"), None);
    let mut foreign = pong_profile();
    foreign.version = 9;
    settings.insert("pong", foreign);
    assert_eq!(settings.profile("pong"), Some(&pong_profile()));
}

#[test]
fn a_damaged_document_or_profile_is_reported_and_skipped() {
    for text in ["", "{", "[]", "null", "3"] {
        let (settings, diagnostics) = ControlsSettings::decode(text);
        assert!(settings.is_empty());
        assert_eq!(render(&diagnostics), ["document"], "input: {text}");
    }
    let text = format!(
        r#"{{"pong":{},"lantern":{{"version":9,"overrides":[{{}},{{}},{{}},{{}}]}},"survival":{{"version":1,"overrides":[{{}}]}}}}"#,
        pong_profile().encode()
    );
    let (settings, diagnostics) = ControlsSettings::decode(&text);
    assert_eq!(settings.profile("pong"), Some(&pong_profile()));
    assert_eq!(settings.profile("lantern"), None);
    assert_eq!(settings.profile("survival"), None);
    assert_eq!(render(&diagnostics), ["lantern", "survival"]);
}

#[test]
fn a_damaged_player_slot_is_reported_and_skipped() {
    let text = r#"{"pong":{"version":1,"overrides":[{},{},[1],{}]}}"#;
    let (settings, diagnostics) = ControlsSettings::decode(text);
    assert_eq!(render(&diagnostics), ["pong/2"]);
    let (overrides, diagnostics) = settings.overrides("pong", &manifest());
    assert!(diagnostics.is_empty());
    let empty: [PlayerBindings; 4] = Default::default();
    assert_eq!(overrides, empty);
}

#[test]
fn overrides_keep_every_valid_entry_and_report_the_rest() {
    let text = format!(r#"{{"pong":{}}}"#, damaged_pong());
    let (settings, diagnostics) = ControlsSettings::decode(&text);
    assert_eq!(render(&diagnostics), ["pong/3/action"]);
    let (overrides, diagnostics) = settings.overrides("pong", &manifest());
    assert_eq!(render(&diagnostics), EXPECTED);
    let mut expected: [PlayerBindings; 4] = Default::default();
    expected[0].insert(
        "action".into(),
        Binding::Button(vec![DigitalSource::Key(KeyCode::KeyE)]),
    );
    expected[1].insert("action".into(), Binding::Button(vec![]));
    expected[1].insert(
        "aim".into(),
        Binding::Aim(vec![AimSource::Pad([PadAxis::LeftX, PadAxis::LeftY])]),
    );
    expected[2].insert(
        "move_x".into(),
        Binding::Axis {
            negative: vec![DigitalSource::Key(KeyCode::KeyA)],
            positive: vec![DigitalSource::Key(KeyCode::KeyW)],
            analog: vec![SignedAxis {
                source: AxisSource::DragY,
                inverted: true,
            }],
        },
    );
    assert_eq!(overrides, expected);
    assert!(ActionMap::from_profile(&manifest(), &overrides).is_ok());
    assert_eq!(
        ActionMap::from_profile(&manifest(), &overrides)
            .unwrap()
            .binding(1, "action"),
        Some(&Binding::Button(vec![]))
    );
    let (none, diagnostics) = settings.overrides("lantern", &manifest());
    let empty: [PlayerBindings; 4] = Default::default();
    assert_eq!(none, empty);
    assert!(diagnostics.is_empty());
}
