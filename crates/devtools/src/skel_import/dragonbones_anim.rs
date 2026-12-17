//! DragonBones bone animations (rules 8, 10 and 31). A timeline is a list of frames, each lasting `duration`
//! frames of the armature's frame rate; a key's time is the sum of the durations before it. Bone values are offsets
//! from the setup pose (scales multiply it), mirrored to y-up like the setup. A frame's tween runs to the next
//! frame: a `curve` of four numbers is a Bezier through (0, 0) and (1, 1), scaled to the segment; otherwise
//! `tweenEasing` 0 is linear, and a frame without one (or with `null`) holds its value, since exports write
//! `tweenEasing: 0` on every tweened frame. Rotations take the shorter way between keys, as DragonBones does unless
//! `clockwise` asks for whole turns, so each rotation key is unwrapped to within half a turn of the one before it. A
//! rotate frame's `skew` turns the x axis further than the y axis (it adds to `skX` alone), which is a y-axis
//! shear of `-skew` here.

use super::dragonbones::{Reader, fit};
use super::dragonbones_skins::Names;
use super::{ImportError, Obj, Read, length, number};
use serde_json::value::RawValue;
use skel::{Animation, Bezier, BoneChannel, Curve, IkData, Key, Skin, Timeline};

const ONE: i64 = 65536;
/// The keys of a 5.5 animation that this part reads.
const ANIMATION_KEYS: [&str; 12] = [
    "slot",
    "ffd",
    "zOrder",
    "ik",
    "frame",
    "name",
    "duration",
    "playTimes",
    "fadeInTime",
    "scale",
    "userData",
    "bone",
];

/// What the animation reader needs from the setup data.
pub(super) struct Setup<'a> {
    pub(super) ik: &'a [IkData],
    pub(super) skins: &'a [Skin],
    pub(super) names: &'a Names,
}

/// Frames to microseconds at one frame rate (`.0`), in an animation of `.1` frames.
#[derive(Clone, Copy)]
pub(super) struct Clock(pub(super) i64, pub(super) i64);

impl Clock {
    pub(super) fn us(self, frames: i64, what: &str) -> Read<u32> {
        let us = (i128::from(frames) * 2_000_000 + i128::from(self.0)) / (2 * i128::from(self.0));
        u32::try_from(us).map_err(|_| ImportError::one(format!("{what}: a time out of range")))
    }
}

/// `v0 + (v1 - v0) * f` for a raw 16.16 fraction `f`, rounded to nearest.
fn between(v0: i64, v1: i64, f: i64) -> i64 {
    let d = i128::from(v1 - v0) * i128::from(f);
    v0 + i64::try_from((d + i128::from(ONE / 2)).div_euclid(i128::from(ONE))).unwrap_or(0)
}

/// `v` moved by whole turns to within half a turn of `prev` (degrees as raw `Fx`).
fn unwrap(prev: i64, v: i64) -> i64 {
    let turn = 360 * ONE;
    prev + (v - prev + turn / 2).rem_euclid(turn) - turn / 2
}

/// How one field of a frame becomes a channel value.
#[derive(Clone, Copy)]
pub(super) enum Unit {
    /// Degrees mirrored to y-up: negated, as raw `Fx`.
    Turn,
    /// A length times the asset scale; `true` mirrors it (y).
    Len(bool),
    /// A factor or mix, as raw `Fx`.
    Factor,
}

impl Reader<'_, '_, '_> {
    /// A timeline's frames with their times. A frame of no duration before the last, or one starting after the
    /// animation ends, is refused; a last frame that tweens (DragonBones tweens it back to the first frame while the
    /// animation loops) is a feature, and holds its value when ignored.
    pub(super) fn frames<'a>(
        &mut self,
        list: &[&'a RawValue],
        clock: Clock,
        what: &str,
    ) -> Read<Vec<(u32, Obj<'a>)>> {
        self.frames_in(list, clock, what, false)
    }

    /// As `frames`; `stacked` allows frames of no duration anywhere (an event list's frames).
    pub(super) fn frames_in<'a>(
        &mut self,
        list: &[&'a RawValue],
        clock: Clock,
        what: &str,
        stacked: bool,
    ) -> Read<Vec<(u32, Obj<'a>)>> {
        let (mut at, mut out) = (0i64, Vec::with_capacity(list.len()));
        for raw in list {
            let f = Obj::parse(raw.get(), what)?;
            let duration = f.int("duration", 1)?;
            if duration < 0 {
                return Err(ImportError::one(format!("{what}: a negative duration")));
            }
            let last = out.len() + 1 == list.len();
            if duration == 0 && !last && !stacked {
                return Err(ImportError::one(format!(
                    "{what}: a frame of no duration before the last"
                )));
            }
            if at > clock.1 {
                return Err(ImportError::one(format!(
                    "{what}: a frame starts after the animation ends"
                )));
            }
            let tweens = !f.list("curve")?.is_empty()
                || f.raw("tweenEasing").is_some_and(|e| e.get() != "null");
            if last && duration > 0 && tweens && list.len() > 1 && at < clock.1 {
                self.features
                    .unsupported("tweens from the last frame to the first", what);
            }
            out.push((clock.us(at, what)?, f));
            at += i64::from(duration);
        }
        Ok(out)
    }

    /// The tween from frame `f` (at `t.0`, value `v.0`) to the next (at `t.1`, value `v.1`).
    pub(super) fn tween(&mut self, f: &Obj, t: (u32, u32), v: (i64, i64)) -> Read<Curve> {
        let curve = f.list("curve")?;
        if curve.len() == 4 {
            let n = |i: usize| number(curve[i], ONE, &f.what).map(i64::from);
            let time = |x: i64| between(i64::from(t.0), i64::from(t.1), x.clamp(0, ONE)) as u32;
            let control = [
                (time(n(0)?), between(v.0, v.1, n(1)?)),
                (time(n(2)?), between(v.0, v.1, n(3)?)),
            ];
            return Ok(Curve::Bezier(Box::new(Bezier {
                control,
                baked: [(0, 0); 15],
            })));
        }
        if !curve.is_empty() {
            self.features
                .unsupported("curves of more than one Bezier", &f.what);
            return Ok(Curve::Linear);
        }
        let Some(e) = f.raw("tweenEasing").filter(|e| e.get() != "null") else {
            return Ok(Curve::Stepped);
        };
        if number(e, ONE, &f.what)? != 0 {
            self.features.unsupported("eased tweens", &f.what);
        }
        Ok(Curve::Linear)
    }

    fn value(&self, f: &Obj, field: &str, unit: Unit, default: i64) -> Read<i64> {
        let Some(v) = f.raw(field) else {
            return Ok(default);
        };
        Ok(match unit {
            Unit::Turn => -i64::from(number(v, ONE, &f.what)?),
            Unit::Len(flip) => {
                i64::from(length(v, self.scale, ONE, &f.what)?) * if flip { -1 } else { 1 }
            }
            Unit::Factor => i64::from(number(v, ONE, &f.what)?),
        })
    }

    /// One channel's keys from `frames`, each with the tween to the next; rotations unwrapped when `turns`.
    pub(super) fn channel(
        &mut self,
        frames: &[(u32, Obj)],
        field: (&str, Unit, i64),
        turns: bool,
    ) -> Read<Vec<Key>> {
        let mut values = Vec::with_capacity(frames.len());
        for (_, f) in frames {
            let v = self.value(f, field.0, field.1, field.2)?;
            values.push(match values.last() {
                Some(&prev) if turns => unwrap(prev, v),
                _ => v,
            });
        }
        self.keyed(frames, values)
    }

    /// Keys of `values`, one per frame, each with the tween to the next.
    pub(super) fn keyed(&mut self, frames: &[(u32, Obj)], values: Vec<i64>) -> Read<Vec<Key>> {
        let mut keys = Vec::with_capacity(frames.len());
        for (i, (time_us, f)) in frames.iter().enumerate() {
            let curve = match (frames.get(i + 1), values.get(i + 1)) {
                (Some((t1, _)), Some(&v1)) => self.tween(f, (*time_us, *t1), (values[i], v1))?,
                _ => Curve::Linear,
            };
            fit(values[i], &f.what)?;
            keys.push(Key {
                time_us: *time_us,
                value: values[i],
                curve,
            });
        }
        Ok(keys)
    }

    fn bone_timelines(&mut self, a: &Obj, clock: Clock) -> Read<Vec<Timeline>> {
        use BoneChannel as C;
        let mut out = Vec::new();
        for raw in a.items("bone")? {
            let t = Obj::parse(raw.get(), format!("a bone timeline of {}", a.what))?;
            let name = t.str("name")?.unwrap_or_default();
            let t = Obj {
                what: format!("{} bone {name:?}", a.what),
                ..t
            };
            let bone = self.bone(&name)?;
            self.timeline_options(&t, &["translateFrame", "rotateFrame", "scaleFrame"])?;
            let translate = self.frames(&t.items("translateFrame")?, clock, &t.what)?;
            let rotate = self.frames(&t.items("rotateFrame")?, clock, &t.what)?;
            let scale = self.frames(&t.items("scaleFrame")?, clock, &t.what)?;
            for (_, f) in rotate.iter().rev().skip(1) {
                if f.nonzero("clockwise") {
                    self.features.unsupported("rotation turns", &f.what);
                }
            }
            let skewed = rotate.iter().any(|(_, f)| f.nonzero("skew"));
            let channels = [
                (&translate, C::X, ("x", Unit::Len(false), 0)),
                (&translate, C::Y, ("y", Unit::Len(true), 0)),
                (&rotate, C::Rotate, ("rotate", Unit::Turn, 0)),
                (&rotate, C::ShearY, ("skew", Unit::Turn, 0)),
                (&scale, C::ScaleX, ("x", Unit::Factor, ONE)),
                (&scale, C::ScaleY, ("y", Unit::Factor, ONE)),
            ];
            for (frames, channel, field) in channels {
                if frames.is_empty() || (channel == C::ShearY && !skewed) {
                    continue;
                }
                let keys = self.channel(frames, field, channel == C::Rotate)?;
                out.push(Timeline::Bone {
                    bone,
                    channel,
                    keys,
                });
            }
        }
        Ok(out)
    }

    /// Refuses a timeline's unknown keys and names a time scale or offset as a feature.
    pub(super) fn timeline_options(&mut self, t: &Obj, lists: &[&str]) -> Read<()> {
        let known = |k: &str| {
            ["name", "scale", "offset", "skin", "slot"].contains(&k) || lists.contains(&k)
        };
        if let Some((key, _)) = t.fields.iter().find(|(k, _)| !known(k)) {
            return Err(ImportError::one(format!("{}: unknown key {key:?}", t.what)));
        }
        if t.num("scale", ONE, ONE as i32)? != ONE as i32 {
            self.features.unsupported("timeline time scales", &t.what);
        }
        if t.nonzero("offset") {
            self.features.unsupported("timeline offsets", &t.what);
        }
        Ok(())
    }

    pub(super) fn animations(
        &mut self,
        arm: &Obj,
        setup: &Setup,
        clock: Clock,
    ) -> Read<Vec<Animation>> {
        let mut out = Vec::new();
        for raw in arm.items("animation")? {
            let a = Obj::parse(raw.get(), "an animation")?;
            let name = a.str("name")?.unwrap_or_default();
            let a = Obj {
                what: format!("animation {name:?}"),
                ..a
            };
            if let Some((key, _)) = a
                .fields
                .iter()
                .find(|(k, _)| !ANIMATION_KEYS.contains(&k.as_str()))
            {
                return Err(ImportError::one(format!("{}: unknown key {key:?}", a.what)));
            }
            if a.num("scale", ONE, ONE as i32)? != ONE as i32 {
                self.features.unsupported("animation time scales", &a.what);
            }
            let length = i64::from(a.int("duration", 1)?.max(0));
            let clock = Clock(clock.0, length);
            let mut timelines = self.bone_timelines(&a, clock)?;
            timelines.extend(self.ik_timelines(&a, setup.ik, clock)?);
            timelines.extend(self.slot_timelines(&a, setup, clock)?);
            timelines.extend(self.deform_timelines(&a, setup, clock)?);
            timelines.extend(self.draw_order(&a, clock)?);
            timelines.extend(self.event_timelines(&a, clock)?);
            let duration_us = clock.us(length, &a.what)?;
            out.push(Animation {
                name,
                duration_us,
                timelines,
            });
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }
}
