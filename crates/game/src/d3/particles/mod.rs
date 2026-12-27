//! Particles in 3D, for games that keep their effects in the simulation: an [`Emitter3d`] is part of the game's
//! state, replays exactly and saves with it.

mod cloud;
mod config;
mod forces;
mod presets;
mod saved;
mod shape;

pub use cloud::{ParticleBlend3d, ParticleCloud3d, ParticleDraw3d, ParticleLook3d};
pub use config::Emitter3dConfig;
pub use forces::{Floor3d, FloorHit3d};
pub use shape::EmitShape3d;

use crate::particles::{pick_fx, pick_u32};
use crate::prelude::*;
use crate::{ConfigError, StateHasher};
use config::Params3d;
use core::borrow::Borrow;
use fixed::{Angle, Fx, Vec3Fx, WorldPos3, mix32, rand, rand_below};
use forces::Forces;
use serde::{Deserialize, Serialize};

/// One live particle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Particle3d {
    /// How many particles its emitter had made before this one. It is never used again, so it names the particle.
    pub serial: u64,
    #[serde(with = "crate::serde_pos3")]
    pub position: WorldPos3,
    #[serde(with = "crate::serde_vec3")]
    pub velocity: Vec3Fx,
    /// Ticks lived so far, zero on the tick it spawned.
    pub age: u32,
    /// Ticks it lives; it is removed once `age` reaches this.
    pub lifetime: u32,
}

impl Particle3d {
    /// When in its first tick it was born, from 0 up to but not including 1. Births are spread over a tick so that
    /// particles leaving together at one speed do not show as shells.
    pub fn birth(&self) -> Fx {
        birth(self.serial)
    }
}

/// `v` at length 1 however short it is, or [`None`] for zero. `normalize_or_zero` measures in whole raw units, which is
/// too coarse for the direction of something that has almost stopped.
fn unit(v: Vec3Fx) -> Option<Vec3Fx> {
    let [x, y, z] = v.normalize_q30()?.map(|part| Fx(part >> 14));
    Some(Vec3Fx::new(x, y, z))
}

fn birth(serial: u64) -> Fx {
    Fx((mix32(serial as u32 ^ 0x5EED_B127) >> 16) as i32)
}

/// The random numbers of one new particle: each `stream` below [`Dice::STREAMS`] is a separate number.
#[derive(Clone, Copy)]
struct Dice {
    seed: u32,
    tick: u32,
    id: u32,
    nth: u32,
}

impl Dice {
    const LIFETIME: u32 = 0;
    const SPEED: u32 = 1;
    /// Three numbers.
    const SPREAD: u32 = 2;
    /// Five numbers.
    const SHAPE: u32 = 8;
    const STREAMS: u32 = 32;

    fn roll(self, stream: u32) -> u32 {
        let stream = self.nth.wrapping_mul(Dice::STREAMS).wrapping_add(stream);
        rand(self.seed, self.tick, self.id, stream)
    }

    /// From 0 up to but not including 1.
    fn fraction(self, stream: u32) -> Fx {
        Fx(rand_below(self.roll(stream), 1 << 16) as i32)
    }

    /// Any direction, each as likely as the next. Uses `stream` and the one after.
    fn direction(self, stream: u32) -> Vec3Fx {
        let y = Fx(rand_below(self.roll(stream), 2 << 16) as i32).sub(Fx::ONE);
        let around = Fx::ONE.sub(y.mul(y)).sqrt();
        let (sin, cos) = Angle(self.roll(stream + 1)).sin_cos();
        Vec3Fx::new(around.mul(cos), y, around.mul(sin))
    }

    /// How far out from the middle of a ball of radius 1, with every part of the ball as likely as the next. Uses
    /// `stream` and the two after.
    fn ball(self, stream: u32) -> Fx {
        let [a, b, c] = [0, 1, 2].map(|n| self.fraction(stream + n));
        a.max(b).max(c)
    }

    /// Any direction square to `axis`, a unit vector.
    fn across(self, stream: u32, axis: Vec3Fx) -> Vec3Fx {
        let steep = axis.y.abs() > Fx::ratio(9, 10);
        let side = axis.cross(if steep { Vec3Fx::X } else { Vec3Fx::Y });
        let side = side.normalize_or_zero();
        let (sin, cos) = Angle(self.roll(stream)).sin_cos();
        side.scale(cos).add(side.cross(axis).scale(sin))
    }
}

/// A source of particles in 3D.
///
/// Each tick moves every particle, removes those whose life is over, then spawns the queued bursts and what
/// `spawn_rate` adds. Particles are kept oldest first with no gaps, so a tick costs as much as there are live
/// particles, whatever the cap.
#[derive(Clone, Debug)]
pub struct Emitter3d {
    config: Emitter3dConfig,
    params: Params3d,
    position: WorldPos3,
    /// Where it was at the last tick.
    previous: WorldPos3,
    direction: Vec3Fx,
    floor_height: Fx,
    particles: Vec<Particle3d>,
    next_serial: u64,
    /// Random, from the first tick; [`None`] before it. Tells this emitter from another drawn with the same id.
    stamp: Option<u32>,
    /// The part of a particle owed by `spawn_rate`, below [`Fx::ONE`].
    spawn_credit: u32,
    burst_pending: u32,
    continuous: bool,
}

impl Emitter3d {
    /// Checks `config`. An emitter with a `spawn_rate` starts spawning at its first tick.
    pub fn new<C: Borrow<Emitter3dConfig>>(
        config: C,
        position: WorldPos3,
    ) -> Result<Emitter3d, ConfigError> {
        let config = config.borrow().clone();
        let params = config.params()?;
        let position = position.rebase();
        Ok(Emitter3d {
            continuous: params.spawn_rate > Fx::ZERO,
            direction: params.direction,
            floor_height: params.floor_height,
            config,
            params,
            position,
            previous: position,
            particles: Vec::new(),
            next_serial: 0,
            stamp: None,
            spawn_credit: 0,
            burst_pending: 0,
        })
    }

    /// The config this emitter was made from.
    pub fn config(&self) -> &Emitter3dConfig {
        &self.config
    }

    pub fn position(&self) -> WorldPos3 {
        self.position
    }

    /// Moves the emitter. Live particles keep their own paths. At the next tick the particles of `spawn_rate` are
    /// born all along the way it moved, and new particles get the config's share of its velocity.
    pub fn set_position(&mut self, position: WorldPos3) {
        self.position = position.rebase();
    }

    /// Puts the emitter somewhere else, leaving nothing along the way.
    pub fn teleport(&mut self, position: WorldPos3) {
        self.set_position(position);
        self.previous = self.position;
    }

    /// Where new particles head, a unit vector.
    pub fn direction(&self) -> Vec3Fx {
        self.direction
    }

    /// Turns the emitter, such as an exhaust with its rocket. A zero vector changes nothing.
    pub fn set_direction(&mut self, direction: Vec3Fx) {
        if let Some(direction) = unit(direction) {
            self.direction = direction;
        }
    }

    /// Moves the config's floor, such as to the ground under a walking character.
    pub fn set_floor_height(&mut self, height: Fx) {
        self.floor_height = height;
    }

    /// Queues `count` particles for the next [`Emitter3d::tick`].
    pub fn burst(&mut self, count: u32) {
        self.burst_pending = self.burst_pending.saturating_add(count);
    }

    /// Turns `spawn_rate` on or off. The part of a particle it owes is kept.
    pub fn set_continuous(&mut self, on: bool) {
        self.continuous = on;
    }

    pub fn continuous(&self) -> bool {
        self.continuous
    }

    pub fn is_emitting(&self) -> bool {
        self.continuous && self.params.spawn_rate > Fx::ZERO
    }

    /// True when nothing is alive, no burst is queued and `spawn_rate` cannot add more.
    pub fn is_idle(&self) -> bool {
        self.particles.is_empty() && self.burst_pending == 0 && !self.is_emitting()
    }

    /// Every live particle, oldest first.
    pub fn particles(&self) -> &[Particle3d] {
        &self.particles
    }

    pub fn len(&self) -> usize {
        self.particles.len()
    }

    pub fn is_empty(&self) -> bool {
        self.particles.is_empty()
    }

    /// Moves and removes particles, then spawns new ones. Give each emitter of a game its own `id`, or two alike
    /// make the same particles.
    pub fn tick(&mut self, seed: u32, tick: u32, id: u32) {
        self.stamp
            .get_or_insert_with(|| rand(seed, tick, id, u32::MAX));
        let forces = Forces::new(
            &self.params,
            [seed, tick, id],
            self.position,
            self.floor_height,
        );
        self.particles.retain_mut(|p| forces.step(p));
        let burst = core::mem::take(&mut self.burst_pending);
        let mut count = burst;
        if self.continuous {
            let credit = self.spawn_credit + self.params.spawn_rate.0 as u32;
            self.spawn_credit = credit & 0xFFFF;
            count = count.saturating_add(credit >> 16);
        }
        let room = (self.params.cap as usize).saturating_sub(self.particles.len());
        let motion = self.previous.delta_to(self.position);
        let from = core::mem::replace(&mut self.previous, self.position);
        for nth in 0..count.min(room as u32) {
            // A burst happens where the emitter is; `spawn_rate` spawns along its way.
            let from = if nth < burst { None } else { Some(from) };
            let dice = Dice {
                seed,
                tick,
                id,
                nth,
            };
            self.spawn(dice, from, motion);
        }
    }

    fn spawn(&mut self, dice: Dice, from: Option<WorldPos3>, motion: Vec3Fx) {
        let p = &self.params;
        let reach = dice.ball(Dice::SPREAD + 2).mul_sat(p.spread);
        let (offset, straight) = p.place.start(dice, self.direction, p.outward);
        let heading = straight.add_sat(dice.direction(Dice::SPREAD).scale_sat(reach));
        let heading = match heading {
            Vec3Fx::ZERO => straight,
            heading => heading.normalize_or_zero(),
        };
        let velocity = heading
            .scale_sat(pick_fx(p.speed, dice.roll(Dice::SPEED)))
            .add_sat(motion.scale_sat(p.inherit));
        let serial = self.next_serial;
        let born = birth(serial);
        let place = from.map_or(self.position, |from| from.offset(motion.scale_sat(born)));
        self.particles.push(Particle3d {
            serial,
            position: place
                .offset(offset)
                .offset(velocity.scale_sat(Fx::ONE.sub(born))),
            velocity,
            age: 0,
            lifetime: pick_u32(p.lifetime, dice.roll(Dice::LIFETIME)),
        });
        self.next_serial += 1;
    }

    /// Folds the parameters that move particles and every particle into the game's state hash. What only changes how
    /// they are drawn is left out.
    #[allow(clippy::should_implement_trait)]
    pub fn hash(&self, h: &mut StateHasher) {
        let p = &self.params;
        h.write(&p.lifetime);
        h.write(&[p.spawn_rate, p.speed[0], p.speed[1]]);
        h.write_u32(p.cap);
        p.place.hash(h);
        h.write(&p.outward);
        h.write(&[p.spread, p.drag, p.inherit]);
        write_vec(h, p.gravity);
        h.write(&(p.turbulence, p.turbulence_waves, p.swirl));
        let floor = p.floor.map(|f| (f.hit as u32, f.bounce, f.slide));
        h.write(&floor.map(|floor| (self.floor_height, floor)));
        write_vec(h, self.direction);
        write_pos(h, self.position);
        write_pos(h, self.previous);
        h.write(&self.next_serial);
        h.write(&self.stamp);
        h.write_u32(self.spawn_credit);
        h.write_u32(self.burst_pending);
        h.write(&self.continuous);
        h.write(&self.particles.len());
        for particle in &self.particles {
            h.write(&particle.serial);
            write_pos(h, particle.position);
            write_vec(h, particle.velocity);
            h.write_u32(particle.age);
            h.write_u32(particle.lifetime);
        }
    }
}

fn write_vec(h: &mut StateHasher, v: Vec3Fx) {
    h.write(&[v.x, v.y, v.z]);
}

fn write_pos(h: &mut StateHasher, p: WorldPos3) {
    h.write(&p.chunk);
    h.write(&p.local);
}
