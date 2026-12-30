//! The distance formulas of the basic solids, each around its own zero point.
//!
//! One rule holds for all of them: a formula never claims to be farther from the surface than it is. In numbers, its
//! value changes by no more than the distance moved, give or take four of the smallest steps of an `Fx` for rounding.
//! Skipping empty ground is only right because of this rule.

use crate::raw;
use fixed::{Fx, Vec3Fx, isqrt_u64, rand};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Solid {
    Ball {
        #[serde(with = "raw::fx")]
        radius: Fx,
    },
    /// `half` is half the size on each axis, the rounding of the edges included.
    Block {
        #[serde(with = "raw::vec3")]
        half: Vec3Fx,
        #[serde(with = "raw::fx")]
        round: Fx,
    },
    /// From the zero point to `along`.
    Capsule {
        #[serde(with = "raw::vec3")]
        along: Vec3Fx,
        #[serde(with = "raw::fx")]
        radius: Fx,
    },
    /// Everything below zero.
    Ground,
    /// Around the upright axis, `half` of its height each way.
    Cylinder {
        #[serde(with = "raw::fx")]
        radius: Fx,
        #[serde(with = "raw::fx")]
        half: Fx,
    },
    /// Its base lies around the zero point, its tip is `height` above.
    Cone {
        #[serde(with = "raw::fx")]
        radius: Fx,
        #[serde(with = "raw::fx")]
        height: Fx,
    },
    /// A tube of radius `tube` whose middle runs `ring` from the upright axis.
    Torus {
        #[serde(with = "raw::fx")]
        ring: Fx,
        #[serde(with = "raw::fx")]
        tube: Fx,
    },
    /// Flat ground with hills on it, up to `high`, about `wide` from one to the next.
    Hills {
        seed: u32,
        #[serde(with = "raw::fx")]
        high: Fx,
        #[serde(with = "raw::fx")]
        wide: Fx,
    },
}

fn wide(v: Vec3Fx) -> [i64; 3] {
    [v.x, v.y, v.z].map(|c| i64::from(c.0))
}

/// The length of a vector whose parts each fit an `i32`, so the sum of their squares fits a `u64`.
fn length(v: [i64; 3]) -> i64 {
    i64::from(isqrt_u64(v.iter().map(|c| c.unsigned_abs().pow(2)).sum()))
}

fn dot(a: [i64; 3], b: [i64; 3]) -> i128 {
    (0..3).map(|i| i128::from(a[i]) * i128::from(b[i])).sum()
}

/// How far along `line` the point nearest to `p` lies, from 0 to `1 << 30`.
fn nearest_on(line: [i64; 3], p: [i64; 3]) -> i64 {
    let (part, whole) = (dot(p, line), dot(line, line));
    if part <= 0 {
        return 0;
    }
    if part >= whole {
        return 1 << 30;
    }
    // The same quotient either way. Dividing 64-bit numbers is several times faster, and short lines fit.
    match (u64::try_from(part << 30), u64::try_from(whole)) {
        (Ok(part), Ok(whole)) => (part / whole) as i64,
        _ => ((part << 30) / whole) as i64,
    }
}

fn fits(v: i64) -> i64 {
    v.clamp(i64::from(i32::MIN), i64::from(i32::MAX))
}

/// How far `p` is from the line from the zero point to `along`.
fn to_line(along: [i64; 3], p: [i64; 3]) -> i64 {
    let t = nearest_on(along, p);
    length([0, 1, 2].map(|i| fits(p[i] - ((along[i] * t) >> 30))))
}

/// The highest and the widest that hills can be, 1,024 metres.
const MOST_HILLS: i64 = 1 << 26;

/// How high the hills are at a place, in parts of `1 << 33` of their height. Three sizes of bumps are added up, each
/// half as wide as the one before. Each is a random height at every corner of a grid, blended in between, and its grid
/// is turned against the one before, or ridges would run along the axes.
fn hills(seed: u32, wide: i64, [mut x, _, mut z]: [i64; 3]) -> i64 {
    let (mut wide, mut sum) = (wide, 0);
    for (size, weight) in [(0, 5), (1, 2), (2, 1)] {
        // A turn by the angles of the triangle 3, 4, 5. It makes everything five times longer, so nothing is rounded.
        (x, z, wide) = (4 * x + 3 * z, 4 * z - 3 * x, wide * 5);
        // The corner before the place, and how far past it, blended so that the ground has no kink at a corner.
        let along = |v: i64| {
            let t = (v.rem_euclid(wide) << 29) / wide;
            let blended = (((t * t) >> 29) * ((3 << 29) - 2 * t)) >> 29;
            (v.div_euclid(wide) as u32, blended)
        };
        let ((cx, tx), (cz, tz)) = (along(x), along(z));
        let corner = |i: u32, k: u32| {
            i64::from(rand(seed, cx.wrapping_add(i), cz.wrapping_add(k), size) >> 2)
        };
        let blend = |a: i64, b: i64, t: i64| a + (((b - a) * t) >> 29);
        let [near, far] = [0, 1].map(|k| blend(corner(0, k), corner(1, k), tx));
        sum += weight * blend(near, far, tz);
        (x, z) = (2 * x, 2 * z);
    }
    sum
}

impl Solid {
    pub fn scaled(self, by: Fx) -> Solid {
        let (len, vec) = (|v: Fx| v.mul_sat(by), |v: Vec3Fx| v.scale_sat(by));
        match self {
            Solid::Ball { radius } => Solid::Ball {
                radius: len(radius),
            },
            Solid::Block { half, round } => Solid::Block {
                half: vec(half),
                round: len(round),
            },
            Solid::Capsule { along, radius } => Solid::Capsule {
                along: vec(along),
                radius: len(radius),
            },
            Solid::Ground => Solid::Ground,
            Solid::Cylinder { radius, half } => Solid::Cylinder {
                radius: len(radius),
                half: len(half),
            },
            Solid::Cone { radius, height } => Solid::Cone {
                radius: len(radius),
                height: len(height),
            },
            Solid::Torus { ring, tube } => Solid::Torus {
                ring: len(ring),
                tube: len(tube),
            },
            Solid::Hills { seed, high, wide } => Solid::Hills {
                seed,
                high: len(high),
                wide: len(wide),
            },
        }
    }

    /// The lowest and highest corner of a box that holds the solid, `None` if none does.
    pub fn bounds(&self) -> Option<[[i64; 3]; 2]> {
        let around = |half: [i64; 3]| [half.map(|h| -h), half];
        match *self {
            Solid::Ball { radius } => Some(around([i64::from(radius.0); 3])),
            Solid::Block { half, .. } => Some(around(wide(half))),
            Solid::Capsule { along, radius } => {
                let (along, r) = (wide(along), i64::from(radius.0));
                Some([along.map(|v| v.min(0) - r), along.map(|v| v.max(0) + r)])
            }
            Solid::Ground | Solid::Hills { .. } => None,
            Solid::Cylinder { radius, half } => {
                let (r, half) = (i64::from(radius.0), i64::from(half.0));
                Some(around([r, half, r]))
            }
            Solid::Cone { radius, height } => {
                let r = i64::from(radius.0);
                Some([[-r, 0, -r], [r, i64::from(height.0), r]])
            }
            Solid::Torus { ring, tube } => {
                let (ring, tube) = (i64::from(ring.0), i64::from(tube.0));
                Some(around([ring + tube, tube, ring + tube]))
            }
        }
    }

    /// The distance from `p` to the surface, below zero inside. Values past the range of an `Fx` stop at its ends.
    pub fn distance(&self, p: Vec3Fx) -> Fx {
        let q = wide(p);
        let d = match *self {
            Solid::Ball { radius } => length(q) - i64::from(radius.0),
            Solid::Block { half, round } => {
                let (half, round) = (wide(half), i64::from(round.0));
                let past = [0, 1, 2].map(|i| q[i].abs() - half[i] + round);
                let outside = length(past.map(|v| v.clamp(0, i64::from(i32::MAX))));
                outside + past[0].max(past[1]).max(past[2]).min(0) - round
            }
            Solid::Capsule { along, radius } => {
                let along = wide(along);
                to_line(along, q) - i64::from(radius.0)
            }
            Solid::Ground => q[1],
            Solid::Cylinder { radius, half } => {
                let out = length([q[0], 0, q[2]]) - i64::from(radius.0);
                let up = q[1].abs() - i64::from(half.0);
                length([fits(out).max(0), up.max(0), 0]) + out.max(up).min(0)
            }
            Solid::Cone { radius, height } => {
                // Half of it, cut upright through the axis: a triangle with its corners at the zero point, at the rim
                // and at the tip.
                let (r, h) = (i64::from(radius.0), i64::from(height.0));
                let (out, up) = (fits(length([q[0], 0, q[2]])), q[1]);
                let base = to_line([r, 0, 0], [out, up, 0]);
                let side = to_line([-r, h, 0], [fits(out - r), up, 0]);
                let within = r.min(h) > 0 && up >= 0 && dot([h, r, 0], [out - r, up, 0]) <= 0;
                let d = base.min(side);
                if within { -d } else { d }
            }
            Solid::Torus { ring, tube } => {
                let out = length([q[0], 0, q[2]]) - i64::from(ring.0);
                length([fits(out), q[1], 0]) - i64::from(tube.0)
            }
            Solid::Hills { seed, high, wide } => {
                let (high, wide) = (i64::from(high.0), i64::from(wide.0).min(MOST_HILLS));
                if high <= 0 || wide <= 0 {
                    return p.y;
                }
                let high = high.min(MOST_HILLS);
                let over = q[1] - ((high * hills(seed, wide, q)) >> 33);
                // The height over the ground is not the distance to a slope. Bumps of a height of one and a width of
                // one rise by at most 1.5 along each axis, so 2.122 in all, and the three sizes by
                // (5 * 1 + 2 * 2 + 1 * 4) / 8 of that, 3.4474. The steepest hill makes all of them safe.
                let steepest = ((high * 3_531) >> 10).pow(2) + wide.pow(2);
                let slope = i64::from(isqrt_u64(steepest as u64)) + 1;
                // The ground is never nearer than the highest top, nor deeper than the lowest valley.
                (over * wide).div_euclid(slope).clamp(q[1] - high, q[1])
            }
        };
        Fx(d.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
    }
}
