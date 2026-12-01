//! Fixed-point collision helpers for gameplay code.
//!
//! These are CPU gameplay helpers. A GPU kernel that wants them needs a WGSL twin and a parity test first.

use crate::fx::Fx;
use crate::sqrt::isqrt_u64;
use crate::vec2::Vec2Fx;

/// An axis-aligned box. `min` is at most `max` on both axes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Aabb {
    pub min: Vec2Fx,
    pub max: Vec2Fx,
}

/// A collision result. `normal` points from the other shape toward the first argument and has unit
/// length (within 2 raw units). `depth` is the penetration distance and is never negative.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Contact {
    pub normal: Vec2Fx,
    pub depth: Fx,
}

impl Aabb {
    pub fn from_center(c: Vec2Fx, half: Vec2Fx) -> Aabb {
        Aabb {
            min: c.sub(half),
            max: c.add(half),
        }
    }

    /// Boxes that only touch along an edge or corner count as overlapping.
    pub fn overlaps(&self, o: &Aabb) -> bool {
        self.min.x.0 <= o.max.x.0
            && o.min.x.0 <= self.max.x.0
            && self.min.y.0 <= o.max.y.0
            && o.min.y.0 <= self.max.y.0
    }

    /// The edges count as inside.
    pub fn contains(&self, p: Vec2Fx) -> bool {
        self.min.x.0 <= p.x.0
            && p.x.0 <= self.max.x.0
            && self.min.y.0 <= p.y.0
            && p.y.0 <= self.max.y.0
    }
}

/// Unit vector along `(dx, dy)` whose squared length is `sq` (below `2^64`, which every caller
/// guarantees by testing against a reach first). Accurate for tiny vectors too: it scales up
/// before dividing. Zero stays zero.
fn unit(dx: i64, dy: i64, sq: u128) -> Vec2Fx {
    debug_assert!(sq >> 64 == 0, "squared length does not fit in u64");
    let sq = sq as u64;
    if sq == 0 {
        return Vec2Fx::ZERO;
    }
    let s = (sq.leading_zeros() & !1).min(30);
    let len = isqrt_u64(sq << s) as i64;
    let shift = 16 + s / 2;
    let n = |c: i64| Fx(((c << shift) / len) as i32);
    Vec2Fx::new(n(dx), n(dy))
}

/// Squared length of `(dx, dy)` as a `u128`, so even full-range `i32` coordinate differences cannot wrap.
fn length_sq(dx: i64, dy: i64) -> u128 {
    (dx as i128 * dx as i128 + dy as i128 * dy as i128) as u128
}

/// Square root of a squared length that is known to be at most `u64::MAX`, as a raw length.
fn root(sq: u128) -> i64 {
    isqrt_u64(sq.min(u64::MAX as u128) as u64) as i64
}

/// Raw `i64` to `Fx`, clamped to the `i32` range (only used for reported depths, never accumulated).
fn to_fx(v: i64) -> Fx {
    Fx(v.clamp(0, i32::MAX as i64) as i32)
}

fn clamp(v: Fx, lo: Fx, hi: Fx) -> Fx {
    Fx(v.0.max(lo.0).min(hi.0))
}

/// Circle against a box. When the centre is inside the box the normal is the axis of least penetration.
/// Distances are computed in wide integers, so coordinates anywhere in the `i32` range never wrap.
pub fn circle_vs_aabb(c: Vec2Fx, r: Fx, b: &Aabb) -> Option<Contact> {
    let cx = clamp(c.x, b.min.x, b.max.x);
    let cy = clamp(c.y, b.min.y, b.max.y);
    let (dx, dy) = (c.x.0 as i64 - cx.0 as i64, c.y.0 as i64 - cy.0 as i64);
    let sq = length_sq(dx, dy);
    let reach = r.0.max(0) as u128;
    if sq > reach * reach {
        return None;
    }
    if sq != 0 {
        return Some(Contact {
            normal: unit(dx, dy, sq),
            depth: to_fx(r.0 as i64 - root(sq)),
        });
    }
    let one = Fx::ONE;
    let zero = Fx::ZERO;
    let faces = [
        (
            c.x.0 as i64 - b.min.x.0 as i64,
            Vec2Fx::new(one.neg(), zero),
        ),
        (b.max.x.0 as i64 - c.x.0 as i64, Vec2Fx::new(one, zero)),
        (
            c.y.0 as i64 - b.min.y.0 as i64,
            Vec2Fx::new(zero, one.neg()),
        ),
        (b.max.y.0 as i64 - c.y.0 as i64, Vec2Fx::new(zero, one)),
    ];
    let (dist, normal) = faces
        .iter()
        .fold(faces[0], |best, f| if f.0 < best.0 { *f } else { best });
    Some(Contact {
        normal,
        depth: to_fx(dist + r.0 as i64),
    })
}

/// Circle against circle. Coincident centres give the normal `(1, 0)`.
pub fn circle_vs_circle(a: Vec2Fx, ra: Fx, b: Vec2Fx, rb: Fx) -> Option<Contact> {
    let (dx, dy) = (a.x.0 as i64 - b.x.0 as i64, a.y.0 as i64 - b.y.0 as i64);
    let reach = (ra.0 as i64 + rb.0 as i64).max(0);
    let sq = length_sq(dx, dy);
    if sq > (reach as u128) * (reach as u128) {
        return None;
    }
    let normal = if sq == 0 {
        Vec2Fx::new(Fx::ONE, Fx::ZERO)
    } else {
        unit(dx, dy, sq)
    };
    Some(Contact {
        normal,
        depth: to_fx(reach - root(sq)),
    })
}

/// Reflects `v` about the unit normal `n`: `v - 2 (v.n) n`.
pub fn reflect(v: Vec2Fx, n: Vec2Fx) -> Vec2Fx {
    let dot = v.x.mul(n.x).add(v.y.mul(n.y));
    v.sub(n.scale(dot.add(dot)))
}
