//! What keeps the points of a sheet of cloth together (cloth contract, CLO-11 and CLO-12).

use crate::cloth::Sheet;
use crate::cloth_net::{UNIT, V, add, dot, inside, sub, times};
use crate::q30;
use fixed::{Angle, Fx, isqrt_u64, isqrt_u128};

/// Further than two points can be apart. A tie of this length or more counts as one of this length.
const FAR: i64 = 128 * UNIT;

/// Two points that stay between `least` and `most` apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Tie {
    pub ends: [usize; 2],
    least: i64,
    most: i64,
}

/// The ties of a sheet whose points are numbered row by row, each from its pin down, in the order in which they are solved,
/// and the ways that colliders push.
pub(crate) fn ties(sheet: &Sheet) -> (Vec<Tie>, Vec<[usize; 2]>) {
    let feel = &sheet.feel;
    // Where each row starts and how many bones it has.
    let mut rows = Vec::new();
    let mut points = 0;
    for row in &sheet.rows {
        rows.push((points, row.given.bones.len()));
        points += row.rest.len();
    }
    let rest: Vec<_> = sheet.rows.iter().flat_map(|r| &r.rest).collect();
    let way = |a: usize, b: usize| -> V {
        std::array::from_fn(|i| i64::from(rest[b][i]) - i64::from(rest[a][i]))
    };
    let (mut ties, mut ways) = (Vec::new(), Vec::new());
    let mut tie = |a, b, least: Fx, most: Fx| {
        let far = long(way(a, b));
        let part = |by: Fx| ((far * i128::from(by.0)) >> 16).min(FAR.into()) as i64;
        let [least, most] = [least, most].map(part);
        let ends = [a, b];
        ties.push(Tie { ends, least, most });
    };
    let count = rows.len();
    let deepest = rows.iter().map(|r| r.1).max().unwrap_or(0);
    let pairs = if sheet.closed {
        count
    } else {
        count.max(1) - 1
    };
    for k in 0..deepest {
        for &(p, _) in rows.iter().filter(|r| k < r.1) {
            tie(p + k, p + k + 1, Fx::ONE, Fx::ONE);
            ways.push([p + k, p + k + 1]);
        }
        for r in 0..pairs {
            let ((p, links), (q, others)) = (rows[r], rows[(r + 1) % count]);
            if k < links.min(others) {
                tie(p + k + 1, q + k + 1, feel.fold, feel.give);
                ways.push([p + k + 1, q + k + 1]);
                tie(p + k, q + k + 1, Fx::ZERO, feel.shear);
                tie(q + k, p + k + 1, Fx::ZERO, feel.shear);
            }
        }
    }
    for k in 1..deepest {
        for p in rows.iter().filter(|r| k < r.1).map(|r| r.0 + k) {
            ties.push(Tie {
                ends: [p - 1, p + 1],
                least: bent([way(p - 1, p), way(p, p + 1)], feel.bend),
                most: FAR,
            });
        }
    }
    (ties, ways)
}

/// How long a way of 16 digits is, with 24.
fn long(v: V) -> i128 {
    let square: i128 = v.iter().map(|&c| i128::from(c) * i128::from(c)).sum();
    i128::from(isqrt_u128((square << 16) as u128))
}

/// How far apart the ends of two bones are when their joint bends by `more` than at rest, where they run along `ways`.
fn bent(ways: [V; 2], more: Angle) -> i64 {
    let [Some(a), Some(b)] = ways.map(q30::unit) else {
        return 0;
    };
    let turn = q30::angle(a, b).0.saturating_add(more.0);
    let cos = Angle(turn).min(Angle::HALF_TURN).cos();
    let [a, b] = ways.map(long);
    let square = a * a + b * b + ((2 * a * b * i128::from(cos.0)) >> 16);
    isqrt_u128(square.max(0) as u128).min(FAR as u64) as i64
}

impl Tie {
    /// Brings its two points as near or as far as it lets them. `pins` says which of them stay, and two that are free go half of
    /// the way each.
    pub(crate) fn hold(&self, pins: [bool; 2], at: &mut [V]) {
        let [a, b] = self.ends;
        let mut way = sub(at[b], at[a]);
        let square = dot(way, way);
        let want = if square > self.most * self.most {
            self.most
        } else if square < self.least * self.least {
            self.least
        } else {
            return;
        };
        let mut long = i64::from(isqrt_u64(square as u64));
        let mut past = long - want;
        if square == 0 {
            // Any way will do, and the first goes toward minus X.
            (way, long, past) = ([1, 0, 0], 1, -want);
        }
        let share = (past << 24) / long;
        match pins {
            [true, true] => {}
            [true, false] => at[b] = inside(sub(at[b], times(way, share, 24))),
            [false, true] => at[a] = inside(add(at[a], times(way, share, 24))),
            [false, false] => {
                let half = times(way, share, 25);
                at[a] = inside(add(at[a], half));
                at[b] = inside(sub(at[b], half));
            }
        }
    }
}
