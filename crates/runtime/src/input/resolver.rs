use super::{
    ActionMap, AxisSlot, Binding, BindingResolver, Controls, DigitalSource, RecordedControl,
};
use game::PlayerInput;

/// The production resolver. Digital sources on one side are ORed, distinct analog bindings
/// contribute their signed direction, and the total is clamped once.
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultResolver;

impl BindingResolver for DefaultResolver {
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
                        let mut seen = Vec::new();
                        let mut total = 0i16;
                        for binding in analog {
                            if seen.contains(&binding) {
                                continue;
                            }
                            seen.push(binding);
                            let sign = i16::from(controls.direction(player, &binding.source));
                            total += if binding.inverted { -sign } else { sign };
                        }
                        let component = match axis {
                            AxisSlot::X => 0,
                            AxisSlot::Y => 1,
                        };
                        slot.axis[component] = (digital + total).clamp(-1, 1) as i8;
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

/// A descriptive alias for [`DefaultResolver`].
pub type ActionResolver = DefaultResolver;
