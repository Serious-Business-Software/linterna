//! Convex navigation polygons, their shared edges and portals.

use std::collections::BTreeMap;

use crate::geom::{NavError, NavPolygon, Point, cross, polygon_area2};
use crate::triangulate::{Triangulation, triangulate};

/// A shared edge between two convex polygons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Portal {
    /// The lower-numbered polygon.
    pub from_polygon: u32,
    /// The higher-numbered polygon.
    pub to_polygon: u32,
    /// First endpoint in `from_polygon`'s counterclockwise edge order.
    pub from: u32,
    /// Second endpoint in `from_polygon`'s counterclockwise edge order.
    pub to: u32,
}

/// A convex navigation mesh with portals between neighbouring polygons.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavMesh {
    pub vertices: Vec<Point>,
    pub polygons: Vec<NavPolygon>,
    pub portals: Vec<Portal>,
}

impl NavMesh {
    /// Builds a convex mesh from an outer boundary and holes.
    pub fn from_polygons(outer: &[Point], holes: &[Vec<Point>]) -> Result<NavMesh, NavError> {
        Ok(merge_triangles(triangulate(outer, holes)?))
    }

    /// Builds a convex mesh from an existing triangulation.
    pub fn from_triangulation(triangulation: Triangulation) -> NavMesh {
        merge_triangles(triangulation)
    }

    /// Number of convex polygons in the mesh.
    pub fn polygon_count(&self) -> usize {
        self.polygons.len()
    }

    /// Returns the neighbour across polygon `polygon`'s edge `edge`.
    pub fn neighbor(&self, polygon: u32, edge: u32) -> Option<u32> {
        let polygon = self.polygons.get(polygon as usize)?;
        *polygon.neighbors.get(edge as usize)?
    }

    /// Returns true when the mesh has no walkable polygon.
    pub fn is_empty(&self) -> bool {
        self.polygons.is_empty()
    }

    /// The signed area of every polygon, in raw units squared.
    pub fn polygon_areas2(&self) -> Vec<i128> {
        self.polygons
            .iter()
            .map(|polygon| {
                let points: Vec<Point> = polygon
                    .vertices
                    .iter()
                    .map(|&i| self.vertices[i as usize])
                    .collect();
                polygon_area2(&points)
            })
            .collect()
    }
}

/// Merges adjacent triangles greedily while their union stays convex.
///
/// Pairs are tried in ascending polygon and edge order, and the first successful merge is taken,
/// so the result depends only on the triangulation's vertex indices.
pub fn merge_triangles(triangulation: Triangulation) -> NavMesh {
    let Triangulation {
        vertices,
        triangles,
    } = triangulation;
    let mut rings: Vec<Vec<u32>> = triangles.iter().map(|t| t.to_vec()).collect();
    'merge: loop {
        for i in 0..rings.len() {
            for j in (i + 1)..rings.len() {
                for edge in 0..rings[i].len() {
                    let a = rings[i][edge];
                    let b = rings[i][(edge + 1) % rings[i].len()];
                    if let Some(ring) = combine(&vertices, &rings[i], &rings[j], a, b) {
                        rings[i] = ring;
                        rings.remove(j);
                        continue 'merge;
                    }
                }
            }
        }
        break;
    }
    let mut polygons: Vec<NavPolygon> = rings
        .into_iter()
        .map(|vertices| NavPolygon {
            neighbors: vec![None; vertices.len()],
            vertices,
        })
        .collect();
    let mut edges = BTreeMap::new();
    for (p, polygon) in polygons.iter().enumerate() {
        for e in 0..polygon.vertices.len() {
            let a = polygon.vertices[e];
            let b = polygon.vertices[(e + 1) % polygon.vertices.len()];
            edges.insert((a, b), (p as u32, e as u32));
        }
    }
    for (p, polygon) in polygons.iter_mut().enumerate() {
        for e in 0..polygon.vertices.len() {
            let a = polygon.vertices[e];
            let b = polygon.vertices[(e + 1) % polygon.vertices.len()];
            if let Some(&(q, _)) = edges.get(&(b, a))
                && q as usize != p
            {
                polygon.neighbors[e] = Some(q);
            }
        }
    }
    let mut portals = Vec::new();
    for (p, polygon) in polygons.iter().enumerate() {
        for e in 0..polygon.vertices.len() {
            let a = polygon.vertices[e];
            let b = polygon.vertices[(e + 1) % polygon.vertices.len()];
            if let Some(&(q, _)) = edges.get(&(b, a))
                && (p as u32) < q
            {
                portals.push(Portal {
                    from_polygon: p as u32,
                    to_polygon: q,
                    from: a,
                    to: b,
                });
            }
        }
    }
    NavMesh {
        vertices,
        polygons,
        portals,
    }
}

fn combine(vertices: &[Point], i: &[u32], j: &[u32], a: u32, b: u32) -> Option<Vec<u32>> {
    let at = j.iter().position(|&v| v == a)?;
    if j[(at + j.len() - 1) % j.len()] != b {
        return None;
    }
    let mut path = Vec::with_capacity(i.len() + j.len() - 2);
    path.push(a);
    let mut n = (at + 1) % j.len();
    while j[n] != b {
        path.push(j[n]);
        n = (n + 1) % j.len();
        if n == at {
            return None;
        }
    }
    path.push(b);
    let bi = i.iter().position(|&v| v == b)?;
    let mut m = (bi + 1) % i.len();
    while i[m] != a {
        path.push(i[m]);
        m = (m + 1) % i.len();
        if m == bi {
            return None;
        }
    }
    if path.len() < 4 || contains_duplicate(&path) {
        return None;
    }
    let points: Vec<Point> = path.iter().map(|&v| vertices[v as usize]).collect();
    if polygon_area2(&points) <= 0 {
        return None;
    }
    for k in 0..points.len() {
        if cross(
            points[(k + points.len() - 1) % points.len()],
            points[k],
            points[(k + 1) % points.len()],
        ) <= 0
        {
            return None;
        }
    }
    Some(path)
}

fn contains_duplicate(path: &[u32]) -> bool {
    path.iter()
        .enumerate()
        .any(|(i, &a)| path[i + 1..].contains(&a))
}
