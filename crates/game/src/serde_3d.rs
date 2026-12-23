//! Serde and JSON Schema helpers for `WorldPos3`, `Vec3Fx`, and `QuatFx`.
//!
//! - `game::serde_pos3`: `{ "chunk": [x, y, z], "local": [x, y, z] }` with raw `i32` locals,
//!   rebasing on deserialize; schema type [`WorldPos3Schema`].
//! - `game::serde_vec3`: `[x, y, z]` raw `i32`s; schema type [`Vec3FxSchema`].
//! - `game::serde_quat`: `[x, y, z, w]` canonical unit Q2.30 `i32`s via `QuatFx::from_q30_exact`;
//!   schema type [`QuatFxSchema`].
//!
//! ```
//! use fixed::{QuatFx, Vec3Fx, WorldPos3};
//!
//! #[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
//! struct Node {
//!     #[serde(with = "game::serde_pos3")]
//!     #[schemars(with = "game::WorldPos3Schema")]
//!     pos: WorldPos3,
//!     #[serde(with = "game::serde_vec3")]
//!     #[schemars(with = "game::Vec3FxSchema")]
//!     vel: Vec3Fx,
//!     #[serde(with = "game::serde_quat")]
//!     #[schemars(with = "game::QuatFxSchema")]
//!     rot: QuatFx,
//! }
//!
//! let schema = serde_json::to_value(schemars::schema_for!(Node)).unwrap();
//! assert_eq!(schema["properties"]["pos"]["$ref"], "#/$defs/WorldPos3Schema");
//! assert_eq!(schema["properties"]["vel"]["$ref"], "#/$defs/Vec3FxSchema");
//! assert_eq!(schema["properties"]["rot"]["$ref"], "#/$defs/QuatFxSchema");
//! ```

use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// JSON schema shape for `WorldPos3` serialized via [`serde_pos3`].
#[derive(JsonSchema)]
pub struct WorldPos3Schema {
    pub chunk: [i32; 3],
    pub local: [i32; 3],
}

/// JSON schema shape for `Vec3Fx` serialized via [`serde_vec3`].
#[derive(JsonSchema)]
pub struct Vec3FxSchema(pub [i32; 3]);

/// JSON schema shape for `QuatFx` serialized via [`serde_quat`].
#[derive(JsonSchema)]
pub struct QuatFxSchema(pub [i32; 4]);

#[derive(Serialize, Deserialize)]
struct Pos3Repr {
    chunk: [i32; 3],
    local: [i32; 3],
}

/// Serde module for `WorldPos3`, rebasing out-of-range local offsets on deserialize.
pub mod serde_pos3 {
    use super::*;

    pub fn serialize<S: Serializer>(p: &WorldPos3, s: S) -> Result<S::Ok, S::Error> {
        Pos3Repr {
            chunk: p.chunk,
            local: p.local.map(Fx::raw),
        }
        .serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<WorldPos3, D::Error> {
        let r = Pos3Repr::deserialize(d)?;
        Ok(WorldPos3 {
            chunk: r.chunk,
            local: r.local.map(Fx),
        }
        .rebase())
    }
}

/// Serde module for `Vec3Fx` as `[x, y, z]` raw Q16.16 `i32`s.
pub mod serde_vec3 {
    use super::*;

    pub fn serialize<S: Serializer>(v: &Vec3Fx, s: S) -> Result<S::Ok, S::Error> {
        [v.x.raw(), v.y.raw(), v.z.raw()].serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec3Fx, D::Error> {
        let [x, y, z] = <[i32; 3]>::deserialize(d)?;
        Ok(Vec3Fx::new(Fx(x), Fx(y), Fx(z)))
    }
}

/// Serde module for `QuatFx` as `[x, y, z, w]` raw Q2.30 `i32`s.
/// Rejects non-canonical or non-unit quaternions via `QuatFx::from_q30_exact`.
pub mod serde_quat {
    use super::*;

    pub fn serialize<S: Serializer>(q: &QuatFx, s: S) -> Result<S::Ok, S::Error> {
        q.components_q30().serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<QuatFx, D::Error> {
        let c = <[i32; 4]>::deserialize(d)?;
        QuatFx::from_q30_exact(c).ok_or_else(|| {
            serde::de::Error::custom(
                "expected canonical unit Q2.30 quaternion [x, y, z, w] passing QuatFx::from_q30_exact",
            )
        })
    }
}
