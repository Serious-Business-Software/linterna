//! Point location, nearest walkable points and mesh raycasts.

use fixed::{Fx, isqrt_u64};

use crate::geom::Point;
use crate::mesh::NavMesh;
use crate::path::closest_on_mesh_polygon;

/// The first boundary crossing along a segment, measured from its start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NavRayHit {
    /// The boundary point touched.
    pub point: Point,
    /// The polygon whose boundary was hit.
    pub polygon: u32,
    /// Distance from the segment start to the hit.
    pub distance: Fx,
}

impl NavMesh {
    /// Returns the closest walkable point to `point`, or `None` for an empty mesh.
    ///
    /// A point already inside the mesh is returned unchanged. Ties between polygons and edges
    /// keep the lower polygon and then the lower edge.
    pub fn nearest_point(&self, point: Point) -> Option<Point> {
        if self.locate(point).is_some() {
            return Some(point);
        }
        let mut best: Option<(u128, Point)> = None;
        for polygon in 0..self.polygons.len() as u32 {
            // Segment projection stays within the endpoint bounds even after
            // truncation. An equal lower bound cannot displace the earlier polygon.
            if let Some((limit, _)) = best {
                let ids = &self.polygons[polygon as usize].vertices;
                let mut lo = self.vertices[ids[0] as usize];
                let mut hi = lo;
                for &id in &ids[1..] {
                    let v = self.vertices[id as usize];
                    lo.x = lo.x.min(v.x);
                    lo.y = lo.y.min(v.y);
                    hi.x = hi.x.max(v.x);
                    hi.y = hi.y.max(v.y);
                }
                let dx = i128::from(point.x.clamp(lo.x, hi.x).raw()) - i128::from(point.x.raw());
                let dy = i128::from(point.y.clamp(lo.y, hi.y).raw()) - i128::from(point.y.raw());
                if (dx * dx + dy * dy) as u128 >= limit {
                    continue;
                }
            }
            let candidate = closest_on_mesh_polygon(self, polygon, point);
            let dx = i128::from(candidate.x.raw()) - i128::from(point.x.raw());
            let dy = i128::from(candidate.y.raw()) - i128::from(point.y.raw());
            let distance = (dx * dx + dy * dy) as u128;
            if best.is_none_or(|(d, _)| distance < d) {
                best = Some((distance, candidate));
            }
        }
        best.map(|(_, point)| point)
    }

    /// Casts a closed segment against the mesh's outer boundary and hole boundaries.
    ///
    /// Returns the first hit inside the segment, whether the segment starts inside or outside
    /// the mesh, or `None` when it touches no boundary.
    pub fn raycast(&self, start: Point, end: Point) -> Option<NavRayHit> {
        let mut best: Option<(i128, i128, u32, u32, Point)> = None;
        let bounds = |to: Point| {
            (
                start.x.min(to.x),
                start.x.max(to.x),
                start.y.min(to.y),
                start.y.max(to.y),
            )
        };
        let mut window = bounds(end);
        for (p, polygon) in self.polygons.iter().enumerate() {
            for edge in 0..polygon.vertices.len() {
                if polygon.neighbors[edge].is_some() {
                    continue;
                }
                let a = self.vertices[polygon.vertices[edge] as usize];
                let b =
                    self.vertices[polygon.vertices[(edge + 1) % polygon.vertices.len()] as usize];
                if a.x.max(b.x) < window.0
                    || a.x.min(b.x) > window.1
                    || a.y.max(b.y) < window.2
                    || a.y.min(b.y) > window.3
                {
                    continue;
                }
                let Some((numerator, denominator, point)) = intersection(start, end, a, b) else {
                    continue;
                };
                let replace = match best {
                    None => true,
                    Some((best_num, best_den, best_p, best_e, _)) => {
                        let lhs = numerator * best_den;
                        let rhs = best_num * denominator;
                        lhs < rhs || (lhs == rhs && (p as u32, edge as u32) < (best_p, best_e))
                    }
                };
                if replace {
                    // Truncation toward the start is monotone on each axis.
                    // An earlier hit rounds inside this closed window and
                    // inside its edge bounds (all endpoints are integral).
                    window = bounds(point);
                    best = Some((numerator, denominator, p as u32, edge as u32, point));
                }
            }
        }
        best.map(|(_, _, polygon, _, point)| {
            let dx = i128::from(point.x.raw()) - i128::from(start.x.raw());
            let dy = i128::from(point.y.raw()) - i128::from(start.y.raw());
            let square = (dx * dx + dy * dy).min(i128::from(u64::MAX)) as u64;
            NavRayHit {
                point,
                polygon,
                distance: Fx(isqrt_u64(square) as i32),
            }
        })
    }
}

fn intersection(start: Point, end: Point, a: Point, b: Point) -> Option<(i128, i128, Point)> {
    let rx = i128::from(end.x.raw()) - i128::from(start.x.raw());
    let ry = i128::from(end.y.raw()) - i128::from(start.y.raw());
    let sx = i128::from(b.x.raw()) - i128::from(a.x.raw());
    let sy = i128::from(b.y.raw()) - i128::from(a.y.raw());
    let denominator = rx * sy - ry * sx;
    if denominator == 0 {
        return None;
    }
    let qx = i128::from(a.x.raw()) - i128::from(start.x.raw());
    let qy = i128::from(a.y.raw()) - i128::from(start.y.raw());
    let t = qx * sy - qy * sx;
    let u = qx * ry - qy * rx;
    if denominator > 0 {
        if t < 0 || t > denominator || u < 0 || u > denominator {
            return None;
        }
        let point = Point::new(
            Fx((i128::from(start.x.raw()) + t * rx / denominator) as i32),
            Fx((i128::from(start.y.raw()) + t * ry / denominator) as i32),
        );
        Some((t, denominator, point))
    } else {
        if t > 0 || t < denominator || u > 0 || u < denominator {
            return None;
        }
        let point = Point::new(
            Fx((i128::from(start.x.raw()) + t * rx / denominator) as i32),
            Fx((i128::from(start.y.raw()) + t * ry / denominator) as i32),
        );
        Some((-t, -denominator, point))
    }
}
