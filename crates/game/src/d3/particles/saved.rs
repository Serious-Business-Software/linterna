//! Saving an emitter with its game, and checking what a save says before believing it.

use super::{Emitter3d, Emitter3dConfig, Particle3d};
use crate::prelude::*;
use fixed::{Fx, Vec3Fx, WorldPos3};
use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Everything but the checked parameters, which are read again from the config.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedEmitter3d {
    config: Emitter3dConfig,
    #[serde(with = "crate::serde_pos3")]
    position: WorldPos3,
    #[serde(with = "crate::serde_pos3")]
    previous: WorldPos3,
    #[serde(with = "crate::serde_vec3")]
    direction: Vec3Fx,
    #[serde(with = "crate::serde_fx")]
    floor_height: Fx,
    particles: Vec<Particle3d>,
    next_serial: u64,
    stamp: Option<u32>,
    spawn_credit: u32,
    burst_pending: u32,
    continuous: bool,
}

/// A restored emitter hashes and plays on exactly as the saved one.
impl Serialize for Emitter3d {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        SavedEmitter3d {
            config: self.config.clone(),
            position: self.position,
            previous: self.previous,
            direction: self.direction,
            floor_height: self.floor_height,
            particles: self.particles.clone(),
            next_serial: self.next_serial,
            stamp: self.stamp,
            spawn_credit: self.spawn_credit,
            burst_pending: self.burst_pending,
            continuous: self.continuous,
        }
        .serialize(s)
    }
}

/// Checks the config as [`Emitter3d::new`] does, then that the rest is a state such an emitter can be in.
impl<'de> Deserialize<'de> for Emitter3d {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Emitter3d, D::Error> {
        let saved = SavedEmitter3d::deserialize(d)?;
        let mut emitter = Emitter3d::new(saved.config, saved.position).map_err(D::Error::custom)?;
        let (cap, longest) = (emitter.params.cap, emitter.params.lifetime[1]);
        let refuse = |problem: &str| Err(D::Error::custom(problem));
        if saved.particles.len() > cap as usize {
            return refuse("particles: more than the cap");
        }
        let lives = |p: &Particle3d| p.age < p.lifetime && p.lifetime <= longest;
        if !saved.particles.iter().all(lives) {
            return refuse("particles: one has outlived the config's lifetime");
        }
        let serials = saved.particles.iter().map(|p| p.serial);
        // Half the range is out of reach of any game, and leaves room to count on.
        if saved.next_serial > u64::MAX / 2
            || !serials
                .chain([saved.next_serial])
                .is_sorted_by(|a, b| a < b)
        {
            return refuse("particles: serials must go up and stay below next_serial");
        }
        if saved.spawn_credit > 0xFFFF {
            return refuse("spawn_credit: must be less than one particle");
        }
        if saved.direction.length().sub(Fx::ONE).abs() > Fx::ratio(1, 100) {
            return refuse("direction: must have length 1");
        }
        emitter.previous = saved.previous;
        emitter.direction = saved.direction;
        emitter.floor_height = saved.floor_height;
        emitter.particles = saved.particles;
        emitter.next_serial = saved.next_serial;
        emitter.stamp = saved.stamp;
        emitter.spawn_credit = saved.spawn_credit;
        emitter.burst_pending = saved.burst_pending;
        emitter.continuous = saved.continuous;
        Ok(emitter)
    }
}
