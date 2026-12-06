//! Shared fixed-point polygon predicates for navigation geometry.

use fixed::Vec2Fx;

/// A point in navigation space. Points use raw Q16.16 coordinates.
pub type Point = Vec2Fx;

/// Why navigation geometry could not be built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavError {
    /// A loop has fewer than three distinct corners.
    TooFewVertices,
    /// A loop has a repeated or collinear corner, or zero area.
    Degenerate,
    /// Two edges of the input cross each other.
    SelfIntersecting,
    /// A hole is not strictly inside the outer boundary.
    HoleOutside,
    /// The input has no walkable area.
    Empty,
    /// A coordinate does not fit the fixed-point world range.
    OutOfRange,
    /// The clearance radius is larger than the walkable space.
    RadiusTooLarge,
}

/// Returns twice the signed area of a loop, using raw coordinates. Counterclockwise is positive.
pub fn polygon_area2(points: &[Point]) -> i128 {
    let mut sum: i128 = 0;
    for i in 0..points.len() {
        let a = points[i];
        let b = points[(i + 1) % points.len()];
        sum += i128::from(a.x.raw()) * i128::from(b.y.raw())
            - i128::from(b.x.raw()) * i128::from(a.y.raw());
    }
    sum
}

/// Cross product of `(b - a)` and `(c - a)`, positive for a counterclockwise turn.
pub fn cross(a: Point, b: Point, c: Point) -> i128 {
    let abx = i128::from(b.x.raw()) - i128::from(a.x.raw());
    let aby = i128::from(b.y.raw()) - i128::from(a.y.raw());
    let acx = i128::from(c.x.raw()) - i128::from(a.x.raw());
    let acy = i128::from(c.y.raw()) - i128::from(a.y.raw());
    abx * acy - aby * acx
}

/// Returns true when the three points lie on one line.
pub fn collinear(a: Point, b: Point, c: Point) -> bool {
    cross(a, b, c) == 0
}

/// Returns true for a point inside the closed loop, by the even-odd rule.
pub fn point_in_polygon(points: &[Point], p: Point) -> bool {
    let mut inside = false;
    let mut j = points.len().wrapping_sub(1);
    for i in 0..points.len() {
        let a = points[i];
        let b = points[j];
        if point_on_segment(a, b, p) {
            return true;
        }
        let crosses = (a.y.raw() > p.y.raw()) != (b.y.raw() > p.y.raw());
        if crosses {
            let lhs = i128::from(p.x.raw() - a.x.raw()) * i128::from(b.y.raw() - a.y.raw());
            let rhs = i128::from(p.y.raw() - a.y.raw()) * i128::from(b.x.raw() - a.x.raw());
            if (lhs - rhs).signum() == i128::from(b.y.raw() - a.y.raw()).signum() {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

/// Returns true when a point lies on the closed segment, including its ends.
pub fn point_on_segment(a: Point, b: Point, p: Point) -> bool {
    if cross(a, b, p) != 0 {
        return false;
    }
    let min_x = a.x.raw().min(b.x.raw());
    let max_x = a.x.raw().max(b.x.raw());
    let min_y = a.y.raw().min(b.y.raw());
    let max_y = a.y.raw().max(b.y.raw());
    (min_x..=max_x).contains(&p.x.raw()) && (min_y..=max_y).contains(&p.y.raw())
}

/// Returns true when two closed segments share any point.
pub fn segments_touch(a: Point, b: Point, c: Point, d: Point) -> bool {
    let ab_c = cross(a, b, c);
    let ab_d = cross(a, b, d);
    let cd_a = cross(c, d, a);
    let cd_b = cross(c, d, b);
    if ((ab_c > 0 && ab_d < 0) || (ab_c < 0 && ab_d > 0))
        && ((cd_a > 0 && cd_b < 0) || (cd_a < 0 && cd_b > 0))
    {
        return true;
    }
    point_on_segment(a, b, c)
        || point_on_segment(a, b, d)
        || point_on_segment(c, d, a)
        || point_on_segment(c, d, b)
}

/// A convex navigation polygon with shared portal edges recorded as neighbour indices.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavPolygon {
    /// Vertex indices into the mesh's vertex array, in counterclockwise order.
    pub vertices: Vec<u32>,
    /// For each edge `i` from vertex `i` to `i + 1`, the polygon across it, or `None` at the boundary.
    pub neighbors: Vec<Option<u32>>,
}
