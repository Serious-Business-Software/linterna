//! DragonBones IK and event timelines (rules 10, 16 and 31). An IK frame's `weight` is the mix and interpolates;
//! its `bendPositive`, inverted like the setup's, holds until the next frame. The animation's own `frame` list
//! carries events by name; DragonBones has no event definitions, so each name met becomes one, with no default
//! values, and a key's first int and first string are its values (an event's `bone` places it, which Linterna's
//! events do not, so it is not read).

use super::dragonbones::{Reader, boolish};
use super::dragonbones_anim::{Clock, Unit};
use super::event_lines;
use super::{ImportError, Obj, Read};
use skel::{EventData, EventValues, IkData, Timeline};

const ONE: i64 = 65536;

impl Reader<'_, '_, '_> {
    pub(super) fn ik_timelines(
        &mut self,
        a: &Obj,
        ik: &[IkData],
        clock: Clock,
    ) -> Read<Vec<Timeline>> {
        let mut out = Vec::new();
        for raw in a.items("ik")? {
            let t = Obj::parse(raw.get(), format!("an IK timeline of {}", a.what))?;
            let name = t.str("name")?.unwrap_or_default();
            let t = Obj {
                what: format!("{} IK {name:?}", a.what),
                ..t
            };
            if self.dropped_ik.contains(&name) {
                continue;
            }
            let Some(constraint) = ik.iter().position(|k| k.name == name) else {
                return Err(ImportError::one(format!(
                    "{}: unknown IK constraint",
                    t.what
                )));
            };
            self.timeline_options(&t, &["frame"])?;
            let frames = self.frames(&t.items("frame")?, clock, &t.what)?;
            let keys = self.channel(&frames, ("weight", Unit::Factor, ONE), false)?;
            let bends = frames
                .iter()
                .map(|(time, f)| Ok((*time, !boolish(f, "bendPositive", true)?)));
            let bends = bends.collect::<Read<Vec<_>>>()?;
            let constraint = constraint as u16;
            out.push(Timeline::IkMix { constraint, keys });
            out.push(Timeline::IkBend {
                constraint,
                keys: bends,
            });
        }
        Ok(out)
    }

    /// The animation's own frames: their events become event keys, named in the skeleton's event list as they
    /// are first met. A timeline's keys need distinct times, so a frame's second event goes in a second timeline,
    /// which fires after the first at the same time. Sound events and animation actions are features.
    pub(super) fn event_timelines(&mut self, a: &Obj, clock: Clock) -> Read<Vec<Timeline>> {
        let mut keys = Vec::new();
        for (time, f) in self.frames_in(&a.items("frame")?, clock, &a.what, true)? {
            // The older single form, an event's name alone, fires before the frame's list.
            if let Some(name) = f.str("event")? {
                keys.push((time, self.event_index(name), EventValues::default()));
            }
            for raw in f.items("events")? {
                let e = Obj::parse(raw.get(), format!("an event at {time} us in {}", a.what))?;
                let i = self.event_index(e.str("name")?.unwrap_or_default());
                let ints: Vec<i32> = e.de("ints")?.unwrap_or_default();
                let strings: Vec<String> = e.de("strings")?.unwrap_or_default();
                if ints.len() > 1 || strings.len() > 1 || !e.list("floats")?.is_empty() {
                    self.features
                        .unsupported("event values beyond one int and one string", &e.what);
                }
                let values = EventValues {
                    int: ints.first().copied().unwrap_or(0),
                    string: strings.into_iter().next(),
                };
                keys.push((time, i, values));
            }
            for (key, feature) in [
                ("sound", "sound events"),
                ("action", "animation actions"),
                ("actions", "actions"),
            ] {
                if f.raw(key).is_some() {
                    self.features.unsupported(feature, &f.what);
                }
            }
        }
        Ok(event_lines(keys))
    }

    /// The index of the event `name`, added to the skeleton's events when first met.
    fn event_index(&mut self, name: String) -> u16 {
        match self.events.iter().position(|d| d.name == name) {
            Some(i) => i as u16,
            None => {
                self.events.push(EventData {
                    name,
                    int: 0,
                    string: None,
                });
                (self.events.len() - 1) as u16
            }
        }
    }
}
