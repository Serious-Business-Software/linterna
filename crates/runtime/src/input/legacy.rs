use crate::bindings::{Action as LegacyAction, ActionMap as LegacyMap, InputSource};

use super::{
    ActionManifest, ActionMap, AxisSlot, AxisSource, Binding, BindingsError, DigitalSource,
    PadAxis, RecordedControl,
};

fn digital(legacy: &LegacyMap, slot: usize, action: LegacyAction) -> Vec<DigitalSource> {
    legacy
        .sources(slot, action)
        .iter()
        .map(|source| match source {
            InputSource::Key(key) => DigitalSource::Key(
                serde_json::from_value(serde_json::json!(format!("{key:?}")))
                    .expect("legacy winit key names are input key names"),
            ),
            InputSource::Mouse(button) => DigitalSource::Mouse(*button),
            InputSource::Pad(button) => DigitalSource::Pad(*button),
        })
        .collect()
}

fn axis(negative: Vec<DigitalSource>, positive: Vec<DigitalSource>, stick: AxisSource) -> Binding {
    Binding::Axis {
        negative,
        positive,
        analog: vec![super::SignedAxis {
            source: stick,
            inverted: false,
        }],
    }
}

const BUTTONS: [(&str, LegacyAction); 9] = [
    ("action", LegacyAction::Action),
    ("start", LegacyAction::Start),
    ("back", LegacyAction::Back),
    ("secondary", LegacyAction::Secondary),
    ("run", LegacyAction::Run),
    ("interact", LegacyAction::Interact),
    ("sleep", LegacyAction::Sleep),
    ("shoulder_left", LegacyAction::ShoulderLeft),
    ("shoulder_right", LegacyAction::ShoulderRight),
];

/// Build the desktop manifest from one legacy full map. Omitted actions stay unbound and the
/// formerly implicit left stick is added to both axes.
pub fn legacy_manifest(legacy: &LegacyMap) -> ActionManifest {
    let buttons = BUTTONS;
    let axes = [
        (
            "move_x",
            AxisSlot::X,
            LegacyAction::MoveLeft,
            LegacyAction::MoveRight,
            PadAxis::LeftX,
        ),
        (
            "move_y",
            AxisSlot::Y,
            LegacyAction::MoveDown,
            LegacyAction::MoveUp,
            PadAxis::LeftY,
        ),
    ];
    ActionManifest {
        targets: buttons
            .iter()
            .enumerate()
            .map(|(i, (name, _))| ((*name).into(), RecordedControl::Button(i as u8)))
            .chain(
                axes.iter()
                    .map(|(name, slot, ..)| ((*name).into(), RecordedControl::Axis(*slot))),
            )
            .collect(),
        defaults: std::array::from_fn(|slot| {
            buttons
                .iter()
                .filter_map(|&(name, action)| {
                    let sources = digital(legacy, slot, action);
                    (!sources.is_empty()).then(|| (name.into(), Binding::Button(sources)))
                })
                .chain(axes.iter().map(|&(name, _, negative, positive, stick)| {
                    (
                        name.into(),
                        axis(
                            digital(legacy, slot, negative),
                            digital(legacy, slot, positive),
                            AxisSource::Pad(stick),
                        ),
                    )
                }))
                .collect()
        }),
        stick_deadzone: legacy.deadzone(),
    }
}

/// Convert one legacy desktop or browser full-map import into a validated shared map.
pub fn import_legacy(legacy: &LegacyMap) -> Result<ActionMap, BindingsError> {
    ActionMap::from_profile(&legacy_manifest(legacy), &Default::default())
}

/// The built-in desktop manifest, seeded from the current legacy default map.
pub fn default_manifest() -> ActionManifest {
    legacy_manifest(&LegacyMap::default())
}

/// A descriptive alias for [`import_legacy`].
pub fn legacy_import(legacy: &LegacyMap) -> Result<ActionMap, BindingsError> {
    import_legacy(legacy)
}
