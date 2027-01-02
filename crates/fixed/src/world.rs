//! World positions split into a chunk index and a local offset, so precision does not degrade far from the origin.

use crate::fx::Fx;
use crate::ops;
use crate::vec2::Vec2Fx;
use crate::world3::WorldPos3;

/// Chunk size is 1024 world units, which is `1 << 26` in raw Q16.16.
pub const CHUNK_SHIFT: u32 = 26;
pub const CHUNK_MASK: i32 = (1 << CHUNK_SHIFT) - 1;
/// Largest chunk difference `delta_to` reports; farther pairs are clamped.
pub const MAX_CHUNK_DELTA: i32 = 15;

/// A position as a chunk index plus a local offset in `0..1024` units per axis (after `rebase`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct WorldPos {
    pub chunk: [i32; 2],
    pub local: [Fx; 2],
}

impl WorldPos {
    /// Moves overflow of `local` into `chunk`. The arithmetic shift floors, so negative locals move left.
    pub fn rebase(self) -> WorldPos {
        let mut out = self;
        for i in 0..2 {
            let raw = self.local[i].0;
            // Most positions are where they belong, and a small CPU is slow to shift.
            if raw & !CHUNK_MASK == 0 {
                continue;
            }
            out.chunk[i] = ops::add(self.chunk[i], ops::shr(raw, CHUNK_SHIFT));
            out.local[i] = Fx(raw & CHUNK_MASK);
        }
        out
    }

    pub fn offset(self, d: Vec2Fx) -> WorldPos {
        WorldPos {
            chunk: self.chunk,
            local: [self.local[0].add(d.x), self.local[1].add(d.y)],
        }
        .rebase()
    }

    /// Vector from `self` to `other`, with the chunk difference clamped to `+-MAX_CHUNK_DELTA`.
    pub fn delta_to(self, other: WorldPos) -> Vec2Fx {
        let axis = |i: usize| {
            let dc =
                ops::sub(other.chunk[i], self.chunk[i]).clamp(-MAX_CHUNK_DELTA, MAX_CHUNK_DELTA);
            Fx(ops::add(
                ops::shl(dc, CHUNK_SHIFT),
                ops::sub(other.local[i].0, self.local[i].0),
            ))
        };
        Vec2Fx::new(axis(0), axis(1))
    }

    pub fn from_units(x: Fx, y: Fx) -> WorldPos {
        WorldPos {
            chunk: [0, 0],
            local: [x, y],
        }
        .rebase()
    }

    /// Lifts a 2D ground-plane position `(x, y)` to 3D `(x, elevation, -y)`.
    pub fn to_3d(self, elevation: Fx) -> WorldPos3 {
        let r = self.rebase();
        let raw_z = -((i64::from(r.chunk[1]) << CHUNK_SHIFT) + i64::from(r.local[1].0));
        WorldPos3 {
            chunk: [r.chunk[0], 0, (raw_z >> CHUNK_SHIFT) as i32],
            local: [r.local[0], elevation, Fx((raw_z as i32) & CHUNK_MASK)],
        }
        .rebase()
    }
}
