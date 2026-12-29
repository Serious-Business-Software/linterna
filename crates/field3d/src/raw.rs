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
