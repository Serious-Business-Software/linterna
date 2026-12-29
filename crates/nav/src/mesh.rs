//! Convex navigation polygons, their shared edges and portals.

use std::collections::{BTreeMap, BTreeSet};

use crate::geom::{NavError, NavPolygon, Point, cross, polygon_area2};
use crate::offset::shrink_polygons;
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

    /// Builds a mesh whose walkable space keeps `radius` clearance from every boundary.
    pub fn from_polygons_with_radius(
        outer: &[Point],
        holes: &[Vec<Point>],
        radius: fixed::Fx,
    ) -> Result<NavMesh, NavError> {
        let (outer, holes) = shrink_polygons(outer, holes, radius)?;
        NavMesh::from_polygons(&outer, &holes)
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
    merge_neighbors(&vertices, &mut rings);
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

fn directed_edges(ring: &[u32]) -> impl Iterator<Item = (u32, u32)> + '_ {
    ring.iter()
        .copied()
        .zip(ring.iter().cycle().skip(1).copied())
}

type Owners = BTreeMap<(u32, u32), BTreeSet<usize>>;

fn index_ring(i: usize, ring: &[u32], owners: &mut Owners, pairs: &mut BTreeSet<(usize, usize)>) {
    for (a, b) in directed_edges(ring) {
        if let Some(others) = owners.get(&(b, a)) {
            for &j in others {
                if i != j {
                    pairs.insert((i.min(j), i.max(j)));
                }
            }
        }
        owners.entry((a, b)).or_default().insert(i);
    }
}

fn merge_neighbors(vertices: &[Point], rings: &mut Vec<Vec<u32>>) {
    // Stable slots preserve greedy order. Only pairs with a reversed edge can
    // merge, and a rejected pair needs another try only when one ring changes.
    let mut owners = Owners::new();
    let mut pairs = BTreeSet::new();
    for (i, ring) in rings.iter().enumerate() {
        index_ring(i, ring, &mut owners, &mut pairs);
    }
    while let Some((i, j)) = pairs.pop_first() {
        if rings[i].is_empty() || rings[j].is_empty() {
            continue;
        }
        if let Some(ring) = combine(vertices, &rings[i], &rings[j]) {
            for slot in [i, j] {
                for edge in directed_edges(&rings[slot]) {
                    owners.get_mut(&edge).unwrap().remove(&slot);
                }
            }
            rings[j].clear();
            rings[i] = ring;
            index_ring(i, &rings[i], &mut owners, &mut pairs);
        }
    }
    rings.retain(|r| !r.is_empty());
}

fn combine(vertices: &[Point], i: &[u32], j: &[u32]) -> Option<Vec<u32>> {
    let mut best: Option<(usize, usize, usize)> = None;
    let limit = i.len().min(j.len());
    // A shared boundary runs forward in i and backward in j. Extend
    // each matching vertex pair once, including runs across index zero.
    for (p, &vertex) in i.iter().enumerate() {
        for (end, &other) in j.iter().enumerate() {
            if vertex != other {
                continue;
            }
            let mut length = 0;
            let mut q = end;
            while length + 1 < limit {
                let prev = if q == 0 { j.len() - 1 } else { q - 1 };
                if i[(p + length + 1) % i.len()] != j[prev] {
                    break;
                }
                q = prev;
                length += 1;
            }
            // The original search broke equal-length ties by start indices.
            if length > 0
                && best.is_none_or(|(old, a, b)| length > old || (length == old && (p, q) < (a, b)))
            {
                best = Some((length, p, q));
            }
        }
    }
    let (length, p, q) = best?;
    let a = i[p];
    let b = i[(p + length) % i.len()];
    let mut path = Vec::with_capacity(i.len() + j.len() - length - 1);
    path.push(a);
    let a_in_j = (q + length) % j.len();
    let mut n = (a_in_j + 1) % j.len();
    while j[n] != b {
        path.push(j[n]);
        n = (n + 1) % j.len();
        if n == a_in_j {
            return None;
        }
    }
    path.push(b);
    let b_in_i = (p + length) % i.len();
    let mut m = (b_in_i + 1) % i.len();
    while i[m] != a {
        path.push(i[m]);
        m = (m + 1) % i.len();
        if m == b_in_i {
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
        ) < 0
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
