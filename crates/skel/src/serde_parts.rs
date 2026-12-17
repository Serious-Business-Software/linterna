//! Serde forms for the data types whose JSON shape differs from their Rust shape (rule 2): sprite references as
//! names, `Vec2Fx` lists and weighted vertices as raw integers, and a skin's map as a list.

use crate::data::{Attachment, SpriteRef};
use fixed::{Fx, Vec2Fx};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;

impl Serialize for SpriteRef {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.name.serialize(s)
    }
}

impl<'de> Deserialize<'de> for SpriteRef {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<SpriteRef, D::Error> {
        Ok(SpriteRef::unbound(&String::deserialize(d)?))
    }
}

/// `Vec<Vec2Fx>` as `[[x, y], ...]`, raw `Fx`.
pub mod vec2s {
    use super::*;

    pub fn serialize<S: Serializer>(v: &[Vec2Fx], s: S) -> Result<S::Ok, S::Error> {
        let raw: Vec<[i32; 2]> = v.iter().map(|p| [p.x.raw(), p.y.raw()]).collect();
        raw.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Vec2Fx>, D::Error> {
        let raw = Vec::<[i32; 2]>::deserialize(d)?;
        Ok(raw
            .into_iter()
            .map(|[x, y]| Vec2Fx::new(Fx(x), Fx(y)))
            .collect())
    }
}

/// Weighted vertices as `[[[bone, x, y, weight], ...], ...]`, raw `Fx`.
pub mod weighted {
    use super::*;

    type Vertex = Vec<(u16, Vec2Fx, Fx)>;

    pub fn serialize<S: Serializer>(v: &[Vertex], s: S) -> Result<S::Ok, S::Error> {
        let raw: Vec<Vec<(u16, i32, i32, i32)>> = v
            .iter()
            .map(|vertex| {
                vertex
                    .iter()
                    .map(|(b, p, w)| (*b, p.x.raw(), p.y.raw(), w.raw()))
                    .collect()
            })
            .collect();
        raw.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Vertex>, D::Error> {
        let raw = Vec::<Vec<(u16, i32, i32, i32)>>::deserialize(d)?;
        let vertex = |v: Vec<(u16, i32, i32, i32)>| {
            v.into_iter()
                .map(|(b, x, y, w)| (b, Vec2Fx::new(Fx(x), Fx(y)), Fx(w)))
                .collect()
        };
        Ok(raw.into_iter().map(vertex).collect())
    }
}

/// A skin's attachments as a list of `{ slot, name, attachment }` in (slot, name) order; a repeated pair is an
/// error.
pub mod attachments {
    use super::*;

    type Map = BTreeMap<(u16, String), Attachment>;

    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Entry {
        slot: u16,
        name: String,
        attachment: Attachment,
    }

    pub fn serialize<S: Serializer>(map: &Map, s: S) -> Result<S::Ok, S::Error> {
        let entries: Vec<Entry> = map
            .iter()
            .map(|((slot, name), a)| Entry {
                slot: *slot,
                name: name.clone(),
                attachment: a.clone(),
            })
            .collect();
        entries.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Map, D::Error> {
        let mut map = Map::new();
        for e in Vec::<Entry>::deserialize(d)? {
            let name = e.name.clone();
            if map.insert((e.slot, e.name), e.attachment).is_some() {
                return Err(D::Error::custom(format!(
                    "duplicate attachment {name:?} on slot {}",
                    e.slot
                )));
            }
        }
        Ok(map)
    }
}

/// `Rgba` as `{ r, g, b, a }`, refusing unknown fields (rule 2).
pub mod rgba {
    use super::*;
    use game::Rgba;

    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Raw {
        r: u8,
        g: u8,
        b: u8,
        a: u8,
    }

    pub fn serialize<S: Serializer>(c: &Rgba, s: S) -> Result<S::Ok, S::Error> {
        let Rgba { r, g, b, a } = *c;
        Raw { r, g, b, a }.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Rgba, D::Error> {
        let Raw { r, g, b, a } = Raw::deserialize(d)?;
        Ok(Rgba { r, g, b, a })
    }
}
