//! What a game writes to describe an emitter, and the checked numbers it becomes.

use super::cloud::{Drawn, ParticleBlend3d, ParticleLook3d, flame};
use super::forces::{Floor, Floor3d};
use super::shape::{EmitShape3d, Place};
use crate::particles::{MAX_PARTICLES, invalid, nonnegative_range, parse_fx, parse_pair};
use crate::prelude::*;
use crate::{Color, ConfigError, SpriteId};
use fixed::{Angle, Fx, Vec3Fx};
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
    /// The strongest push of the turbulence, in units a tick each tick. It varies smoothly over space and time.
    pub turbulence: String,
    /// The distance over which the turbulence repeats, above zero: small for flames, large for wind.
    pub turbulence_size: String,
    /// Degrees each tick that particles turn around the upright line through the emitter.
    pub swirl: String,
    /// A floor to bounce on or to die at.
    pub floor: Option<Floor3d>,
    /// How much of the emitter's own movement a new particle keeps, from 0 through 1.
    pub inherit_velocity: String,
    /// Widths over a particle's life, evenly spaced and blended.
    pub size: Vec<String>,
    /// How much narrower particles can be, as a share of the width, so that they differ.
    pub size_jitter: String,
    /// Colours over a particle's life, evenly spaced and blended, alpha too.
    pub colors: Vec<Color>,
    /// The least and most a particle turns, in degrees a tick.
    pub spin: [String; 2],
    /// Starts each particle at its own angle.
    pub random_angle: bool,
    pub look: ParticleLook3d,
    /// The length of a `streak` or a `flame`, in ticks of movement.
    pub stretch: String,
    pub blend: ParticleBlend3d,
    /// Lights particles by the sun, the sky and the lights.
    pub lit: bool,
    /// Multiplies the brightness. Above `"1"`, bright particles glow.
    pub glow: String,
    /// Ticks each frame of a sprite lasts, or 0 to play them all once over the particle's life.
    pub sprite_ticks: u32,
    /// An atlas sprite set by the game, drawn in place of `look`.
    #[serde(skip)]
    #[schemars(skip)]
    pub sprite: Option<SpriteId>,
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
            turbulence: text("0"),
            turbulence_size: text("2"),
            swirl: text("0"),
            floor: None,
            inherit_velocity: text("0"),
            size: vec![text("0.25"), text("0")],
            size_jitter: text("0"),
            colors: flame(),
            spin: [text("0"), text("0")],
            random_angle: false,
            look: ParticleLook3d::Soft,
            stretch: text("2"),
            blend: ParticleBlend3d::Alpha,
            lit: false,
            glow: text("1"),
            sprite_ticks: 4,
            sprite: None,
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
        let turbulence_size = not_negative("turbulence_size", &self.turbulence_size)?;
        if turbulence_size == Fx::ZERO {
            return Err(invalid("turbulence_size", "must be above 0"));
        }
        let floor = self.floor.as_ref().map(Floor3d::floor).transpose()?;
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
            turbulence: not_negative("turbulence", &self.turbulence)?,
            turbulence_waves: u32::MAX / turbulence_size.0 as u32,
            swirl: Angle::from_degrees_fx(parse_fx("swirl", &self.swirl)?),
            floor_height: floor.map_or(Fx::ZERO, |(height, _)| height),
            floor: floor.map(|(_, floor)| floor),
            inherit: share("inherit_velocity", &self.inherit_velocity)?,
            cap: self.cap,
            drawn: Drawn::new(self)?,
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

pub(super) fn share(field: &str, text: &str) -> Result<Fx, ConfigError> {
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
    pub turbulence: Fx,
    /// How many waves fit in the 2^32 raw units over which places repeat.
    pub turbulence_waves: u32,
    pub swirl: Angle,
    pub floor_height: Fx,
    pub floor: Option<Floor>,
    pub inherit: Fx,
    pub cap: u32,
    pub drawn: Drawn,
}
