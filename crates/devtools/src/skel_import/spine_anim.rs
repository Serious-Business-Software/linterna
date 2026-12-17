//! Spine animations (rules 8, 10 and 31). Spine 4.x combines channels in one timeline (`translate` keys hold `x`
//! and `y`) and gives each channel its own four Bezier numbers; each channel becomes its own `.skel.json`
//! timeline with its own curves. Bezier control points are absolute (seconds, then the channel's own unit), as in
//! `.skel.json`. A key's curve runs to the next key; the last key's is dropped. An animation lasts until its last
//! key.

use super::spine::{ONE, Reader};
use super::{ImportError, Obj, Read, items, length, number};
use serde_json::value::RawValue;
use skel::{Animation, Bezier, BoneChannel, Curve, Key, Timeline};
use skel::{EventData, EventValues, IkData, Skin};

/// The keys of a 4.1 to 4.3 animation.
const ANIMATION_KEYS: [&str; 9] = [
    "bones",
    "slots",
    "ik",
    "transform",
    "path",
    "physics",
    "attachments",
    "drawOrder",
    "events",
];

/// How one channel's numbers turn into `.skel.json` values.
#[derive(Clone, Copy)]
pub(super) enum Unit {
    /// Degrees, as raw `Fx`.
    Deg,
    /// Lengths, times the asset scale.
    Len,
    /// Factors and mixes, as raw `Fx`.
    Factor,
    /// A 0 to 1 colour fraction over this setup channel.
    Color(u8),
    /// A 0 to 1 deform fraction, as 0 to 65536.
    Fraction,
}

/// Colour channel `c` (0 to 255) over setup channel `setup`, as the 0 to 255 factor Linterna multiplies it by.
pub(super) fn over_setup(c: i64, setup: u8) -> i64 {
    ratio(c * 255, i64::from(setup))
}

/// `n / d` rounded to nearest, ties to even; 255 when `d` is 0 (a key over a black setup channel keeps it black).
fn ratio(n: i64, d: i64) -> i64 {
    if d == 0 {
        return 255;
    }
    let (q, r) = (n.div_euclid(d), n.rem_euclid(d));
    match (2 * r).cmp(&d) {
        std::cmp::Ordering::Less => q,
        std::cmp::Ordering::Greater => q + 1,
        std::cmp::Ordering::Equal => q + (q & 1),
    }
}

impl Reader<'_, '_, '_> {
    pub(super) fn value(&self, v: &RawValue, unit: Unit, what: &str) -> Read<i64> {
        Ok(match unit {
            Unit::Deg | Unit::Factor | Unit::Fraction => i64::from(number(v, ONE, what)?),
            Unit::Color(setup) => over_setup(i64::from(number(v, 255, what)?), setup),
            Unit::Len => i64::from(length(v, self.scale, ONE, what)?),
        })
    }

    pub(super) fn field(&self, k: &Obj, field: &str, unit: Unit, default: i64) -> Read<i64> {
        k.raw(field)
            .map_or(Ok(default), |v| self.value(v, unit, &k.what))
    }

    /// Channel `c`'s curve from key `k` to the next.
    pub(super) fn curve(&self, k: &Obj, c: usize, unit: Unit) -> Read<Curve> {
        let Some(raw) = k.raw("curve") else {
            return Ok(Curve::Linear);
        };
        if raw.get() == "\"stepped\"" {
            return Ok(Curve::Stepped);
        }
        let list = k.list("curve")?;
        let Some(p) = list.get(c * 4..c * 4 + 4) else {
            return Err(ImportError::one(format!(
                "{}: too few curve numbers",
                k.what
            )));
        };
        let time = |v| time_us(v, &k.what);
        let point = |t, v| Ok::<_, ImportError>((time(t)?, self.value(v, unit, &k.what)?));
        let control = [point(p[0], p[1])?, point(p[2], p[3])?];
        Ok(Curve::Bezier(Box::new(Bezier {
            control,
            baked: [(0, 0); 15],
        })))
    }

    /// The keys of `list`, one channel per `(field, unit, default)`, each with its curve.
    pub(super) fn keys(
        &self,
        list: &[&RawValue],
        what: &str,
        fields: &[(&str, Unit, i64)],
    ) -> Read<Vec<Vec<Key>>> {
        let mut out = vec![Vec::new(); fields.len()];
        for raw in list {
            let k = Obj::parse(raw.get(), what)?;
            let time_us = key_time(&k)?;
            for (c, (field, unit, default)) in fields.iter().enumerate() {
                let value = self.field(&k, field, *unit, *default)?;
                out[c].push(Key {
                    time_us,
                    value,
                    curve: self.curve(&k, c, *unit)?,
                });
            }
        }
        for keys in &mut out {
            if let Some(last) = keys.last_mut() {
                last.curve = Curve::Linear;
            }
        }
        Ok(out)
    }

    pub(super) fn animations(&mut self, file: &Obj, ctx: &Context) -> Read<Vec<Animation>> {
        let mut out = Vec::new();
        if let Some(all) = file.obj("animations", "the animations")? {
            for (name, a) in &all.fields {
                let a = Obj::parse(a.get(), format!("animation {name:?}"))?;
                if let Some((key, _)) = a
                    .fields
                    .iter()
                    .find(|(k, _)| !ANIMATION_KEYS.contains(&k.as_str()))
                {
                    return Err(ImportError::one(format!(
                        "{}: unknown key {key:?}, perhaps a feature newer than this reader",
                        a.what
                    )));
                }
                let mut timelines = self.bone_timelines(&a)?;
                timelines.extend(self.slot_timelines(&a, ctx.skins)?);
                timelines.extend(self.draw_order(&a)?);
                timelines.extend(self.ik_timelines(&a, ctx.ik)?);
                timelines.extend(event_timeline(&a, ctx.events)?);
                for key in ["transform", "path", "physics"] {
                    if a.raw(key).is_some() {
                        self.features
                            .unsupported(&format!("{key} constraints"), &a.what);
                    }
                }
                let duration_us = timelines.iter().filter_map(last_time).max().unwrap_or(0);
                out.push(Animation {
                    name: name.clone(),
                    duration_us,
                    timelines,
                });
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    fn bone_timelines(&mut self, a: &Obj) -> Read<Vec<Timeline>> {
        use BoneChannel as C;
        use Unit::{Deg, Factor, Len};
        let mut out = Vec::new();
        let Some(bones) = a.obj("bones", a.what.clone())? else {
            return Ok(out);
        };
        for (bone_name, timelines) in &bones.fields {
            let bone = self.bone(bone_name)?;
            for (kind, list) in
                Obj::parse(timelines.get(), format!("{} bone {bone_name:?}", a.what))?.fields
            {
                let channels: &[(&str, C, Unit, i64)] = match kind.as_str() {
                    "rotate" => &[("value", C::Rotate, Deg, 0)],
                    "translate" => &[("x", C::X, Len, 0), ("y", C::Y, Len, 0)],
                    "translatex" => &[("value", C::X, Len, 0)],
                    "translatey" => &[("value", C::Y, Len, 0)],
                    "scale" => &[("x", C::ScaleX, Factor, ONE), ("y", C::ScaleY, Factor, ONE)],
                    "scalex" => &[("value", C::ScaleX, Factor, ONE)],
                    "scaley" => &[("value", C::ScaleY, Factor, ONE)],
                    "shear" => &[("x", C::ShearX, Deg, 0), ("y", C::ShearY, Deg, 0)],
                    "shearx" => &[("value", C::ShearX, Deg, 0)],
                    "sheary" => &[("value", C::ShearY, Deg, 0)],
                    "inherit" => {
                        self.features.unsupported(
                            "inherit timelines",
                            &format!("{} bone {bone_name:?}", a.what),
                        );
                        continue;
                    }
                    other => {
                        return Err(ImportError::one(format!(
                            "{}: unknown bone timeline {other:?}",
                            a.what
                        )));
                    }
                };
                let fields: Vec<_> = channels.iter().map(|(f, _, u, d)| (*f, *u, *d)).collect();
                let list = items(list, &format!("{} {kind}", a.what))?;
                let keys = self.keys(
                    &list,
                    &format!("{} bone {bone_name:?} {kind}", a.what),
                    &fields,
                )?;
                for ((_, channel, _, _), keys) in channels.iter().zip(keys) {
                    out.push(Timeline::Bone {
                        bone,
                        channel: *channel,
                        keys,
                    });
                }
            }
        }
        Ok(out)
    }
}

/// What the animation reader needs from the rest of the export.
pub(super) struct Context<'a> {
    pub(super) skins: &'a [Skin],
    pub(super) ik: &'a [IkData],
    pub(super) events: &'a [EventData],
}

fn time_us(v: &RawValue, what: &str) -> Read<u32> {
    u32::try_from(number(v, 1_000_000, what)?)
        .map_err(|_| ImportError::one(format!("{what}: a negative time")))
}

pub(super) fn key_time(k: &Obj) -> Read<u32> {
    k.raw("time").map_or(Ok(0), |v| time_us(v, &k.what))
}

fn last_time(t: &Timeline) -> Option<u32> {
    match t {
        Timeline::Bone { keys, .. } | Timeline::Color { keys, .. } => {
            keys.last().map(|k| k.time_us)
        }
        Timeline::IkMix { keys, .. } => keys.last().map(|k| k.time_us),
        Timeline::Attachment { keys, .. } => keys.last().map(|k| k.0),
        Timeline::Deform { keys, .. } => keys.last().map(|k| k.time_us),
        Timeline::DrawOrder { keys } => keys.last().map(|k| k.0),
        Timeline::IkBend { keys, .. } => keys.last().map(|k| k.0),
        Timeline::Event { keys } => keys.last().map(|k| k.0),
    }
}

fn event_timeline(a: &Obj, events: &[EventData]) -> Read<Option<Timeline>> {
    let list = a.items("events")?;
    if list.is_empty() {
        return Ok(None);
    }
    let mut keys = Vec::new();
    for raw in list {
        let k = Obj::parse(raw.get(), format!("{} event", a.what))?;
        let name = k.str("name")?.unwrap_or_default();
        let Some(i) = events.iter().position(|e| e.name == name) else {
            return Err(ImportError::one(format!(
                "{}: unknown event {name:?}",
                k.what
            )));
        };
        let def = &events[i];
        let int = k.int("int", def.int)?;
        let string = match k.str("string")? {
            Some(s) => Some(s).filter(|s| !s.is_empty()),
            None => def.string.clone(),
        };
        keys.push((key_time(&k)?, i as u16, EventValues { int, string }));
    }
    Ok(Some(Timeline::Event { keys }))
}
