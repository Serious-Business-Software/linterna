//! Camera and position math for drawing. Floats are fine here: nothing in this module writes simulation state.

use fixed::{Fx, Vec2Fx, WorldPos};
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

/// One axis of a world position in world units.
pub fn units(pos: WorldPos, axis: usize) -> f64 {
    let chunk_units = f64::from(1u32 << (fixed::CHUNK_SHIFT - 16));
    f64::from(pos.chunk[axis]) * chunk_units + f64::from(pos.local[axis].0) / 65536.0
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

    /// Maps a physical pixel `(x, y)` (top-left origin) in a viewport of `size` `[width, height]` to a world position.
    /// Returns `None` if either viewport side is zero or any coordinate or extent is non-finite.
    pub fn screen_to_world(&self, pixel: [f32; 2], size: [u32; 2]) -> Option<WorldPos> {
        if size[0] == 0 || size[1] == 0 {
            return None;
        }
        if !pixel[0].is_finite()
            || !pixel[1].is_finite()
            || !self.half_extent_units[0].is_finite()
            || !self.half_extent_units[1].is_finite()
        {
            return None;
        }
        let w = f64::from(size[0]);
        let h = f64::from(size[1]);
        let rel_x = ((f64::from(pixel[0]) / w) * 2.0 - 1.0) * f64::from(self.half_extent_units[0]);
        let rel_y = (1.0 - (f64::from(pixel[1]) / h) * 2.0) * f64::from(self.half_extent_units[1]);
        if !rel_x.is_finite() || !rel_y.is_finite() {
            return None;
        }
        let to_fx = |v: f64| -> Fx {
            let scaled = (v * 65536.0)
                .round()
                .clamp(f64::from(i32::MIN), f64::from(i32::MAX));
            Fx(scaled as i32)
        };
        Some(self.center.offset(Vec2Fx::new(to_fx(rel_x), to_fx(rel_y))))
    }
}
