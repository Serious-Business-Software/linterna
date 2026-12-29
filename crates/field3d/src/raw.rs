//! Serde for the numbers of `fixed`, as the raw integers that the helpers in `game` write. This crate cannot use
//! those, since `game` depends on it.

/// An `Fx` as its raw `i32`.
pub mod fx {
    use fixed::Fx;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(v: &Fx, s: S) -> Result<S::Ok, S::Error> {
        v.raw().serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Fx, D::Error> {
        i32::deserialize(d).map(Fx)
    }
}

/// The width of a blend, as its raw `i32`. One below zero is read as none, as the builders of shapes and edits take it,
/// so nothing that works with a blend ever meets a negative one.
pub mod blend {
    use fixed::Fx;
    use serde::{Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &Fx, s: S) -> Result<S::Ok, S::Error> {
        super::fx::serialize(v, s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Fx, D::Error> {
        super::fx::deserialize(d).map(|v| v.max(Fx::ZERO))
    }
}

/// A `Vec3Fx` as `[x, y, z]` raw `i32`s.
pub mod vec3 {
    use fixed::{Fx, Vec3Fx};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(v: &Vec3Fx, s: S) -> Result<S::Ok, S::Error> {
        [v.x.0, v.y.0, v.z.0].serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec3Fx, D::Error> {
        let [x, y, z] = <[i32; 3]>::deserialize(d)?;
        Ok(Vec3Fx::new(Fx(x), Fx(y), Fx(z)))
    }
}

/// A `QuatFx` as `[x, y, z, w]` raw Q2.30 `i32`s.
pub mod quat {
    use fixed::QuatFx;
    use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

    pub fn serialize<S: Serializer>(v: &QuatFx, s: S) -> Result<S::Ok, S::Error> {
        v.components_q30().serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<QuatFx, D::Error> {
        let raw = <[i32; 4]>::deserialize(d)?;
        QuatFx::from_q30_exact(raw)
            .ok_or_else(|| D::Error::custom("a turn must be a unit quaternion"))
    }
}

/// A `WorldPos3` as `{ "chunk": [x, y, z], "local": [x, y, z] }`.
pub mod pos3 {
    use fixed::{Fx, WorldPos3};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize, Deserialize)]
    struct Pos {
        chunk: [i32; 3],
        local: [i32; 3],
    }

    pub fn serialize<S: Serializer>(v: &WorldPos3, s: S) -> Result<S::Ok, S::Error> {
        let (chunk, local) = (v.chunk, v.local.map(Fx::raw));
        Pos { chunk, local }.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<WorldPos3, D::Error> {
        let Pos { chunk, local } = Pos::deserialize(d)?;
        let local = local.map(Fx);
        Ok(WorldPos3 { chunk, local }.rebase())
    }
}
