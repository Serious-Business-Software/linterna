//! Exact ring predicates (shapes and maps contract): signed area, simplicity and point location.

use fixed::Vec2Fx;

/// Where a point lies against a ring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RingSide {
    Inside,
    Boundary,
    Outside,
}

fn wide(v: Vec2Fx) -> [i128; 2] {
    [i128::from(v.x.raw()), i128::from(v.y.raw())]
}

/// The cross product of `b - a` and `c - a`: positive when `c` is left of `a -> b`.
pub fn orient(a: Vec2Fx, b: Vec2Fx, c: Vec2Fx) -> i128 {
    let ([ax, ay], [bx, by], [cx, cy]) = (wide(a), wide(b), wide(c));
    (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
}

/// Twice the signed area, counterclockwise positive.
pub fn ring_area2(ring: &[Vec2Fx]) -> i128 {
    let n = ring.len();
    (0..n)
        .map(|i| {
            let ([ax, ay], [bx, by]) = (wide(ring[i]), wide(ring[(i + 1) % n]));
            ax * by - ay * bx
        })
        .sum()
}

/// Whether `p` lies on the closed segment `a -> b`.
pub fn on_segment(a: Vec2Fx, b: Vec2Fx, p: Vec2Fx) -> bool {
    let within = |s: i32, t: i32, v: i32| s.min(t) <= v && v <= s.max(t);
    orient(a, b, p) == 0
        && within(a.x.raw(), b.x.raw(), p.x.raw())
        && within(a.y.raw(), b.y.raw(), p.y.raw())
}

/// Whether two closed segments share any point.
pub fn segments_meet(a: Vec2Fx, b: Vec2Fx, c: Vec2Fx, d: Vec2Fx) -> bool {
    crate::poly::segments_touch(a, b, c, d)
}

/// Whether a closed ring of at least three points never touches itself: non-adjacent edges share
/// no point and adjacent edges share only their common vertex.
pub fn ring_is_simple(ring: &[Vec2Fx]) -> bool {
    let n = ring.len();
    if n < 3 {
        return false;
    }
    let next = |i: usize| if i + 1 == n { 0 } else { i + 1 };
    let edge = |i: usize| (ring[i], ring[next(i)]);
    let valid_corner = |i| {
        let (a, b) = edge(i);
        let (_, c) = edge(next(i));
        // Adjacent edges overlap only when the ring doubles back along a line.
        let folds = orient(a, b, c) == 0 && !on_segment(a, c, b);
        !folds && a != b
    };
    // Check small rings directly. For larger ones check edge zero first
    // so early crossings fail without allocating and the remaining
    // edges are adjacent only at consecutive indices.
    let direct = if n < 64 { n } else { 1 };
    for i in 0..direct {
        if !valid_corner(i) {
            return false;
        }
        let (a, b) = edge(i);
        let end = if i == 0 { n - 1 } else { n };
        for j in i + 2..end {
            let (c, d) = edge(j);
            if segments_meet(a, b, c, d) {
                return false;
            }
        }
    }
    if direct == n {
        return true;
    }
    let mut spans = Vec::with_capacity(n - 1);
    for i in 1..n {
        if !valid_corner(i) {
            return false;
        }
        let (a, b) = edge(i);
        spans.push((a.x.min(b.x), a.x.max(b.x), i));
    }
    spans.sort_unstable_by_key(|s| s.0);
    for (k, &(_, end, i)) in spans.iter().enumerate() {
        let (a, b) = edge(i);
        for &(start, _, j) in &spans[k + 1..] {
            // Equal endpoints can touch, including on vertical edges.
            if start > end {
                break;
            }
            if i.abs_diff(j) == 1 {
                continue;
            }
            let (c, d) = edge(j);
            if segments_meet(a, b, c, d) {
                return false;
            }
        }
    }
    true
}

/// Where `point` lies against `ring`, exactly, by crossing parity with a half-open rule.
pub fn point_in_ring(ring: &[Vec2Fx], point: Vec2Fx) -> RingSide {
    let n = ring.len();
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        if on_segment(a, b, point) {
            return RingSide::Boundary;
        }
        let (ay, by, py) = (a.y.raw(), b.y.raw(), point.y.raw());
        if (ay > py) != (by > py) {
            // The edge crosses the horizontal line through `point`; count it when right of it.
            let side = orient(a, b, point);
            if (by > ay) == (side > 0) {
                inside = !inside;
            }
        }
    }
    if inside {
        RingSide::Inside
    } else {
        RingSide::Outside
    }
}
