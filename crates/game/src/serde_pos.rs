//! Serde helpers for `WorldPos`, for use as `#[serde(with = "game::serde_pos")]`.
//! Deserializing rebases, so a local offset outside `0..1024` units moves into the chunk index.
//! A position is written as `{ "chunk": [x, y], "local": [x, y] }` with raw `i32` locals.

use fixed::{Fx, WorldPos};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// JSON schema shape for `WorldPos` serialized via this module.
#[derive(JsonSchema)]
pub struct WorldPosSchema {
    pub chunk: [i32; 2],
    pub local: [i32; 2],
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Repr {
    chunk: [i32; 2],
    local: [i32; 2],
}

pub fn serialize<S: Serializer>(p: &WorldPos, s: S) -> Result<S::Ok, S::Error> {
    Repr {
        chunk: p.chunk,
        local: [p.local[0].0, p.local[1].0],
    }
    .serialize(s)
}

pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<WorldPos, D::Error> {
    let r = Repr::deserialize(d)?;
    Ok(WorldPos {
        chunk: r.chunk,
        local: [Fx(r.local[0]), Fx(r.local[1])],
    }
    .rebase())
}
