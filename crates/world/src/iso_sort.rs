//! Back-to-front order for things drawn on an isometric map: tall tiles, units and props.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use fixed::{Fx, WorldPos};

use crate::coords::{UNIT, raw_pos};
use crate::{IsoGrid, TileCoord};

/// The space something takes on an iso map, for [`iso_depth_order`]: a footprint in sim space
/// (tiles, as [`TileCoord::center`] gives) and a range of elevation steps. A unit is a box with
/// no footprint at its feet; a wall or a table covers its tiles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IsoBox {
    lo: [i64; 3],
    hi: [i64; 3],
}

impl IsoBox {
    /// The footprint between the sim corners `min` and `max` (either order), from elevation `z`
    /// up `height` steps (a negative height counts as zero).
    pub fn new(min: WorldPos, max: WorldPos, z: Fx, height: Fx) -> Self {
        Self::from_raw(raw_pos(min), raw_pos(max), z, height)
    }

    /// One tile from elevation `z` up `height` steps.
    pub fn tile(at: TileCoord, z: Fx, height: Fx) -> Self {
        Self::tiles(at, at, z, height)
    }

    /// The inclusive tile rectangle `min..=max` (either order) from elevation `z` up `height`
    /// steps.
    pub fn tiles(min: TileCoord, max: TileCoord, z: Fx, height: Fx) -> Self {
        let (x0, x1) = (min.x.min(max.x), min.x.max(max.x));
        let (y0, y1) = (min.y.min(max.y), min.y.max(max.y));
        let lo = [x0, y0].map(|v| i64::from(v) * UNIT);
        let hi = [x1, y1].map(|v| (i64::from(v) + 1) * UNIT);
        Self::from_raw(lo, hi, z, height)
    }

    /// A unit standing at the sim point `feet`, from elevation `z` up `height` steps.
    pub fn point(feet: WorldPos, z: Fx, height: Fx) -> Self {
        Self::new(feet, feet, z, height)
    }

    fn from_raw(a: [i64; 2], b: [i64; 2], z: Fx, height: Fx) -> Self {
        let z = i64::from(z.raw());
        let top = z + i64::from(height.raw().max(0));
        Self {
            lo: [a[0].min(b[0]), a[1].min(b[1]), z],
            hi: [a[0].max(b[0]), a[1].max(b[1]), top],
        }
    }

    /// Whether this box lies wholly behind `other` on some axis: farther up the screen in `x`
    /// or `y`, or below it.
    fn behind(&self, other: &Self) -> bool {
        (0..3).any(|axis| self.hi[axis] <= other.lo[axis])
    }

    /// Its draw-space bounds `[x_min, x_max, y_min, y_max]`, in units that only need to compare
    /// with other boxes on the same grid.
    fn draw_bounds(&self, grid: IsoGrid) -> [i128; 4] {
        let [lo, hi] = [self.lo, self.hi].map(|v| v.map(i128::from));
        let hw = i128::from(grid.half_w().raw());
        let hh = i128::from(grid.half_h().raw());
        let level = i128::from(grid.level().raw());
        [
            (lo[0] - hi[1]) * hw,
            (hi[0] - lo[1]) * hw,
            -(hi[0] + hi[1]) * hh + lo[2] * level,
            -(lo[0] + lo[1]) * hh + hi[2] * level,
        ]
    }

    /// The order among boxes that do not constrain each other: nearer the top of the map first.
    fn key(&self) -> (i64, i64) {
        (
            self.lo[0] + self.lo[1] + self.hi[0] + self.hi[1],
            self.lo[2],
        )
    }
}

/// The order to draw `boxes` in, back to front, as indices into `boxes`.
///
/// Two boxes constrain each other only when their draw-space bounds touch or overlap; then the
/// one wholly behind the other on some axis (`x`, `y` or elevation) draws first. Boxes that do
/// not constrain each other draw nearer the top of the map first, then lower first, then in
/// input order. Boxes that intersect cannot be ordered correctly; they still get a fixed order.
/// The sweep can still take quadratic time when all spans on the chosen axis overlap.
pub fn iso_depth_order(grid: IsoGrid, boxes: &[IsoBox]) -> Vec<usize> {
    let n = boxes.len();
    let mut bounds: Vec<[i128; 4]> = boxes.iter().map(|b| b.draw_bounds(grid)).collect();
    // A diagonal row can project to a single column. Estimate spread
    // from a bounded sample so ordinary maps need no extra full pass.
    // The choice affects pruning only. Both intervals are still checked.
    if n >= 32 {
        let mut low = [i128::MAX; 2];
        let mut high = [i128::MIN; 2];
        for b in bounds.iter().step_by(n.div_ceil(32)) {
            for (axis, v) in [b[0], b[2]].into_iter().enumerate() {
                low[axis] = low[axis].min(v);
                high[axis] = high[axis].max(v);
            }
        }
        if high[1] - low[1] > high[0] - low[0] {
            for b in &mut bounds {
                b.swap(0, 2);
                b.swap(1, 3);
            }
        }
    }
    let mut after: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut waiting = vec![0u32; n];
    overlapping_pairs(&bounds, |a, b| {
        let (first, second) = match (boxes[a].behind(&boxes[b]), boxes[b].behind(&boxes[a])) {
            (true, false) => (a, b),
            (false, true) => (b, a),
            _ => return,
        };
        after[first].push(second);
        waiting[second] += 1;
    });
    let key = |i: usize| Reverse((boxes[i].key(), i));
    let mut ready: BinaryHeap<_> = (0..n).filter(|&i| waiting[i] == 0).map(key).collect();
    let mut placed = vec![false; n];
    let mut order = Vec::with_capacity(n);
    while order.len() < n {
        // An empty ready set means a cycle among intersecting boxes: take the smallest left.
        let next = match ready.pop() {
            Some(Reverse((_, i))) => i,
            None => (0..n)
                .filter(|&i| !placed[i])
                .min_by_key(|&i| key(i).0)
                .unwrap(),
        };
        if std::mem::replace(&mut placed[next], true) {
            continue;
        }
        order.push(next);
        for &m in &after[next] {
            waiting[m] -= 1;
            if waiting[m] == 0 && !placed[m] {
                ready.push(key(m));
            }
        }
    }
    order
}

// Sweep by the first interval. A later box can never end before the current
// box starts. A shared edge still constrains the drawing order.
fn overlapping_pairs(bounds: &[[i128; 4]], mut visit: impl FnMut(usize, usize)) {
    let mut indices: Vec<_> = (0..bounds.len()).collect();
    indices.sort_unstable_by_key(|&i| (bounds[i][0], i));
    for (i, &a) in indices.iter().enumerate() {
        let p = bounds[a];
        for &b in &indices[i + 1..] {
            let q = bounds[b];
            if q[0] > p[1] {
                break;
            }
            if p[2] <= q[3] && q[2] <= p[3] {
                visit(a, b);
            }
        }
    }
}
