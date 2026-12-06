//! Deterministic ear-clipping triangulation for simple polygons.

use crate::geom::{NavError, Point, collinear, cross, polygon_area2, segments_touch};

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
