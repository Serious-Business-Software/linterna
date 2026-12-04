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

/// Convert one legacy desktop or browser full-map import into a validated shared map.
/// Omitted actions stay unbound and the formerly implicit left stick is added to both axes.
pub fn import_legacy(legacy: &LegacyMap) -> Result<ActionMap, BindingsError> {
    let buttons = [
        ("action", LegacyAction::Action),
        ("start", LegacyAction::Start),
        ("back", LegacyAction::Back),
        ("secondary", LegacyAction::Secondary),
        ("run", LegacyAction::Run),
        ("interact", LegacyAction::Interact),
        ("sleep", LegacyAction::Sleep),
    ];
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
    let manifest = ActionManifest {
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
                .map(|&(name, action)| {
                    (name.into(), Binding::Button(digital(legacy, slot, action)))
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
    };
    ActionMap::from_profile(&manifest, &Default::default())
}

/// A descriptive alias for [`import_legacy`].
pub fn legacy_import(legacy: &LegacyMap) -> Result<ActionMap, BindingsError> {
    import_legacy(legacy)
}
