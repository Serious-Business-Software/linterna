//! The distance formulas of the basic solids, each around its own zero point.
//!
//! One rule holds for all of them: a formula never claims to be farther from the surface than it is. In numbers, its
//! value changes by no more than the distance moved, give or take four of the smallest steps of an `Fx` for rounding.
//! Skipping empty ground is only right because of this rule.

use crate::raw;
use fixed::{Fx, Vec3Fx, isqrt_u64};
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
            Solid::Ground => None,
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
                let t = nearest_on(along, q);
                let from = [0, 1, 2].map(|i| q[i] - ((along[i] * t) >> 30));
                length(from.map(|v| v.clamp(i64::from(i32::MIN), i64::from(i32::MAX))))
                    - i64::from(radius.0)
            }
            Solid::Ground => q[1],
        };
        Fx(d.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
    }
}
