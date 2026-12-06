//! Serde helpers for `Fx`, for use as `#[serde(with = "crate::serde_fx")]`.
//! The value is stored as its raw `i32`, matching `Fx`'s tuple representation.

use fixed::Fx;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub fn serialize<S: Serializer>(value: &Fx, serializer: S) -> Result<S::Ok, S::Error> {
    value.raw().serialize(serializer)
}

pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Fx, D::Error> {
    i32::deserialize(deserializer).map(Fx)
}
