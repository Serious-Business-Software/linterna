//! What an emitter gives the renderer: all its particles in one draw item.

use super::{Emitter3d, Emitter3dConfig, Particle3d};
use crate::d3::{DrawItem3d, DrawList3d};
use crate::particles::{invalid, parse_fx, smooth_color};
use crate::prelude::*;
use crate::{Color, ConfigError, Rgba, SpriteId};
use fixed::{Angle, Fx, Vec3Fx, WorldPos3, mix32};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What a particle without a sprite looks like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ParticleLook3d {
    /// A round dot with a soft edge.
    #[default]
    Soft,
    /// A ragged puff, for smoke and dust. There are four, picked by the particle.
    Puff,
    /// A soft line along the way it moves, `stretch` ticks of movement long, for sparks and rain.
    Streak,
    /// A tongue of flame that stands on the particle and points the way it moves, `stretch` ticks of movement longer than it is wide. There are
    /// four, picked by the particle.
    Flame,
}

impl ParticleLook3d {
    /// Whether it is stretched along the way the particle moves.
    pub fn follows_movement(self) -> bool {
        matches!(self, ParticleLook3d::Streak | ParticleLook3d::Flame)
    }
}

/// How a particle's colour joins the picture behind it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ParticleBlend3d {
    /// Covers it, such as smoke.
    #[default]
    Alpha,
    /// Adds light to it, such as fire.
    Add,
}

/// Particles drawn as one item, whatever their number. [`Emitter3d::draw`] makes them; a game can also make its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParticleCloud3d {
    /// The place `offset`s are from.
    pub origin: WorldPos3,
    /// Two clouds drawn with the same id in two ticks in a row are blended when their stamps agree. Change it when
    /// the particles are not the same ones.
    pub stamp: u32,
    pub look: ParticleLook3d,
    /// Replaces `look`.
    pub sprite: Option<SpriteId>,
    /// For a streak or a flame, its length in ticks of movement.
    pub stretch: Fx,
    pub blend: ParticleBlend3d,
    /// Lit by the sun, the sky and the lights. Otherwise drawn in its own colours.
    pub lit: bool,
    /// Multiplies the colour's brightness. Above one, bright particles glow.
    pub glow: Fx,
    /// A floor's height in the world, and the distance above it over which particles fade out.
    pub soft_floor: Option<[Fx; 2]>,
    /// In order of `serial`.
    pub particles: Vec<ParticleDraw3d>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParticleDraw3d {
    /// Names the particle within its cloud, so that it moves smoothly between ticks.
    pub serial: u64,
    pub offset: Vec3Fx,
    pub velocity: Vec3Fx,
    pub width: Fx,
    pub angle: Angle,
    pub color: Rgba,
    /// The sprite's frame.
    pub frame: u16,
    /// For a particle that is new this tick, when in the tick it was born. It is not drawn before.
    pub born: Option<Fx>,
}

impl ParticleCloud3d {
    /// The middle and half the sides of a box around every particle, or [`None`] when there are none.
    pub fn bounds(&self) -> Option<(WorldPos3, Vec3Fx)> {
        let axis = |v: fn(Vec3Fx) -> Fx| {
            let sides = self.particles.iter().map(|p| {
                let mut reach = i64::from(p.width.0) / 2;
                if self.look.follows_movement() && self.sprite.is_none() {
                    let long = i64::from(v(p.velocity).mul_sat(self.stretch).0).abs();
                    reach += if self.look == ParticleLook3d::Flame {
                        long
                    } else {
                        long / 2
                    };
                }
                let at = i64::from(v(p.offset).0);
                (at - reach, at + reach)
            });
            let (low, high) = sides.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
            let fx = |v: i64| Fx(v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32);
            Some((fx((low + high) / 2), fx((high - low) / 2 + 1)))
        };
        let (x, y, z) = (axis(|v| v.x)?, axis(|v| v.y)?, axis(|v| v.z)?);
        let middle = Vec3Fx::new(x.0, y.0, z.0);
        Some((self.origin.offset(middle), Vec3Fx::new(x.1, y.1, z.1)))
    }
}

/// The checked fields of an [`Emitter3dConfig`] that only change how particles are drawn.
#[derive(Clone, Debug)]
pub(super) struct Drawn {
    size: Vec<Fx>,
    size_jitter: Fx,
    spin: [Fx; 2],
    glow: Fx,
    stretch: Fx,
    soft_floor: Fx,
}

impl Drawn {
    pub(super) fn new(config: &Emitter3dConfig) -> Result<Drawn, ConfigError> {
        use super::config::{not_negative, share};
        if config.colors.is_empty() {
            return Err(invalid("colors", "needs at least one colour stop"));
        }
        if config.size.is_empty() {
            return Err(invalid("size", "needs at least one width"));
        }
        let widths = config.size.iter().map(|text| not_negative("size", text));
        let soft = config.floor.as_ref().map(|f| f.soft.as_str());
        let [least, most] = &config.spin;
        Ok(Drawn {
            size: widths.collect::<Result<_, _>>()?,
            size_jitter: share("size_jitter", &config.size_jitter)?,
            spin: [parse_fx("spin", least)?, parse_fx("spin", most)?],
            glow: not_negative("glow", &config.glow)?,
            stretch: not_negative("stretch", &config.stretch)?,
            soft_floor: not_negative("floor.soft", soft.unwrap_or("0"))?,
        })
    }

    /// The width at `age`, blended between the stops like the colours.
    fn width(&self, age: u32, lifetime: u32) -> Fx {
        let last = self.size.len() - 1;
        let life = u64::from(lifetime.saturating_sub(1).max(1));
        let part = u64::from(age).min(life) * last as u64;
        let stop = (part / life) as usize;
        let (a, b) = (self.size[stop], self.size[(stop + 1).min(last)]);
        let between = i128::from(b.0 - a.0) * i128::from(part % life) / i128::from(life);
        Fx(a.0 + between as i32)
    }
}

impl Emitter3d {
    /// Sets the sprite particles draw with, in place of the config's `look`. A save does not keep it.
    pub fn set_sprite(&mut self, sprite: Option<SpriteId>) {
        self.config.sprite = sprite;
    }

    /// Pushes every particle as one item with this `id`, or nothing when there are none.
    pub fn draw(&self, out: &mut DrawList3d, id: u32) {
        if self.particles.is_empty() {
            return;
        }
        let (config, drawn) = (&self.config, &self.params.drawn);
        let soft = (drawn.soft_floor > Fx::ZERO).then_some([self.floor_height, drawn.soft_floor]);
        let cloud = ParticleCloud3d {
            origin: self.position,
            stamp: self.stamp.unwrap_or(0),
            look: config.look,
            sprite: config.sprite,
            stretch: drawn.stretch,
            blend: config.blend,
            lit: config.lit,
            glow: drawn.glow,
            soft_floor: soft,
            particles: self.particles.iter().map(|p| self.drawn(p)).collect(),
        };
        out.push(id, DrawItem3d::Particles { cloud });
    }

    fn drawn(&self, p: &Particle3d) -> ParticleDraw3d {
        let (config, drawn) = (&self.config, &self.params.drawn);
        // What varies from particle to particle but never changes comes from its serial, so it is not stored.
        let vary = |salt: u32| Fx((mix32(p.serial as u32 ^ salt) >> 16) as i32);
        let narrow = Fx::ONE.sub(vary(0x51DE).mul(drawn.size_jitter));
        let [least, most] = drawn.spin;
        let spin = least.add_sat(most.sub_sat(least).mul_sat(vary(0x5914)));
        let turned = Angle::from_degrees_fx(spin).0.wrapping_mul(p.age);
        let start = if config.random_angle {
            mix32(p.serial as u32 ^ 0xA461)
        } else {
            0
        };
        let color = match config.colors.as_slice() {
            [only] => *only,
            stops => smooth_color(stops, p.age, p.lifetime),
        };
        let frames = config.sprite.map_or(1, SpriteId::frames).max(1);
        let frame = match config.sprite_ticks {
            0 => u64::from(p.age) * u64::from(frames) / u64::from(p.lifetime),
            ticks => u64::from(p.age / ticks % u32::from(frames)),
        };
        ParticleDraw3d {
            serial: p.serial,
            offset: self.position.delta_to(p.position),
            velocity: p.velocity,
            width: drawn.width(p.age, p.lifetime).mul_sat(narrow),
            angle: Angle(start.wrapping_add(turned)),
            color: color.rgba(),
            frame: frame as u16,
            born: (p.age == 0).then(|| p.birth()),
        }
    }
}

/// The default colours: a flame's.
pub(super) fn flame() -> Vec<Color> {
    vec![Color::Yellow, Color::Orange, Color::Red]
}
