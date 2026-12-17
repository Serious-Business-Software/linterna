//! Rule 5 for animations: indices, key order and times, colour ranges, deform lengths and draw orders.

use crate::anim::{Animation, Key, Timeline};
use crate::data::{Attachment, SkeletonData};
use crate::error::SkelError;
use crate::validate::{MAX_DURATION_US, MAX_ITEMS, bad, count, index};
use std::collections::BTreeSet;

impl SkeletonData {
    pub(crate) fn validate_animation(&self, anim: &Animation) -> Result<(), SkelError> {
        let item = format!("animation {}", anim.name);
        if anim.duration_us > MAX_DURATION_US {
            return Err(bad(item, "longer than an hour"));
        }
        count(&item, anim.timelines.len(), MAX_ITEMS)?;
        for (t, timeline) in anim.timelines.iter().enumerate() {
            let item = format!("{item} timeline {t}");
            let times: Vec<u32> = match timeline {
                Timeline::Bone { bone, keys, .. } => {
                    index(&item, "bone", usize::from(*bone), self.bones.len())?;
                    raw_fx(&item, keys)?;
                    key_times(keys)
                }
                Timeline::Color { slot, keys, .. } => {
                    index(&item, "slot", usize::from(*slot), self.slots.len())?;
                    if keys.iter().any(|k| !(0..=255).contains(&k.value)) {
                        return Err(bad(item, "a colour value is outside 0..=255"));
                    }
                    key_times(keys)
                }
                Timeline::Attachment { slot, keys } => {
                    index(&item, "slot", usize::from(*slot), self.slots.len())?;
                    keys.iter().map(|k| k.0).collect()
                }
                Timeline::Deform {
                    slot,
                    skin,
                    attachment,
                    keys,
                } => {
                    let n = self.deform_target(&item, *slot, *skin, attachment)?;
                    if let Some(k) = keys.iter().find(|k| k.offsets.len() != n) {
                        return Err(bad(
                            item,
                            format!("a key has {} offsets for {n} vertices", k.offsets.len()),
                        ));
                    }
                    keys.iter().map(|k| k.time_us).collect()
                }
                Timeline::DrawOrder { keys } => {
                    for order in keys.iter().filter_map(|k| k.1.as_ref()) {
                        let set: BTreeSet<u16> = order.iter().copied().collect();
                        let all = set.len() == self.slots.len() && order.len() == set.len();
                        if !all || set.iter().any(|s| usize::from(*s) >= self.slots.len()) {
                            return Err(bad(item, "a draw order is not every slot exactly once"));
                        }
                    }
                    keys.iter().map(|k| k.0).collect()
                }
                Timeline::IkMix { constraint, keys } => {
                    index(
                        &item,
                        "ik constraint",
                        usize::from(*constraint),
                        self.ik.len(),
                    )?;
                    raw_fx(&item, keys)?;
                    key_times(keys)
                }
                Timeline::IkBend { constraint, keys } => {
                    index(
                        &item,
                        "ik constraint",
                        usize::from(*constraint),
                        self.ik.len(),
                    )?;
                    keys.iter().map(|k| k.0).collect()
                }
                Timeline::Event { keys } => {
                    for k in keys {
                        index(&item, "event", usize::from(k.1), self.events.len())?;
                    }
                    keys.iter().map(|k| k.0).collect()
                }
            };
            count(&item, times.len(), MAX_ITEMS)?;
            if times.windows(2).any(|w| w[0] >= w[1]) {
                return Err(bad(item, "keys are not in strictly increasing time"));
            }
            if times.last().is_some_and(|t| *t > anim.duration_us) {
                return Err(bad(item, "a key is past the animation's duration"));
            }
        }
        Ok(())
    }

    /// The vertex count of the mesh a deform timeline names.
    fn deform_target(
        &self,
        item: &str,
        slot: u16,
        skin: u16,
        name: &str,
    ) -> Result<usize, SkelError> {
        index(item, "skin", usize::from(skin), self.skins.len())?;
        let key = (slot, name.to_string());
        match self.skins[usize::from(skin)].attachments.get(&key) {
            Some(Attachment::Mesh { vertices, .. }) => Ok(vertices.len()),
            _ => Err(bad(
                item,
                format!("no mesh {name:?} on slot {slot} in that skin"),
            )),
        }
    }
}

/// Refuses a bone or IK mix key whose value is not a raw `Fx` (rule 2).
fn raw_fx(item: &str, keys: &[Key]) -> Result<(), SkelError> {
    if keys.iter().any(|k| i32::try_from(k.value).is_err()) {
        return Err(bad(item.to_string(), "a value is outside the raw Fx range"));
    }
    Ok(())
}

fn key_times(keys: &[Key]) -> Vec<u32> {
    keys.iter().map(|k| k.time_us).collect()
}
