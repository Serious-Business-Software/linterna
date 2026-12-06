//! Serde helpers for `Fx` and `Vec2Fx`, which live in `fixed` and so cannot implement serde themselves.
//! Use them as `#[serde(with = "game::serde_fx")]` and `#[serde(with = "game::serde_fx::vec2")]`, and for a
//! config that derives `JsonSchema` add `#[schemars(with = "i32")]` or `#[schemars(with = "[i32; 2]")]`.
//! A value is written as its raw Q16.16 `i32` (`Fx::ONE` is `65536`), so it round-trips exactly, the same
//! form `serde_pos` uses for a position's local offset.
//!
//! ```
//! use fixed::Fx;
//!
//! #[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
//! struct Config {
//!     #[serde(with = "game::serde_fx")]
//!     #[schemars(with = "i32")]
//!     speed: Fx,
//! }
//!
//! let json = serde_json::to_string(&Config { speed: Fx::ONE }).unwrap();
//! assert_eq!(json, r#"{"speed":65536}"#);
//! let schema = serde_json::to_value(schemars::schema_for!(Config)).unwrap();
//! assert_eq!(schema["properties"]["speed"]["type"], "integer");
//! ```

use fixed::{Fx, Vec2Fx};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub fn serialize<S: Serializer>(v: &Fx, s: S) -> Result<S::Ok, S::Error> {
    v.raw().serialize(s)
}

pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Fx, D::Error> {
    i32::deserialize(d).map(Fx)
}

/// `Vec2Fx` as `[x, y]` raw `i32`s.
pub mod vec2 {
    use super::*;

    pub fn serialize<S: Serializer>(v: &Vec2Fx, s: S) -> Result<S::Ok, S::Error> {
        [v.x.raw(), v.y.raw()].serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec2Fx, D::Error> {
        let [x, y] = <[i32; 2]>::deserialize(d)?;
        Ok(Vec2Fx::new(Fx(x), Fx(y)))
    }
}

/// `Option<Fx>` as a raw `i32` or `null`.
pub mod option {
    use super::*;

    pub fn serialize<S: Serializer>(v: &Option<Fx>, s: S) -> Result<S::Ok, S::Error> {
        v.map(Fx::raw).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Fx>, D::Error> {
        Ok(Option::<i32>::deserialize(d)?.map(Fx))
    }
}
