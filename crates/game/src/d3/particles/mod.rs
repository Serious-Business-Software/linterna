//! Particles in 3D, for games that keep their effects in the simulation: an [`Emitter3d`] is part of the game's
//! state, replays exactly and saves with it.

mod config;

pub use config::Emitter3dConfig;

use crate::ConfigError;
use crate::particles::{pick_fx, pick_u32};
use crate::prelude::*;
use config::Params3d;
use core::borrow::Borrow;
use fixed::{Fx, Vec3Fx, WorldPos3, mix32, rand};

/// One live particle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Particle3d {
    /// How many particles its emitter had made before this one. It is never used again, so it names the particle.
    pub serial: u64,
    pub position: WorldPos3,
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
    const STREAMS: u32 = 32;

    fn roll(self, stream: u32) -> u32 {
        let stream = self.nth.wrapping_mul(Dice::STREAMS).wrapping_add(stream);
        rand(self.seed, self.tick, self.id, stream)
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
    particles: Vec<Particle3d>,
    next_serial: u64,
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
        Ok(Emitter3d {
            continuous: params.spawn_rate > Fx::ZERO,
            config,
            params,
            position: position.rebase(),
            particles: Vec::new(),
            next_serial: 0,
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

    /// Moves the emitter. Live particles keep their own paths.
    pub fn set_position(&mut self, position: WorldPos3) {
        self.position = position.rebase();
    }

    /// Queues `count` particles for the next [`Emitter3d::tick`].
    pub fn burst(&mut self, count: u32) {
        self.burst_pending = self.burst_pending.saturating_add(count);
    }

    /// Turns `spawn_rate` on or off. The part of a particle it owes is kept.
    pub fn set_continuous(&mut self, on: bool) {
        self.continuous = on;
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
        self.particles.retain_mut(|particle| {
            particle.position = particle.position.offset(particle.velocity);
            particle.age = particle.age.saturating_add(1);
            particle.age < particle.lifetime
        });
        let mut count = core::mem::take(&mut self.burst_pending);
        if self.continuous {
            let credit = self.spawn_credit + self.params.spawn_rate.0 as u32;
            self.spawn_credit = credit & 0xFFFF;
            count = count.saturating_add(credit >> 16);
        }
        let room = (self.params.cap as usize).saturating_sub(self.particles.len());
        for nth in 0..count.min(room as u32) {
            self.spawn(Dice {
                seed,
                tick,
                id,
                nth,
            });
        }
    }

    fn spawn(&mut self, dice: Dice) {
        let p = &self.params;
        let velocity = p
            .direction
            .scale_sat(pick_fx(p.speed, dice.roll(Dice::SPEED)));
        let serial = self.next_serial;
        self.particles.push(Particle3d {
            serial,
            position: self
                .position
                .offset(velocity.scale_sat(Fx::ONE.sub(birth(serial)))),
            velocity,
            age: 0,
            lifetime: pick_u32(p.lifetime, dice.roll(Dice::LIFETIME)),
        });
        self.next_serial += 1;
    }
}
