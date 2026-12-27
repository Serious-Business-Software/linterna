//! What a game writes to describe an emitter, and the checked numbers it becomes.

use super::shape::{EmitShape3d, Place};
use crate::ConfigError;
use crate::particles::{MAX_PARTICLES, invalid, nonnegative_range, parse_fx, parse_pair};
use crate::prelude::*;
use fixed::{Fx, Vec3Fx};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How an [`Emitter3d`](super::Emitter3d) spawns and moves particles.
///
/// Numbers are the usual decimal strings (`"0.25"` is a quarter). Lengths are world units, `+Y` is up, and times
/// are ticks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Emitter3dConfig {
    /// Particles spawned each tick; `"0.25"` spawns one every four ticks.
    pub spawn_rate: String,
    /// The shortest and longest life in ticks.
    pub lifetime: [u32; 2],
    /// The space they start in.
    pub shape: EmitShape3d,
    /// Sends particles away from the middle of `shape` and not along `direction`. A cone always leans outward.
    pub outward: bool,
    /// The lowest and highest starting speed, in units a tick.
    pub speed: [String; 2],
    /// Where particles head before `spread` is applied. Any length but zero.
    pub direction: [String; 3],
    /// How far directions vary: a random point in a ball of this radius is added to the unit `direction`. `"0"`
    /// sends every particle the same way, `"0.2"` makes a narrow jet and `"4"` sends them nearly everywhere.
    pub spread: String,
    /// Added to the velocity every tick.
    pub gravity: [String; 3],
    /// The velocity is multiplied by this every tick, from 0 through 1.
    pub drag: String,
    /// How much of the emitter's own movement a new particle keeps, from 0 through 1.
    pub inherit_velocity: String,
    /// The most particles alive at once, up to [`MAX_PARTICLES`]. More are not spawned.
    pub cap: u32,
}

impl Default for Emitter3dConfig {
    fn default() -> Emitter3dConfig {
        let text = |value: &str| value.to_string();
        Emitter3dConfig {
            spawn_rate: text("0.5"),
            lifetime: [30, 60],
            shape: EmitShape3d::Point,
            outward: false,
            speed: [text("0.03"), text("0.06")],
            direction: [text("0"), text("1"), text("0")],
            spread: text("0"),
            gravity: [text("0"), text("0"), text("0")],
            drag: text("1"),
            inherit_velocity: text("0"),
            cap: 512,
        }
    }
}

impl Emitter3dConfig {
    /// Parses and checks every field.
    pub fn validate(&self) -> Result<(), ConfigError> {
        self.params().map(|_| ())
    }

    pub(super) fn params(&self) -> Result<Params3d, ConfigError> {
        if self.lifetime[0] == 0 || self.lifetime[1] < self.lifetime[0] {
            return Err(invalid(
                "lifetime",
                "must be two positive ticks with the minimum no larger than the maximum",
            ));
        }
        let direction = parse_vec("direction", &self.direction)?;
        if direction == Vec3Fx::ZERO {
            return Err(invalid("direction", "must not be zero"));
        }
        if self.cap == 0 || self.cap > MAX_PARTICLES {
            return Err(invalid(
                "cap",
                format!("must be from 1 through {MAX_PARTICLES}"),
            ));
        }
        Ok(Params3d {
            spawn_rate: not_negative("spawn_rate", &self.spawn_rate)?,
            lifetime: self.lifetime,
            place: self.shape.place()?,
            outward: self.outward,
            speed: nonnegative_range("speed", parse_pair("speed", &self.speed)?)?,
            direction: direction.normalize_or_zero(),
            spread: not_negative("spread", &self.spread)?,
            gravity: parse_vec("gravity", &self.gravity)?,
            drag: share("drag", &self.drag)?,
            inherit: share("inherit_velocity", &self.inherit_velocity)?,
            cap: self.cap,
        })
    }
}

pub(super) fn parse_vec(field: &str, [x, y, z]: &[String; 3]) -> Result<Vec3Fx, ConfigError> {
    Ok(Vec3Fx::new(
        parse_fx(field, x)?,
        parse_fx(field, y)?,
        parse_fx(field, z)?,
    ))
}

pub(super) fn not_negative(field: &str, text: &str) -> Result<Fx, ConfigError> {
    let value = parse_fx(field, text)?;
    if value < Fx::ZERO {
        return Err(invalid(field, "must not be negative"));
    }
    Ok(value)
}

fn share(field: &str, text: &str) -> Result<Fx, ConfigError> {
    let value = parse_fx(field, text)?;
    if !(Fx::ZERO..=Fx::ONE).contains(&value) {
        return Err(invalid(field, "must be from 0 through 1"));
    }
    Ok(value)
}

/// A checked [`Emitter3dConfig`].
#[derive(Clone, Debug)]
pub(super) struct Params3d {
    pub spawn_rate: Fx,
    pub lifetime: [u32; 2],
    pub place: Place,
    pub outward: bool,
    pub speed: [Fx; 2],
    pub direction: Vec3Fx,
    pub spread: Fx,
    pub gravity: Vec3Fx,
    pub drag: Fx,
    pub inherit: Fx,
    pub cap: u32,
}
