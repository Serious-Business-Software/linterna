//! Deterministic ear-clipping triangulation for simple polygons.

use crate::geom::{
    NavError, Point, collinear, cross, point_in_polygon, polygon_area2, segments_touch,
};

/// A triangulated polygon. Triangles index into `vertices` and wind counterclockwise.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Triangulation {
    pub vertices: Vec<Point>,
    pub triangles: Vec<[u32; 3]>,
}

/// Triangulates one simple outer loop, in a fixed vertex order.
///
/// The loop may be clockwise or counterclockwise on input. Ears are clipped in index order, so
/// equal input always gives equal output.
pub fn triangulate_simple(outer: &[Point]) -> Result<Triangulation, NavError> {
    validate(outer)?;
    let vertices = outer.to_vec();
    let mut ring: Vec<u32> = (0..outer.len() as u32).collect();
    if polygon_area2(outer) < 0 {
        ring.reverse();
    }
    let ring = without_collinear(&vertices, ring);
    let triangles = clip(&vertices, ring)?;
    Ok(Triangulation {
        vertices,
        triangles,
    })
}

/// Triangulates an outer loop and zero or more holes, in a fixed order.
///
/// Loops may be clockwise or counterclockwise on input. Holes are bridged into the outer loop
/// from their rightmost vertex, then ears are clipped in index order, so equal input always gives
/// equal output.
pub fn triangulate(outer: &[Point], holes: &[Vec<Point>]) -> Result<Triangulation, NavError> {
    validate(outer)?;
    for (i, hole) in holes.iter().enumerate() {
        validate(hole)?;
        if !point_in_polygon(outer, hole[0]) {
            return Err(NavError::HoleOutside);
        }
        for other in holes.iter().take(i) {
            if loops_touch(hole, other) {
                return Err(NavError::SelfIntersecting);
            }
        }
        if loops_touch(outer, hole) {
            return Err(NavError::SelfIntersecting);
        }
    }
    let mut vertices = outer.to_vec();
    vertices.extend(holes.iter().flatten().copied());
    let mut ring: Vec<u32> = (0..outer.len() as u32).collect();
    if polygon_area2(outer) < 0 {
        ring.reverse();
    }
    ring = without_collinear(&vertices, ring);
    let mut offset = outer.len() as u32;
    for hole in holes {
        let mut hole_ring: Vec<u32> = (offset..offset + hole.len() as u32).collect();
        if polygon_area2(hole) > 0 {
            hole_ring.reverse();
        }
        hole_ring = without_collinear(&vertices, hole_ring);
        ring = bridge(&vertices, ring, &hole_ring, outer, holes)?;
        offset += hole.len() as u32;
    }
    let triangles = clip(&vertices, ring)?;
    Ok(Triangulation {
        vertices,
        triangles,
    })
}

fn loops_touch(a: &[Point], b: &[Point]) -> bool {
    a.iter().enumerate().any(|(i, &p)| {
        let q = a[(i + 1) % a.len()];
        (0..b.len()).any(|j| {
            let r = b[j];
            let s = b[(j + 1) % b.len()];
            segments_touch(p, q, r, s)
        })
    })
}

fn bridge(
    vertices: &[Point],
    outer: Vec<u32>,
    hole: &[u32],
    source_outer: &[Point],
    source_holes: &[Vec<Point>],
) -> Result<Vec<u32>, NavError> {
    let h = (0..hole.len())
        .max_by_key(|&i| {
            let p = vertices[hole[i] as usize];
            (p.x.raw(), !p.y.raw())
        })
        .ok_or(NavError::TooFewVertices)?;
    let from = vertices[hole[h] as usize];
    let mut best: Option<(u128, usize)> = None;
    for (at, &candidate) in outer.iter().enumerate() {
        let to = vertices[candidate as usize];
        if !bridge_clear(vertices, &outer, hole, h, from, to, at) {
            continue;
        }
        let dx = i128::from(to.x.raw()) - i128::from(from.x.raw());
        let dy = i128::from(to.y.raw()) - i128::from(from.y.raw());
        let distance = (dx * dx + dy * dy) as u128;
        if best.is_none_or(|(d, _)| distance < d) {
            best = Some((distance, at));
        }
    }
    let (_, at) = best.ok_or(NavError::HoleOutside)?;
    let mid = Point::new(
        fixed::Fx((from.x.raw() + vertices[outer[at] as usize].x.raw()) / 2),
        fixed::Fx((from.y.raw() + vertices[outer[at] as usize].y.raw()) / 2),
    );
    for hole_points in source_holes {
        if point_in_polygon(hole_points, mid) {
            return Err(NavError::HoleOutside);
        }
    }
    if !point_in_polygon(source_outer, mid) {
        return Err(NavError::HoleOutside);
    }
    let mut merged = Vec::with_capacity(outer.len() + hole.len() + 2);
    merged.extend_from_slice(&outer[..=at]);
    for k in 0..hole.len() {
        merged.push(hole[(h + k) % hole.len()]);
    }
    merged.push(hole[h]);
    merged.push(outer[at]);
    merged.extend_from_slice(&outer[at + 1..]);
    Ok(merged)
}

fn bridge_clear(
    vertices: &[Point],
    outer: &[u32],
    hole: &[u32],
    h: usize,
    from: Point,
    to: Point,
    target: usize,
) -> bool {
    for i in 0..outer.len() {
        let a = vertices[outer[i] as usize];
        let b = vertices[outer[(i + 1) % outer.len()] as usize];
        if i == target || (i + 1) % outer.len() == target {
            continue;
        }
        if segments_touch(from, to, a, b) {
            return false;
        }
    }
    for i in 0..hole.len() {
        if i == h || (i + 1) % hole.len() == h {
            continue;
        }
        let a = vertices[hole[i] as usize];
        let b = vertices[hole[(i + 1) % hole.len()] as usize];
        if segments_touch(from, to, a, b) {
            return false;
        }
    }
    true
}

fn validate(points: &[Point]) -> Result<(), NavError> {
    if points.len() < 3 {
        return Err(NavError::TooFewVertices);
    }
    for i in 0..points.len() {
        let a = points[i];
        let b = points[(i + 1) % points.len()];
        let c = points[(i + 2) % points.len()];
        if a == b || collinear(a, b, c) {
            return Err(NavError::Degenerate);
        }
        for j in (i + 2)..points.len() {
            if i == 0 && j == points.len() - 1 {
                continue;
            }
            if segments_touch(a, b, points[j], points[(j + 1) % points.len()]) {
                return Err(NavError::SelfIntersecting);
            }
        }
    }
    if polygon_area2(points) == 0 {
        return Err(NavError::Degenerate);
    }
    Ok(())
}

fn without_collinear(vertices: &[Point], mut ring: Vec<u32>) -> Vec<u32> {
    loop {
        let mut changed = false;
        let mut i = 0;
        while i < ring.len() && ring.len() > 3 {
            let a = vertices[ring[(i + ring.len() - 1) % ring.len()] as usize];
            let b = vertices[ring[i] as usize];
            let c = vertices[ring[(i + 1) % ring.len()] as usize];
            if collinear(a, b, c) {
                ring.remove(i);
                changed = true;
            } else {
                i += 1;
            }
        }
        if !changed {
            return ring;
        }
    }
}

fn clip(vertices: &[Point], mut ring: Vec<u32>) -> Result<Vec<[u32; 3]>, NavError> {
    let mut triangles = Vec::with_capacity(ring.len().saturating_sub(2));
    while ring.len() > 3 {
        let mut clipped = false;
        for i in 0..ring.len() {
            let a = ring[(i + ring.len() - 1) % ring.len()];
            let b = ring[i];
            let c = ring[(i + 1) % ring.len()];
            let (pa, pb, pc) = (
                vertices[a as usize],
                vertices[b as usize],
                vertices[c as usize],
            );
            if cross(pa, pb, pc) <= 0 {
                continue;
            }
            let blocked = ring.iter().any(|&other| {
                if other == a || other == b || other == c {
                    return false;
                }
                let p = vertices[other as usize];
                p == pa || p == pb || p == pc || inside(pa, pb, pc, p)
            });
            if blocked {
                continue;
            }
            triangles.push([a, b, c]);
            ring.remove(i);
            clipped = true;
            break;
        }
        if !clipped {
            return Err(NavError::Degenerate);
        }
    }
    if cross(
        vertices[ring[0] as usize],
        vertices[ring[1] as usize],
        vertices[ring[2] as usize],
    ) <= 0
    {
        return Err(NavError::Degenerate);
    }
    triangles.push([ring[0], ring[1], ring[2]]);
    Ok(triangles)
}

fn inside(a: Point, b: Point, c: Point, p: Point) -> bool {
    cross(a, b, p) >= 0 && cross(b, c, p) >= 0 && cross(c, a, p) >= 0
}
