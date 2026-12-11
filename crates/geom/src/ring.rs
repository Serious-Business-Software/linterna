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
    let (d1, d2) = (orient(a, b, c).signum(), orient(a, b, d).signum());
    let (d3, d4) = (orient(c, d, a).signum(), orient(c, d, b).signum());
    (d1 * d2 < 0 && d3 * d4 < 0)
        || on_segment(a, b, c)
        || on_segment(a, b, d)
        || on_segment(c, d, a)
        || on_segment(c, d, b)
}

/// Whether a closed ring of at least three points never touches itself: non-adjacent edges share
/// no point and adjacent edges share only their common vertex.
pub fn ring_is_simple(ring: &[Vec2Fx]) -> bool {
    let n = ring.len();
    if n < 3 {
        return false;
    }
    let edge = |i: usize| (ring[i], ring[(i + 1) % n]);
    (0..n).all(|i| {
        let (a, b) = edge(i);
        let (_, c) = edge((i + 1) % n);
        // Adjacent edges overlap only when the ring doubles back along a line.
        let folds = orient(a, b, c) == 0 && !on_segment(a, c, b);
        !folds
            && a != b
            && (i + 2..n).all(|j| {
                let (p, q) = edge(j);
                (j + 1) % n == i || !segments_meet(a, b, p, q)
            })
    })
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
