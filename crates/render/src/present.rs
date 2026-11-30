//! Camera and position math for drawing. Floats are fine here: nothing in this module writes simulation state.

use fixed::{Fx, WorldPos};
use sim::scenario::Resolved;

const RAW_ONE: f32 = 65536.0;
/// World units per chunk.
const CHUNK_UNITS: f32 = 1024.0;
/// `fit_arena` shows this much extra beyond the arena edge, as a fraction of the fitted size.
const ARENA_MARGIN: f32 = 1.05;

/// Position of `p` relative to `origin` in world units: the exact integer `origin.delta_to(p)` over 65536. Chunk
/// differences beyond `MAX_CHUNK_DELTA` (15 chunks) are clamped, which is fine while the view is narrower than that.
/// A camera wider than about 30 chunks (an arena that wide fitted whole) would show edge sprites clamped to the wrong place.
pub fn relative_units(p: WorldPos, origin: WorldPos) -> [f32; 2] {
    let d = origin.delta_to(p);
    [d.x.0 as f32 / RAW_ONE, d.y.0 as f32 / RAW_ONE]
}

pub fn lerp2(a: [f32; 2], b: [f32; 2], t: f32) -> [f32; 2] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// A view centred on `center` showing `half_extent_units` to each side. Positions are measured with `relative_units`, so
/// the view must stay within 15 chunks of `center` on each axis (about 30 chunks across).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub center: WorldPos,
    pub half_extent_units: [f32; 2],
}

impl Camera {
    /// Centres on the arena and shows all of it at `aspect` (width over height), with a 5 percent margin.
    pub fn fit_arena(r: &Resolved, aspect: f32) -> Camera {
        let o = r.arena.origin_chunk;
        let s = r.arena.size_chunks;
        let mut chunk = [0; 2];
        let mut local = [Fx::ZERO; 2];
        for i in 0..2 {
            chunk[i] = o[i].wrapping_add((s[i] / 2) as i32);
            if s[i] % 2 == 1 {
                local[i] = Fx(1 << (fixed::CHUNK_SHIFT - 1));
            }
        }
        let half_w = s[0] as f32 * CHUNK_UNITS / 2.0;
        let half_h = s[1] as f32 * CHUNK_UNITS / 2.0;
        let half_height = half_h.max(half_w / aspect) * ARENA_MARGIN;
        Camera {
            center: WorldPos { chunk, local },
            half_extent_units: [half_height * aspect, half_height],
        }
    }

    /// Centres on the player and shows `half_height_units` above and below, scaled by `aspect` horizontally.
    pub fn follow(player: WorldPos, half_height_units: f32, aspect: f32) -> Camera {
        Camera {
            center: player,
            half_extent_units: [half_height_units * aspect, half_height_units],
        }
    }

    /// Whether `rel` (relative to `center`) is inside the view grown by `margin` units on every side.
    pub fn contains(&self, rel: [f32; 2], margin: f32) -> bool {
        rel[0].abs() <= self.half_extent_units[0] + margin
            && rel[1].abs() <= self.half_extent_units[1] + margin
    }
}
