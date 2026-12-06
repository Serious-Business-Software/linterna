//! Serde support for `fixed::Fx` as its raw Q16.16 integer.

use fixed::Fx;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub(crate) fn serialize<S: Serializer>(value: &Fx, serializer: S) -> Result<S::Ok, S::Error> {
    value.raw().serialize(serializer)
}

pub(crate) fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Fx, D::Error> {
    Ok(Fx(i32::deserialize(deserializer)?))
}
