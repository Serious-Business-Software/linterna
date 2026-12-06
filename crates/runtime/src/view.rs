//! Small helpers for drawing between ticks.

use fixed::{Fx, StateHash, Vec2Fx, WorldPos};
use sim::{CpuSim, Simulator, World};

/// The earlier endpoint of interpolation: the drawn fields of the world as it was before the most recent tick.
///
/// Only what drawing reads is kept (tick, player, positions and alive state, 20 of the 36 bytes per slot), so a tick
/// never copies the whole world; velocities, health and respawn times in `prev()` are stale and must not be read.
pub struct Interp {
    prev: World,
}

impl Interp {
    pub fn new(curr: &World) -> Interp {
        Interp { prev: curr.clone() }
    }

    /// The world before the most recent `tick`, for drawing only.
    pub fn prev(&self) -> &World {
        &self.prev
    }

    /// Keeps the current drawn fields as the earlier endpoint, then runs one tick.
    pub fn tick(&mut self, sim: &mut CpuSim, input: [i8; 2]) -> StateHash {
        self.keep(sim.world());
        sim.tick(input)
    }

    /// Makes `src`'s drawn fields the earlier endpoint, reusing allocations; call it just before the tick to draw.
    pub fn keep(&mut self, src: &World) {
        let dst = &mut self.prev;
        dst.tick = src.tick;
        dst.player.clone_from(&src.player);
        let (d, s) = (&mut dst.horde, &src.horde);
        d.chunk_x.clone_from(&s.chunk_x);
        d.chunk_y.clone_from(&s.chunk_y);
        d.local_x.clone_from(&s.local_x);
        d.local_y.clone_from(&s.local_y);
        d.state.clone_from(&s.state);
    }
}

/// Copies `src` into `dst` reusing `dst`'s allocations.
pub fn copy_world(dst: &mut World, src: &World) {
    dst.tick = src.tick;
    dst.player.clone_from(&src.player);
    let (d, s) = (&mut dst.horde, &src.horde);
    d.chunk_x.clone_from(&s.chunk_x);
    d.chunk_y.clone_from(&s.chunk_y);
    d.local_x.clone_from(&s.local_x);
    d.local_y.clone_from(&s.local_y);
    d.vel_x.clone_from(&s.vel_x);
    d.vel_y.clone_from(&s.vel_y);
    d.health.clone_from(&s.health);
    d.state.clone_from(&s.state);
    d.respawn_at.clone_from(&s.respawn_at);
}

pub fn lerp_pos(a: WorldPos, b: WorldPos, t: f32) -> WorldPos {
    let d = a.delta_to(b);
    a.offset(Vec2Fx::new(
        Fx((d.x.0 as f32 * t) as i32),
        Fx((d.y.0 as f32 * t) as i32),
    ))
}
