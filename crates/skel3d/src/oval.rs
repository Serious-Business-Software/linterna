//! The edge of a cone that is wider one way than the other (joint limits and springs contract, JSP-24 to JSP-26).

use crate::limits::SLACK;
use crate::q30::{self, Dir};
use fixed::{Angle, isqrt_u64};

/// A cone about `center` that reaches as far as the first of `most` toward `side`, and as far as the other square to it.
pub(crate) struct Oval {
    pub center: Dir,
    pub side: Dir,
    pub most: [Angle; 2],
}

impl Oval {
    /// The nearest direction that is in the oval, or nothing for one that is in it already. A direction is seen as a point
    /// on a flat map with `center` in the middle, as far from it as the angle between them.
    pub fn edge(&self, points: Dir) -> Option<Dir> {
        let most = self.most.map(|a| i64::from(a.min(Angle::HALF_TURN).0));
        let across = q30::unit(q30::beside(self.side, self.center))?;
        let ways = [across, q30::unit(q30::cross(self.center, across))?];
        // Straight back, the wider way is as good as any.
        let off = q30::unit(q30::beside(points, self.center));
        let off = off.unwrap_or(ways[usize::from(most[1] > most[0])]);
        let lean = i64::from(q30::angle(self.center, points).0);
        let at = ways.map(|w| (lean * q30::dot(off, w)) >> 30);
        let [x, y, a, b] = [at[0], at[1], most[0] + SLACK, most[1] + SLACK].map(i128::from);
        if (x * b).pow(2) + (y * a).pow(2) <= (a * b).pow(2) {
            return None;
        }
        // 22 digits are enough for half a turn: they leave room for the squares.
        let near = nearest(most.map(|v| v >> 9), at.map(|v| v.abs() >> 9));
        let lean = isqrt_u64((near[0] * near[0] + near[1] * near[1]) as u64) << 9;
        let toward = std::array::from_fn(|i| {
            let part = |k: usize| near[k] * at[k].signum() * i64::from(ways[k][i]);
            part(0) + part(1)
        });
        Some(match q30::unit(toward) {
            Some(toward) => q30::at_angle(self.center, toward, Angle(lean)),
            None => self.center,
        })
    }
}

/// The point of the oval with the half widths `most` that is nearest to `at`, which is outside. All of it from 0 to 2^22.
///
/// That point is `m * m * p / (t + m * m)` each way, for the one `t` from 0 on that puts it on the edge.
fn nearest(most: [i64; 2], at: [i64; 2]) -> [i64; 2] {
    let shares = |t: i64| -> [i64; 2] {
        std::array::from_fn(|k| {
            let share = ((most[k] * at[k]) << 18) / (t + most[k] * most[k]).max(1);
            share.min(1 << 19)
        })
    };
    let (mut low, mut high) = (0, most[0] * at[0] + most[1] * at[1]);
    // Halved at most 45 times, and until what is left does not show.
    while high - low > 1 + (high >> 22) {
        let middle = low + (high - low) / 2;
        let [a, b] = shares(middle);
        if a * a + b * b > 1 << 36 {
            low = middle;
        } else {
            high = middle;
        }
    }
    let on_edge = shares(high);
    std::array::from_fn(|k| (most[k] * on_edge[k]) >> 18)
}
