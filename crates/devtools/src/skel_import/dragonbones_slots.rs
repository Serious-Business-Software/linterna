//! DragonBones slot, deform and draw-order timelines (rules 10 and 31). A `displayFrame` shows a display by index,
//! named like the setup's (an index no skin fills shows nothing). A `colorFrame`'s multipliers are absolute, while
//! Linterna's colour keys multiply the setup colour, so each channel is divided by the setup's (a key brighter than its
//! setup is a feature, held at the setup colour when ignored). A deform (`ffd`) frame lists offsets from the setup vertices, flat and
//! starting `offset` numbers in, in the display's y-down space, so each is mirrored, scaled and turned by the display's
//! transform; deforms of weighted meshes are a feature. A `zOrder` frame moves slots by offsets from their setup
//! places, as a Spine draw-order key does.

use super::dragonbones::{Reader, fit};
use super::dragonbones_anim::{Clock, Setup};
use super::spine_anim::over_setup;
use super::{ImportError, Obj, Read, length};
use fixed::{Fx, Vec2Fx};
use skel::{Attachment, ColorChannel, DeformKey, MeshVertices, Timeline};

const ONE: i64 = 65536;

/// The draw order after moving each `(slot, offset)` from its setup place, the other slots keeping their setup
/// order in the places left over; `None` when a move leaves the list or two moves meet.
fn reorder(n: usize, moves: &[(u16, i32)]) -> Option<Vec<u16>> {
    let (mut order, mut moved) = (vec![None; n], vec![false; n]);
    for &(slot, offset) in moves {
        let to = usize::try_from(i64::from(slot) + i64::from(offset)).ok()?;
        let place = order
            .get_mut(to)
            .filter(|p: &&mut Option<u16>| p.is_none())?;
        if std::mem::replace(moved.get_mut(usize::from(slot))?, true) {
            return None;
        }
        *place = Some(slot);
    }
    let mut rest = (0..n as u16).filter(|s| !moved[usize::from(*s)]);
    order
        .into_iter()
        .map(|p| p.or_else(|| rest.next()))
        .collect()
}

impl Reader<'_, '_, '_> {
    fn slot(&self, name: &str) -> Read<u16> {
        let i = self.slots.iter().position(|s| s.name == name);
        Ok(i.ok_or_else(|| ImportError::one(format!("unknown slot {name:?}")))? as u16)
    }

    pub(super) fn slot_timelines(
        &mut self,
        a: &Obj,
        setup: &Setup,
        clock: Clock,
    ) -> Read<Vec<Timeline>> {
        let mut out = Vec::new();
        for raw in a.items("slot")? {
            let t = Obj::parse(raw.get(), format!("a slot timeline of {}", a.what))?;
            let name = t.str("name")?.unwrap_or_default();
            let t = Obj {
                what: format!("{} slot {name:?}", a.what),
                ..t
            };
            let slot = self.slot(&name)?;
            self.timeline_options(&t, &["displayFrame", "colorFrame"])?;
            let shown = self.frames(&t.items("displayFrame")?, clock, &t.what)?;
            let mut keys = Vec::with_capacity(shown.len());
            for (time, f) in &shown {
                if f.raw("actions").is_some() {
                    self.features.unsupported("actions", &f.what);
                }
                let index = f.int("value", 0)?;
                // -1, or an index past every skin's displays, shows nothing.
                let name = setup.names.get(&(slot, index)).cloned();
                keys.push((*time, name));
            }
            if !keys.is_empty() {
                out.push(Timeline::Attachment { slot, keys });
            }
            let colors = self.frames(&t.items("colorFrame")?, clock, &t.what)?;
            let base = self.slots[usize::from(slot)].color;
            let base = [base.r, base.g, base.b, base.a];
            let mut values: Vec<Vec<i64>> = vec![Vec::new(); 4];
            for (_, f) in &colors {
                let c = match f.obj("value", f.what.clone())? {
                    Some(c) => Some(c),
                    None => f.obj("color", f.what.clone())?,
                };
                let c = self.color(c.as_ref())?;
                for (i, byte) in [c.r, c.g, c.b, c.a].into_iter().enumerate() {
                    if byte > base[i] {
                        self.features
                            .unsupported("colour keys brighter than the setup colour", &f.what);
                    }
                    values[i].push(over_setup(i64::from(byte.min(base[i])), base[i]));
                }
            }
            let channels = [
                ColorChannel::R,
                ColorChannel::G,
                ColorChannel::B,
                ColorChannel::A,
            ];
            for (channel, values) in channels
                .into_iter()
                .zip(values)
                .filter(|_| !colors.is_empty())
            {
                out.push(Timeline::Color {
                    slot,
                    channel,
                    keys: self.keyed(&colors, values)?,
                });
            }
        }
        Ok(out)
    }

    pub(super) fn deform_timelines(
        &mut self,
        a: &Obj,
        setup: &Setup,
        clock: Clock,
    ) -> Read<Vec<Timeline>> {
        let mut out = Vec::new();
        for raw in a.items("ffd")? {
            let t = Obj::parse(raw.get(), format!("a deform timeline of {}", a.what))?;
            let name = t.str("name")?.unwrap_or_default();
            let t = Obj {
                what: format!("{} deform {name:?}", a.what),
                ..t
            };
            self.timeline_options(&t, &["frame"])?;
            let slot = self.slot(&t.str("slot")?.unwrap_or_default())?;
            let skin = match t.str("skin")?.filter(|s| !s.is_empty()) {
                None => 0,
                Some(s) => setup
                    .skins
                    .iter()
                    .position(|k| k.name == s)
                    .ok_or_else(|| ImportError::one(format!("{}: unknown skin {s:?}", t.what)))?,
            };
            let Some((key, place)) = self.displays.get(&(skin as u16, slot, name)).cloned() else {
                return Err(ImportError::one(format!("{}: no such display", t.what)));
            };
            let count = match setup.skins[skin].attachments.get(&(slot, key.clone())) {
                Some(Attachment::Mesh {
                    vertices: MeshVertices::Plain(v),
                    ..
                }) => v.len(),
                Some(Attachment::Mesh { .. }) => {
                    self.features
                        .unsupported("deforms of weighted meshes", &t.what);
                    continue;
                }
                None => continue,
                Some(_) => {
                    return Err(ImportError::one(format!(
                        "{}: the display is not a mesh",
                        t.what
                    )));
                }
            };
            let frames = self.frames(&t.items("frame")?, clock, &t.what)?;
            self.features
                .spend_offsets(count.saturating_mul(frames.len()), &t.what)?;
            let mut keys = Vec::with_capacity(frames.len());
            for (i, (time_us, f)) in frames.iter().enumerate() {
                let start = usize::try_from(f.int("offset", 0)?).unwrap_or(usize::MAX);
                let values = f.list("vertices")?;
                let mut flat = vec![0i64; count * 2];
                let room = flat.get_mut(start..).filter(|r| r.len() >= values.len());
                let room = room.ok_or_else(|| {
                    ImportError::one(format!("{}: offsets past the last vertex", f.what))
                })?;
                for (slot_value, v) in room.iter_mut().zip(values) {
                    *slot_value = i64::from(length(v, self.scale, ONE, &f.what)?);
                }
                let offsets = flat.chunks(2).map(|d| {
                    let y = fit(-d[1], &f.what)?;
                    Ok(place.apply_vector(Vec2Fx::new(Fx(fit(d[0], &f.what)?), Fx(y))))
                });
                let offsets = offsets.collect::<Read<Vec<_>>>()?;
                let curve = match frames.get(i + 1) {
                    Some((next, _)) => self.tween(f, (*time_us, *next), (0, ONE))?,
                    None => skel::Curve::Linear,
                };
                keys.push(DeformKey {
                    time_us: *time_us,
                    offsets,
                    curve,
                });
            }
            out.push(Timeline::Deform {
                slot,
                skin: skin as u16,
                attachment: key,
                keys,
            });
        }
        Ok(out)
    }

    pub(super) fn draw_order(&mut self, a: &Obj, clock: Clock) -> Read<Option<Timeline>> {
        let Some(z) = a.obj("zOrder", format!("{} draw order", a.what))? else {
            return Ok(None);
        };
        let mut keys = Vec::new();
        for (time, f) in self.frames(&z.items("frame")?, clock, &z.what)? {
            let moves: Vec<i32> = f.de("zOrder")?.unwrap_or_default();
            if moves.is_empty() {
                keys.push((time, None));
                continue;
            }
            let bad = || ImportError::one(format!("{}: a bad zOrder", f.what));
            if !moves.len().is_multiple_of(2) {
                return Err(bad());
            }
            let mut pairs = Vec::with_capacity(moves.len() / 2);
            for m in moves.chunks(2) {
                pairs.push((u16::try_from(m[0]).map_err(|_| bad())?, m[1]));
            }
            keys.push((
                time,
                Some(reorder(self.slots.len(), &pairs).ok_or_else(bad)?),
            ));
        }
        Ok(Some(Timeline::DrawOrder { keys }))
    }
}
