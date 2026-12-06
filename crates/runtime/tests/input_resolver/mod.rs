//! Replaceable resolver and manifests used by the conformance cases.

use std::collections::HashSet;

use game::PlayerInput;
use runtime::input::{
    ActionManifest, ActionMap, AimSource, AxisSlot, AxisSource, Binding, BindingResolver, Controls,
    DigitalSource, KeyCode, MouseButton, PadAxis, PadButton, RecordedControl, SignedAxis,
};

pub fn manifest() -> ActionManifest {
    use DigitalSource::{Key, Mouse, Pad, Tap};
    let mut manifest = ActionManifest {
        targets: [
            ("action".into(), RecordedControl::Button(0)),
            ("move_x".into(), RecordedControl::Axis(AxisSlot::X)),
            ("move_y".into(), RecordedControl::Axis(AxisSlot::Y)),
            ("aim".into(), RecordedControl::Aim),
        ]
        .into(),
        ..ActionManifest::default()
    };
    for bindings in &mut manifest.defaults {
        bindings.insert(
            "action".into(),
            Binding::Button(vec![Pad(PadButton::South)]),
        );
        bindings.insert(
            "move_x".into(),
            axis(vec![], vec![], vec![AxisSource::Pad(PadAxis::LeftX)]),
        );
        bindings.insert(
            "move_y".into(),
            axis(vec![], vec![], vec![AxisSource::Pad(PadAxis::LeftY)]),
        );
    }
    let first = &mut manifest.defaults[0];
    first.insert(
        "action".into(),
        Binding::Button(vec![
            Pad(PadButton::South),
            Key(KeyCode::KeyJ),
            Mouse(MouseButton::Left),
            Tap,
        ]),
    );
    first.insert(
        "move_x".into(),
        axis(
            vec![Key(KeyCode::KeyA)],
            vec![Key(KeyCode::KeyD)],
            vec![
                AxisSource::Pad(PadAxis::LeftX),
                AxisSource::DragX,
                AxisSource::Pinch,
            ],
        ),
    );
    first.insert(
        "move_y".into(),
        axis(
            vec![Key(KeyCode::KeyS)],
            vec![Key(KeyCode::KeyW)],
            vec![AxisSource::Pad(PadAxis::LeftY), AxisSource::DragY],
        ),
    );
    first.insert(
        "aim".into(),
        Binding::Aim(vec![AimSource::Pad([PadAxis::RightX, PadAxis::RightY])]),
    );
    manifest
}

pub fn axis(
    negative: Vec<DigitalSource>,
    positive: Vec<DigitalSource>,
    sources: Vec<AxisSource>,
) -> Binding {
    Binding::Axis {
        negative,
        positive,
        analog: sources
            .into_iter()
            .map(|source| SignedAxis {
                source,
                inverted: false,
            })
            .collect(),
    }
}

pub struct TestResolver;

impl BindingResolver for TestResolver {
    fn resolve(&self, map: &ActionMap, controls: &Controls) -> [PlayerInput; 4] {
        std::array::from_fn(|player| {
            let down = |sources: &[DigitalSource]| {
                sources.iter().any(|source| controls.down(player, source))
            };
            let mut slot = PlayerInput::default();
            for (target, binding) in map.bindings(player) {
                match (target, binding) {
                    (RecordedControl::Button(bit), Binding::Button(sources)) if down(sources) => {
                        slot.buttons |= 1 << bit;
                    }
                    (
                        RecordedControl::Axis(axis),
                        Binding::Axis {
                            negative,
                            positive,
                            analog,
                        },
                    ) => {
                        let digital = i16::from(down(positive)) - i16::from(down(negative));
                        let analog: HashSet<_> = analog.iter().collect();
                        let analog: i16 = analog
                            .into_iter()
                            .map(|binding| {
                                let sign = i16::from(controls.direction(player, &binding.source));
                                if binding.inverted { -sign } else { sign }
                            })
                            .sum();
                        let component = match axis {
                            AxisSlot::X => 0,
                            AxisSlot::Y => 1,
                        };
                        slot.axis[component] = (digital + analog).clamp(-1, 1) as i8;
                    }
                    _ => {}
                }
            }
            slot
        })
    }

    fn resolve_aim(&self, map: &ActionMap, controls: &Controls) -> [Option<[i16; 2]>; 4] {
        std::array::from_fn(|player| {
            let Binding::Aim(sources) = map.bindings(player).find_map(|(target, binding)| {
                (target == RecordedControl::Aim).then_some(binding)
            })?
            else {
                return None;
            };
            sources
                .iter()
                .filter_map(|source| controls.aim(player, source))
                .max_by_key(|&[x, y]| (i64::from(x).pow(2) + i64::from(y).pow(2), x, y))
        })
    }
}
