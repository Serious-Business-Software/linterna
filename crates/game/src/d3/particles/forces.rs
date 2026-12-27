//! What acts on live particles besides gravity and drag: turbulence, swirl and the floor.

use super::Particle3d;
use super::config::{Params3d, share};
use crate::ConfigError;
use crate::particles::parse_fx;
use crate::prelude::*;
use fixed::{Angle, Fx, Vec3Fx, WorldPos3, rand};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A flat floor that particles meet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Floor3d {
    /// Its height in the world. [`Emitter3d::set_floor_height`](super::Emitter3d::set_floor_height) moves it.
    pub height: String,
    pub hit: FloorHit3d,
    /// For `bounce`, the share of the falling speed a particle comes back up with, from 0 through 1.
    pub bounce: String,
    /// For `bounce`, the share of the sideways speed it loses, from 0 through 1.
    pub friction: String,
    /// The distance above the floor over which particles fade out, so that smoke has no hard edge on the ground.
    pub soft: String,
}

/// What happens to a particle that goes below the floor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FloorHit3d {
    #[default]
    Bounce,
    /// It is gone at once, such as rain.
    Die,
    /// It goes on, for a floor that is only `soft`.
    Pass,
}

impl Default for Floor3d {
    fn default() -> Floor3d {
        Floor3d {
            height: "0".to_string(),
            hit: FloorHit3d::Bounce,
            bounce: "0.4".to_string(),
            friction: "0.2".to_string(),
            soft: "0".to_string(),
        }
    }
}

/// A checked [`Floor3d`], without its height.
#[derive(Clone, Copy, Debug)]
pub(super) struct Floor {
    pub hit: FloorHit3d,
    pub bounce: Fx,
    /// The share of the sideways speed that is left.
    pub slide: Fx,
}

impl Floor3d {
    pub(super) fn floor(&self) -> Result<(Fx, Floor), ConfigError> {
        let floor = Floor {
            hit: self.hit,
            bounce: share("floor.bounce", &self.bounce)?,
            slide: Fx::ONE.sub(share("floor.friction", &self.friction)?),
        };
        Ok((parse_fx("floor.height", &self.height)?, floor))
    }
}

impl Floor {
    /// False when the particle is gone.
    fn meet(self, height: Fx, particle: &mut Particle3d) -> bool {
        let up = |p: WorldPos3| (i64::from(p.chunk[1]) << 26) + i64::from(p.local[1].0);
        let deep = i64::from(height.0) - up(particle.position);
        if deep <= 0 || self.hit == FloorHit3d::Pass {
            return true;
        }
        let lift = Fx(deep.min(i64::from(i32::MAX)) as i32);
        particle.position = particle.position.offset(Vec3Fx::Y.scale(lift));
        let v = &mut particle.velocity;
        *v = Vec3Fx::new(v.x.mul(self.slide), v.y, v.z.mul(self.slide));
        if v.y < Fx::ZERO {
            v.y = Fx::ZERO.sub_sat(v.y).mul(self.bounce);
        }
        self.hit == FloorHit3d::Bounce
    }
}

/// What acts on every particle of one emitter in one tick.
pub(super) struct Forces<'a> {
    params: &'a Params3d,
    centre: WorldPos3,
    floor_height: Fx,
    /// The sine and cosine of the turn, when there is one.
    swirl: Option<(Fx, Fx)>,
    /// Where the waves of the turbulence are at this tick along each axis, when there is any.
    waves: Option<[u32; 3]>,
}

impl Forces<'_> {
    pub(super) fn new(
        params: &Params3d,
        [seed, tick, id]: [u32; 3],
        centre: WorldPos3,
        floor_height: Fx,
    ) -> Forces<'_> {
        // The waves drift at speeds with no common beat, one length in three to six seconds.
        let drift = [15_485_863u32, 22_801_763, 11_184_811];
        let wave = |axis: usize| {
            rand(seed, 0, id, axis as u32).wrapping_add(tick.wrapping_mul(drift[axis]))
        };
        Forces {
            params,
            centre,
            floor_height,
            swirl: (params.swirl != Angle(0)).then(|| params.swirl.sin_cos()),
            waves: (params.turbulence > Fx::ZERO).then(|| [0, 1, 2].map(wave)),
        }
    }

    /// Moves a particle by one tick. False when it is gone.
    pub(super) fn step(&self, particle: &mut Particle3d) -> bool {
        let p = self.params;
        let mut push = p.gravity;
        if let Some(waves) = self.waves {
            push = push.add_sat(self.stir(waves, particle.position));
        }
        let mut velocity = particle.velocity.add_sat(push).scale_sat(p.drag);
        if let Some((sin, cos)) = self.swirl {
            let turn = |v: Vec3Fx| {
                let x = v.x.mul_sat(cos).add_sat(v.z.mul_sat(sin));
                Vec3Fx::new(x, v.y, v.z.mul_sat(cos).sub_sat(v.x.mul_sat(sin)))
            };
            let arm = self.centre.delta_to(particle.position);
            particle.position = particle.position.offset(turn(arm).sub_sat(arm));
            velocity = turn(velocity);
        }
        particle.velocity = velocity;
        particle.position = particle.position.offset(velocity);
        particle.age = particle.age.saturating_add(1);
        particle.age < particle.lifetime
            && p.floor.is_none_or(|f| f.meet(self.floor_height, particle))
    }

    /// The turbulence at a place: an ABC flow, where the push along each axis comes from the other two, so particles
    /// are stirred and never gathered. The place is taken to 32 bits, which chunks divide evenly, so it has no seams.
    fn stir(&self, waves: [u32; 3], at: WorldPos3) -> Vec3Fx {
        let [x, y, z] = [0, 1, 2].map(|i| {
            let place = ((at.chunk[i] as u32) << 26).wrapping_add(at.local[i].0 as u32);
            place
                .wrapping_mul(self.params.turbulence_waves)
                .wrapping_add(waves[i])
        });
        let push = |a: i32, b: i32| Fx((a + b) / 2).mul_sat(self.params.turbulence);
        let quarter = |phase: u32| wave(phase.wrapping_add(1 << 30));
        Vec3Fx::new(
            push(wave(z), quarter(y)),
            push(wave(x), quarter(z)),
            push(wave(y), quarter(x)),
        )
    }
}

/// A smooth wave through 0, 1, 0 and -1 over the whole range of `phase`: two parabolas, close to a sine.
fn wave(phase: u32) -> i32 {
    let x = i64::from(phase as i32 >> 15);
    ((4 * x * (65_536 - x.abs())) >> 16) as i32
}
