//! Spine draw-order and IK timelines (rules 10 and 31). A Spine draw-order key moves some slots by an offset from
//! their setup place and leaves the rest in setup order in the places left over; `.skel.json` stores the whole
//! order. IK keys carry both the mix and the bend direction, which become two timelines.

use super::spine::{ONE, Reader};
use super::spine_anim::{Unit, key_time};
use super::{ImportError, Obj, Read};
use serde_json::value::RawValue;
use skel::{IkData, Timeline};

impl Reader<'_, '_, '_> {
    /// Spine's draw-order keys move some slots by an offset from their setup place; the rest keep their order in
    /// the places left over.
    pub(super) fn draw_order(&self, a: &Obj) -> Read<Option<Timeline>> {
        let list = a.list("drawOrder")?;
        if list.is_empty() {
            return Ok(None);
        }
        let n = self.slots.len();
        let mut keys = Vec::new();
        for raw in list {
            let k = Obj::parse(raw.get(), format!("{} draw order", a.what))?;
            let moves = k.list("offsets")?;
            if moves.is_empty() {
                keys.push((key_time(&k)?, None));
                continue;
            }
            let mut order: Vec<Option<u16>> = vec![None; n];
            let mut moved = vec![false; n];
            for m in moves {
                let m = Obj::parse(m.get(), k.what.clone())?;
                let slot = self.slot(&m.str("slot")?.unwrap_or_default())?;
                let to = i64::from(slot) + i64::from(m.num("offset", 1, 0)?);
                let place = usize::try_from(to).ok().and_then(|p| order.get_mut(p));
                let place = place.filter(|p| p.is_none() && !moved[usize::from(slot)]);
                let place =
                    place.ok_or_else(|| ImportError::one(format!("{}: a bad offset", k.what)))?;
                *place = Some(slot);
                moved[usize::from(slot)] = true;
            }
            let mut rest = (0..n as u16).filter(|s| !moved[usize::from(*s)]);
            let order = order
                .into_iter()
                .map(|p| p.or_else(|| rest.next()))
                .collect::<Option<Vec<u16>>>();
            keys.push((key_time(&k)?, order));
        }
        Ok(Some(Timeline::DrawOrder { keys }))
    }

    pub(super) fn ik_timelines(&mut self, a: &Obj, ik: &[IkData]) -> Read<Vec<Timeline>> {
        let mut out = Vec::new();
        let Some(by_name) = a.obj("ik", a.what.clone())? else {
            return Ok(out);
        };
        for (name, list) in &by_name.fields {
            let constraint = ik.iter().position(|k| &k.name == name);
            let what = format!("{} IK {name:?}", a.what);
            let constraint =
                constraint.ok_or_else(|| ImportError::one(format!("{what}: unknown")))? as u16;
            let list = serde_json::from_str::<Vec<&RawValue>>(list.get())
                .map_err(|e| ImportError::one(format!("{what}: {e}")))?;
            let mut bends = Vec::new();
            for raw in &list {
                let k = Obj::parse(raw.get(), what.clone())?;
                for (key, feature) in [("stretch", "ik stretch"), ("compress", "ik compress")] {
                    if k.flag(key, false)? {
                        self.features.unsupported(feature, &what);
                    }
                }
                if k.num("softness", ONE, 0)? != 0 {
                    self.features.unsupported("ik softness", &what);
                }
                bends.push((key_time(&k)?, k.flag("bendPositive", true)?));
            }
            let mut mixes = self.keys(&list, &what, &[("mix", Unit::Factor, ONE)])?;
            out.push(Timeline::IkMix {
                constraint,
                keys: mixes.remove(0),
            });
            out.push(Timeline::IkBend {
                constraint,
                keys: bends,
            });
        }
        Ok(out)
    }
}
