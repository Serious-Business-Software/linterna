//! A field in a save: its definition, the hash of the ground the formula made, and the chunks that edits changed.

use crate::def::FieldDef3;
use crate::field::Field3;
use crate::pack::{pack, unpack};
use alloc::string::String;
use alloc::vec::Vec;
use fixed::StateHash;
use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Serialize, Deserialize)]
#[serde(rename = "Field3", deny_unknown_fields)]
struct Saved {
    def: FieldDef3,
    /// Sixteen hex digits.
    base: String,
    /// The place of each changed chunk and what it holds.
    edits: Vec<(u32, String)>,
}

impl Serialize for Field3 {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let edits = self.edits.iter().map(|(place, slot)| (*place, pack(slot)));
        let saved = Saved {
            def: self.base.def.clone(),
            base: self.base.hash.to_hex(),
            edits: edits.collect(),
        };
        saved.serialize(s)
    }
}

/// Makes the ground again from its formula, as [`Field3::new`] does, so it takes as long.
impl<'de> Deserialize<'de> for Field3 {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Field3, D::Error> {
        let saved = Saved::deserialize(d)?;
        let mut field = Field3::new(saved.def).map_err(D::Error::custom)?;
        if StateHash::from_hex(&saved.base) != Some(field.base.hash) {
            return Err(D::Error::custom(
                "the formula of this field makes different ground than when it was saved, so its edits do not fit",
            ));
        }
        if saved.edits.len() > field.base.def.edited_chunks as usize {
            return Err(D::Error::custom(
                "more chunks are edited than edited_chunks allows",
            ));
        }
        let mut next = 0;
        for (place, text) in saved.edits {
            let slot = unpack(&text)
                .filter(|_| place >= next && (place as usize) < field.base.slots.len());
            let Some(slot) = slot else {
                return Err(D::Error::custom(format_args!(
                    "the edited chunk {place} of the field is damaged"
                )));
            };
            field.put(place, slot);
            next = place + 1;
        }
        Ok(field)
    }
}
