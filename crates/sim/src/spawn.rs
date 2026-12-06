//! Deterministic spawn placement from counter-based random numbers.

use crate::scenario::{Resolved, ResolvedSpawn};
use fixed::{CHUNK_SHIFT, Fx, Vec2Fx, WorldPos, mix32, rand, rand_below};

/// Position for enemy `id` at `tick`. Uniform draws one `d` per axis: the chunk comes from `d`
/// and the local offset comes from `mix32(d)`, so no axis extent ever exceeds `u32`.
pub fn spawn_position(r: &Resolved, player: WorldPos, tick: u32, id: u32) -> WorldPos {
    match r.spawn {
        ResolvedSpawn::Uniform => {
            let axis = |i: usize, stream: u32| {
                let d = rand(r.seed, tick, id, stream);
                let chunk = r.arena.origin_chunk[i] + rand_below(d, r.arena.size_chunks[i]) as i32;
                (chunk, Fx(rand_below(mix32(d), 1 << CHUNK_SHIFT) as i32))
            };
            let (cx, lx) = axis(0, 0);
            let (cy, ly) = axis(1, 1);
            WorldPos {
                chunk: [cx, cy],
                local: [lx, ly],
            }
        }
        ResolvedSpawn::NearPlayer { radius } => {
            let extent = (radius.0 as u32).wrapping_mul(2);
            let off = |stream: u32| {
                let d = rand(r.seed, tick, id, stream);
                Fx(rand_below(d, extent) as i32 - radius.0)
            };
            r.clamp_to_arena(player.offset(Vec2Fx::new(off(2), off(3))))
        }
    }
}
