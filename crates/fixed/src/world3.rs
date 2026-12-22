//! Chunked 3D world positions with a 2D ground-plane bridge.

use crate::fx::Fx;
use crate::ops;
use crate::vec3::Vec3Fx;
use crate::world::{CHUNK_MASK, CHUNK_SHIFT, MAX_CHUNK_DELTA, WorldPos};

/// A 3D position split into chunk indices and local offsets in `0..1024` units per axis (after `rebase`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct WorldPos3 {
    pub chunk: [i32; 3],
    pub local: [Fx; 3],
}

impl WorldPos3 {
    pub const ORIGIN: WorldPos3 = WorldPos3 {
        chunk: [0, 0, 0],
        local: [Fx::ZERO, Fx::ZERO, Fx::ZERO],
    };

    /// Moves overflow of `local` into `chunk`. Arithmetic shift floors, so negative locals move left.
    pub fn rebase(self) -> WorldPos3 {
        let mut out = self;
        for i in 0..3 {
            let raw = self.local[i].0;
            out.chunk[i] = ops::add(self.chunk[i], ops::shr(raw, CHUNK_SHIFT));
            out.local[i] = Fx(raw & CHUNK_MASK);
        }
        out
    }

    pub fn from_units(x: Fx, y: Fx, z: Fx) -> WorldPos3 {
        WorldPos3 {
            chunk: [0, 0, 0],
            local: [x, y, z],
        }
        .rebase()
    }

    pub fn offset(self, d: Vec3Fx) -> WorldPos3 {
        let delta = [d.x.0, d.y.0, d.z.0];
        let mut out = self;
        for (i, d_i) in delta.into_iter().enumerate() {
            let raw = i64::from(self.local[i].0) + i64::from(d_i);
            out.chunk[i] = ops::add(self.chunk[i], (raw >> CHUNK_SHIFT) as i32);
            out.local[i] = Fx((raw as i32) & CHUNK_MASK);
        }
        out
    }

    /// Vector from `self` to `other`, with each axis chunk difference clamped to `+-MAX_CHUNK_DELTA`.
    pub fn delta_to(self, other: WorldPos3) -> Vec3Fx {
        let axis = |i: usize| {
            let dc =
                ops::sub(other.chunk[i], self.chunk[i]).clamp(-MAX_CHUNK_DELTA, MAX_CHUNK_DELTA);
            Fx(ops::add(
                ops::shl(dc, CHUNK_SHIFT),
                ops::sub(other.local[i].0, self.local[i].0),
            ))
        };
        Vec3Fx::new(axis(0), axis(1), axis(2))
    }

    /// Exact raw Q16.16 displacement from `self` to `other` without chunk clamping.
    pub fn delta_raw(self, other: WorldPos3) -> [i64; 3] {
        let chunk_span = 1i64 << CHUNK_SHIFT;
        let axis = |i: usize| {
            (i64::from(other.chunk[i]) - i64::from(self.chunk[i])) * chunk_span
                + (i64::from(other.local[i].0) - i64::from(self.local[i].0))
        };
        [axis(0), axis(1), axis(2)]
    }

    /// Projects back onto the 2D ground plane (`(x, -z)`) and returns the `Y` elevation clamped to `Fx`.
    pub fn ground_2d(self) -> (WorldPos, Fx) {
        let r = self.rebase();
        let raw_y = -((i64::from(r.chunk[2]) << CHUNK_SHIFT) + i64::from(r.local[2].0));
        let elev_raw = (i64::from(r.chunk[1]) << CHUNK_SHIFT) + i64::from(r.local[1].0);
        let elev = Fx(elev_raw.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32);
        let pos2 = WorldPos {
            chunk: [r.chunk[0], (raw_y >> CHUNK_SHIFT) as i32],
            local: [r.local[0], Fx((raw_y as i32) & CHUNK_MASK)],
        };
        (pos2, elev)
    }
}
