//! Serde adapters that keep fixed-point fields as raw integers.

/// Serde for one [`fixed::Fx`] as its raw `i32`.
pub mod fx {
    use fixed::Fx;
    use serde::{Deserialize, Deserializer, Serializer};

    /// Writes the raw fixed-point value.
    pub fn serialize<S: Serializer>(v: &Fx, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_i32(v.raw())
    }

    /// Reads a raw fixed-point value.
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Fx, D::Error> {
        Ok(Fx(i32::deserialize(d)?))
    }
}

/// Serde for a [`fixed::Vec2Fx`] as `{ "x": raw, "y": raw }`.
pub mod vec2 {
    use fixed::{Fx, Vec2Fx};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize, Deserialize)]
    struct Repr {
        x: i32,
        y: i32,
    }

    /// Writes both raw components.
    pub fn serialize<S: Serializer>(v: &Vec2Fx, s: S) -> Result<S::Ok, S::Error> {
        Repr {
            x: v.x.raw(),
            y: v.y.raw(),
        }
        .serialize(s)
    }

    /// Reads both raw components.
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec2Fx, D::Error> {
        let r = Repr::deserialize(d)?;
        Ok(Vec2Fx::new(Fx(r.x), Fx(r.y)))
    }
}

/// Serde for the fixed-size binary [`fixed::Angle`] as its raw `u32`.
pub mod angle {
    use fixed::Angle;
    use serde::{Deserialize, Deserializer, Serializer};

    /// Writes the raw binary-angle value.
    pub fn serialize<S: Serializer>(v: &Angle, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_u32(v.bits())
    }

    /// Reads a raw binary-angle value.
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Angle, D::Error> {
        Ok(Angle::from_bits(u32::deserialize(d)?))
    }
}
