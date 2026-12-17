//! Rule 5: everything `from_json` refuses, each refusal naming its item. Validation never panics and allocates
//! at most a constant times the input's size.

use crate::data::{Attachment, Inherit, MeshVertices, SkeletonData};
use crate::error::SkelError;
use fixed::Fx;
use std::collections::BTreeSet;

/// The most bones, slots, attachments per skin, timelines per animation or keys per timeline.
pub const MAX_ITEMS: usize = 1024;
/// The most vertices in one mesh or bounding box.
pub const MAX_VERTICES: usize = 4096;
/// The most triangles in one mesh.
pub const MAX_TRIANGLES: usize = 8192;
/// The longest animation, in microseconds (one hour).
pub const MAX_DURATION_US: u32 = 3_600_000_000;
/// The most influences on one weighted vertex.
pub const MAX_WEIGHTS: usize = 4;

pub(crate) fn bad(item: impl Into<String>, reason: impl Into<String>) -> SkelError {
    SkelError::Invalid {
        item: item.into(),
        reason: reason.into(),
    }
}

pub(crate) fn count(item: &str, n: usize, max: usize) -> Result<(), SkelError> {
    if n > max {
        return Err(bad(item, format!("{n} items, more than {max}")));
    }
    Ok(())
}

pub(crate) fn index(item: &str, what: &str, i: usize, len: usize) -> Result<(), SkelError> {
    if i >= len {
        return Err(bad(item, format!("{what} {i} is past the {len} there are")));
    }
    Ok(())
}

fn unique<'a>(list: &str, names: impl Iterator<Item = &'a String>) -> Result<(), SkelError> {
    let mut seen = BTreeSet::new();
    for name in names {
        if !seen.insert(name.as_str()) {
            return Err(bad(format!("{list} {name}"), "duplicate name"));
        }
    }
    Ok(())
}

impl SkeletonData {
    /// Checks rule 5; `known_sprite` decides which image names exist.
    pub fn validate(&self, known_sprite: &dyn Fn(&str) -> bool) -> Result<(), SkelError> {
        let lists = [
            ("bones", self.bones.len()),
            ("slots", self.slots.len()),
            ("skins", self.skins.len()),
            ("animations", self.animations.len()),
            ("ik constraints", self.ik.len()),
            ("events", self.events.len()),
        ];
        for (list, n) in lists {
            count(list, n, MAX_ITEMS)?;
        }
        unique("bone", self.bones.iter().map(|b| &b.name))?;
        unique("slot", self.slots.iter().map(|s| &s.name))?;
        unique("skin", self.skins.iter().map(|s| &s.name))?;
        unique("animation", self.animations.iter().map(|a| &a.name))?;
        unique("ik", self.ik.iter().map(|k| &k.name))?;
        unique("event", self.events.iter().map(|e| &e.name))?;
        self.validate_bones()?;
        self.validate_slots_and_skins(known_sprite)?;
        self.validate_ik()?;
        self.animations
            .iter()
            .try_for_each(|a| self.validate_animation(a))
    }

    fn validate_bones(&self) -> Result<(), SkelError> {
        for (i, bone) in self.bones.iter().enumerate() {
            let item = format!("bone {}", bone.name);
            match (i, bone.parent) {
                (0, None) => {}
                (0, Some(_)) => return Err(bad(item, "the root has a parent")),
                (_, None) => return Err(bad(item, "only the root may have no parent")),
                (_, Some(p)) if usize::from(p) >= i => {
                    return Err(bad(item, format!("parent {p} is not a lower index")));
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn validate_slots_and_skins(
        &self,
        known_sprite: &dyn Fn(&str) -> bool,
    ) -> Result<(), SkelError> {
        let (bones, slots) = (self.bones.len(), self.slots.len());
        if let Some(skin) = self.skins.first().filter(|s| s.name != "default") {
            return Err(bad(
                format!("skin {}", skin.name),
                "the first skin must be named default",
            ));
        }
        for (i, slot) in self.slots.iter().enumerate() {
            let item = format!("slot {}", slot.name);
            index(&item, "bone", usize::from(slot.bone), bones)?;
            if let Some(name) = &slot.attachment {
                let key = (i as u16, name.clone());
                let found = self
                    .skins
                    .first()
                    .is_some_and(|d| d.attachments.contains_key(&key));
                if !found {
                    return Err(bad(
                        item,
                        format!("setup attachment {name:?} is not in the default skin"),
                    ));
                }
            }
        }
        for skin in &self.skins {
            count(
                &format!("skin {}", skin.name),
                skin.attachments.len(),
                MAX_ITEMS,
            )?;
            for ((slot, name), attachment) in &skin.attachments {
                let item = format!("skin {} attachment {slot}/{name}", skin.name);
                index(&item, "slot", usize::from(*slot), slots)?;
                self.validate_attachment(&item, attachment, known_sprite)?;
            }
        }
        Ok(())
    }

    fn validate_attachment(
        &self,
        item: &str,
        attachment: &Attachment,
        known_sprite: &dyn Fn(&str) -> bool,
    ) -> Result<(), SkelError> {
        match attachment {
            Attachment::Region { sprite, .. } if !known_sprite(&sprite.name) => {
                Err(bad(item, format!("no image named {:?}", sprite.name)))
            }
            Attachment::Region { .. } | Attachment::Point { .. } => Ok(()),
            Attachment::BoundingBox { vertices } => self.validate_vertices(item, vertices),
            Attachment::Mesh {
                sprite,
                uvs,
                triangles,
                vertices,
                hull,
                ..
            } => {
                if !known_sprite(&sprite.name) {
                    return Err(bad(item, format!("no image named {:?}", sprite.name)));
                }
                self.validate_vertices(item, vertices)?;
                let n = vertices.len();
                if uvs.len() != n {
                    return Err(bad(item, format!("{} uvs for {n} vertices", uvs.len())));
                }
                count(item, triangles.len(), MAX_TRIANGLES)?;
                for i in triangles.iter().flatten() {
                    index(item, "triangle vertex", usize::from(*i), n)?;
                }
                if usize::from(*hull) > n {
                    return Err(bad(
                        item,
                        format!("hull {hull} is more than the {n} vertices"),
                    ));
                }
                Ok(())
            }
        }
    }

    fn validate_vertices(&self, item: &str, vertices: &MeshVertices) -> Result<(), SkelError> {
        count(item, vertices.len(), MAX_VERTICES)?;
        let MeshVertices::Weighted(list) = vertices else {
            return Ok(());
        };
        for (v, influences) in list.iter().enumerate() {
            let what = format!("{item} vertex {v}");
            if influences.is_empty() || influences.len() > MAX_WEIGHTS {
                return Err(bad(
                    what,
                    format!("{} weights, not 1 to {MAX_WEIGHTS}", influences.len()),
                ));
            }
            let mut sum: i64 = 0;
            for (bone, _, weight) in influences {
                index(&what, "bone", usize::from(*bone), self.bones.len())?;
                if weight.raw() <= 0 {
                    return Err(bad(what, "a weight is not positive"));
                }
                sum += i64::from(weight.raw());
            }
            if sum != i64::from(Fx::ONE.raw()) {
                return Err(bad(what, format!("weights sum to {sum}, not 65536")));
            }
        }
        Ok(())
    }

    fn validate_ik(&self) -> Result<(), SkelError> {
        let bones = self.bones.len();
        for ik in &self.ik {
            let item = format!("ik {}", ik.name);
            if ik.bones.is_empty() || ik.bones.len() > 2 {
                return Err(bad(item, format!("{} bones, not 1 or 2", ik.bones.len())));
            }
            for b in ik.bones.iter().chain([&ik.target]) {
                index(&item, "bone", usize::from(*b), bones)?;
            }
            // Rule 17 turns local rotations, which turn a bone in its parent's frame only under `Normal`.
            if let Some(b) = ik
                .bones
                .iter()
                .find(|b| self.bones[usize::from(**b)].inherit != Inherit::Normal)
            {
                let name = &self.bones[usize::from(*b)].name;
                return Err(bad(
                    item,
                    format!("bone {name} inherits other than normally"),
                ));
            }
            if let [parent, child] = ik.bones[..]
                && self.bones[usize::from(child)].parent != Some(parent)
            {
                return Err(bad(item, "the two bones are not a parent and its child"));
            }
            if self.descends(ik.target, ik.bones[0]) {
                return Err(bad(
                    item,
                    "the target is one of its bones or descends from them",
                ));
            }
        }
        Ok(())
    }

    /// Whether `bone` is `ancestor` or below it. Parents have lower indices, so the walk ends.
    fn descends(&self, bone: u16, ancestor: u16) -> bool {
        let mut at = Some(bone);
        while let Some(b) = at {
            if b == ancestor {
                return true;
            }
            at = self
                .bones
                .get(usize::from(b))
                .and_then(|d| d.parent)
                .filter(|p| *p < b);
        }
        false
    }
}
