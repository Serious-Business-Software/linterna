//! Small helpers for drawing between ticks.

use fixed::{Fx, Vec2Fx, WorldPos};
use sim::World;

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
