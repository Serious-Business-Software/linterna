//! Deterministic fixed-point particles for games that keep their effects in the simulation.

use fixed::{Fx, Vec2Fx, WorldPos};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{Color, ConfigError, SpriteId};

/// One live particle. The slot index is the stable draw id component.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Particle {
    pub position: WorldPos,
    pub velocity: Vec2Fx,
    /// Ticks lived so far, zero on the tick it spawned.
    pub age: u32,
    /// Ticks it stays alive; it is removed once `age` reaches this.
    pub lifetime: u32,
    /// Start and end size in world units, sampled by age in [`Emitter::draw`].
    pub size: [Fx; 2],
}

/// How a particle emitter spawns, moves and draws particles.
///
/// Fixed-point values use the usual decimal strings (`"0.25"` is a quarter).
/// Colours and sprites are presentation only and are not part of the simulation hash.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct EmitterConfig {
    /// Particles spawned per tick, as a fraction; `"0.25"` spawns one every four ticks.
    pub spawn_rate: String,
    /// Inclusive `[minimum, maximum]` lifetime in ticks.
    pub lifetime: [u32; 2],
    /// Inclusive `[minimum, maximum]` initial speed in world units per tick.
    pub speed: [String; 2],
    /// The direction most particles travel in before `spread` is applied.
    pub direction: [String; 2],
    /// Radius of the random direction offset added to `direction`, in unit vectors.
    pub spread: String,
    /// Velocity added every tick, in world units per tick squared.
    pub gravity: [String; 2],
    /// Velocity multiplier applied every tick, from zero through one.
    pub drag: String,
    /// `[start, end]` size in world units across the lifetime.
    pub size: [String; 2],
    /// Colour stops sampled across the lifetime. At least one is required.
    pub colors: Vec<Color>,
    /// Maximum live particles. New particles are dropped when every slot is full.
    pub cap: u32,
    /// Ticks each sprite frame lasts when a sprite is configured.
    pub sprite_ticks: u32,
    /// An atlas sprite named by the game after config parsing; `None` draws circles.
    #[serde(skip)]
    #[schemars(skip)]
    pub sprite: Option<SpriteId>,
}

impl Default for EmitterConfig {
    fn default() -> EmitterConfig {
        let text = |value: &str| value.to_string();
        EmitterConfig {
            spawn_rate: text("0.25"),
            lifetime: [30, 60],
            speed: [text("1"), text("3")],
            direction: [text("0"), text("-1")],
            spread: text("1"),
            gravity: [text("0"), text("0.05")],
            drag: text("0.98"),
            size: [text("0.25"), text("0")],
            colors: vec![Color::Yellow, Color::Orange, Color::Red],
            cap: 256,
            sprite_ticks: 1,
            sprite: None,
        }
    }
}

impl EmitterConfig {
    /// Parses and checks every fixed-point range. Drawing fields are checked too.
    pub fn validate(&self) -> Result<(), ConfigError> {
        self.params().map(|_| ())
    }

    fn params(&self) -> Result<Params, ConfigError> {
        let spawn_rate = parse_fx("spawn_rate", &self.spawn_rate)?;
        if spawn_rate.0 < 0 {
            return Err(invalid("spawn_rate", "must not be negative"));
        }
        if self.lifetime[0] == 0 || self.lifetime[1] < self.lifetime[0] {
            return Err(invalid(
                "lifetime",
                "must be two positive ticks with the minimum no larger than the maximum",
            ));
        }
        let speed = nonnegative_range("speed", parse_pair("speed", &self.speed)?)?;
        let direction = parse_pair("direction", &self.direction)?;
        let direction = Vec2Fx::new(direction[0], direction[1]);
        if direction == Vec2Fx::ZERO {
            return Err(invalid("direction", "must not be zero"));
        }
        let direction = direction.normalize_or_zero();
        let spread = parse_fx("spread", &self.spread)?;
        if spread.0 < 0 {
            return Err(invalid("spread", "must not be negative"));
        }
        let gravity = parse_pair("gravity", &self.gravity)?;
        let gravity = Vec2Fx::new(gravity[0], gravity[1]);
        let drag = parse_fx("drag", &self.drag)?;
        if !(0..=Fx::ONE.raw()).contains(&drag.0) {
            return Err(invalid("drag", "must be from 0 through 1"));
        }
        let size = nonnegative_pair("size", parse_pair("size", &self.size)?)?;
        if self.colors.is_empty() {
            return Err(invalid("colors", "needs at least one colour stop"));
        }
        if self.cap == 0 {
            return Err(invalid("cap", "must be at least 1"));
        }
        if self.sprite_ticks == 0 {
            return Err(invalid("sprite_ticks", "must be at least 1"));
        }
        Ok(Params {
            spawn_rate,
            lifetime: self.lifetime,
            speed,
            direction,
            spread,
            gravity,
            drag,
            size,
            cap: self.cap,
        })
    }
}

fn invalid(field: &str, problem: impl ToString) -> ConfigError {
    ConfigError::Invalid {
        field: field.into(),
        problem: problem.to_string(),
    }
}

fn parse_fx(field: &str, text: &str) -> Result<Fx, ConfigError> {
    Fx::parse(text).map_err(|error| invalid(field, error))
}

fn parse_pair(field: &str, values: &[String; 2]) -> Result<[Fx; 2], ConfigError> {
    Ok([parse_fx(field, &values[0])?, parse_fx(field, &values[1])?])
}

fn nonnegative_range(field: &str, range: [Fx; 2]) -> Result<[Fx; 2], ConfigError> {
    if range[0].0 < 0 || range[1].0 < range[0].0 {
        return Err(invalid(
            field,
            "must be nonnegative with the minimum no larger than the maximum",
        ));
    }
    Ok(range)
}

fn nonnegative_pair(field: &str, pair: [Fx; 2]) -> Result<[Fx; 2], ConfigError> {
    if pair[0].0 < 0 || pair[1].0 < 0 {
        return Err(invalid(field, "must not be negative"));
    }
    Ok(pair)
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
struct Params {
    spawn_rate: Fx,
    lifetime: [u32; 2],
    speed: [Fx; 2],
    direction: Vec2Fx,
    spread: Fx,
    gravity: Vec2Fx,
    drag: Fx,
    size: [Fx; 2],
    cap: u32,
}
