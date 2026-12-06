//! Building a navigation mesh from the walkable cells of a tile-map region.

use std::collections::BTreeMap;

use fixed::{Fx, Vec2Fx};
use world::{TileCoord, TileMap};

use crate::geom::{NavError, Point, point_in_polygon, polygon_area2};
use crate::mesh::{NavMesh, Portal, merge_triangles};
use crate::offset::shrink_polygons;
use crate::triangulate::Triangulation;

/// Builds a mesh from the walkable cells in the inclusive rectangle `min..=max`.
///
/// Every walkable cell contributes two counterclockwise triangles over shared corner vertices,
/// then the convex merge joins cells. Cells outside the region and solid cells are omitted, so a
/// solid cell becomes a hole in the mesh.
pub fn tile_mesh(map: &TileMap, min: TileCoord, max: TileCoord) -> Result<NavMesh, NavError> {
    if min.x > max.x || min.y > max.y {
        return Err(NavError::Empty);
    }
    let mut indices: BTreeMap<(i32, i32), u32> = BTreeMap::new();
    let mut vertices = Vec::new();
    let mut triangles = Vec::new();
    for y in min.y..=max.y {
        for x in min.x..=max.x {
            if map.get(TileCoord { x, y }).solid {
                continue;
            }
            let corners = [
                (x, y),
                (x.checked_add(1).ok_or(NavError::OutOfRange)?, y),
                (
                    x.checked_add(1).ok_or(NavError::OutOfRange)?,
                    y.checked_add(1).ok_or(NavError::OutOfRange)?,
                ),
                (x, y.checked_add(1).ok_or(NavError::OutOfRange)?),
            ];
            let mut ids = [0u32; 4];
            for (slot, &(cx, cy)) in corners.iter().enumerate() {
                ids[slot] = match indices.get(&(cx, cy)) {
                    Some(&id) => id,
                    None => {
                        let id = u32::try_from(vertices.len()).map_err(|_| NavError::OutOfRange)?;
                        vertices.push(Vec2Fx::new(Fx::from_int(cx), Fx::from_int(cy)));
                        indices.insert((cx, cy), id);
                        id
                    }
                };
            }
            triangles.push([ids[0], ids[1], ids[2]]);
            triangles.push([ids[0], ids[2], ids[3]]);
        }
    }
    if triangles.is_empty() {
        return Err(NavError::Empty);
    }
    Ok(merge_triangles(Triangulation {
        vertices,
        triangles,
    }))
}

/// Builds a tile mesh whose boundaries keep `radius` clearance from solid cells.
///
/// The walkable union is traced into boundary loops, collinear corners are removed, the outer
/// loops are offset inward and holes outward, and each component is meshed. A zero radius uses
/// [`tile_mesh`] directly. Disconnected walkable components become separate mesh regions.
pub fn tile_mesh_with_radius(
    map: &TileMap,
    min: TileCoord,
    max: TileCoord,
    radius: Fx,
) -> Result<NavMesh, NavError> {
    if radius.raw() <= 0 {
        return tile_mesh(map, min, max);
    }
    if min.x > max.x || min.y > max.y {
        return Err(NavError::Empty);
    }
    let loops = boundary_loops(map, min, max)?;
    let mut outers = Vec::new();
    let mut holes = Vec::new();
    for ring in loops {
        if polygon_area2(&ring) > 0 {
            outers.push(ring);
        } else {
            holes.push(ring);
        }
    }
    if outers.is_empty() {
        return Err(NavError::Empty);
    }
    let mut combined = NavMesh {
        vertices: Vec::new(),
        polygons: Vec::new(),
        portals: Vec::new(),
    };
    for outer in outers {
        let inside: Vec<Vec<Point>> = holes
            .iter()
            .filter(|hole| point_in_polygon(&outer, hole[0]))
            .cloned()
            .collect();
        let (outer, inside) = shrink_polygons(&outer, &inside, radius)?;
        append(&mut combined, NavMesh::from_polygons(&outer, &inside)?);
    }
    Ok(combined)
}

fn append(combined: &mut NavMesh, mesh: NavMesh) {
    let vertex_base = combined.vertices.len() as u32;
    let polygon_base = combined.polygons.len() as u32;
    combined.vertices.extend(mesh.vertices);
    for mut polygon in mesh.polygons {
        for vertex in &mut polygon.vertices {
            *vertex += vertex_base;
        }
        for neighbor in &mut polygon.neighbors {
            *neighbor = neighbor.map(|id| id + polygon_base);
        }
        combined.polygons.push(polygon);
    }
    for portal in mesh.portals {
        combined.portals.push(Portal {
            from_polygon: portal.from_polygon + polygon_base,
            to_polygon: portal.to_polygon + polygon_base,
            from: portal.from + vertex_base,
            to: portal.to + vertex_base,
        });
    }
}

fn boundary_loops(
    map: &TileMap,
    min: TileCoord,
    max: TileCoord,
) -> Result<Vec<Vec<Point>>, NavError> {
    let walkable = |x: i32, y: i32| {
        (min.x..=max.x).contains(&x)
            && (min.y..=max.y).contains(&y)
            && !map.get(TileCoord { x, y }).solid
    };
    let mut next_edge: BTreeMap<(i32, i32), (i32, i32)> = BTreeMap::new();
    let mut add = |a: (i32, i32), b: (i32, i32)| -> Result<(), NavError> {
        if next_edge.insert(a, b).is_some() {
            return Err(NavError::SelfIntersecting);
        }
        Ok(())
    };
    for y in min.y..=max.y {
        for x in min.x..=max.x {
            if !walkable(x, y) {
                continue;
            }
            if !walkable(x, y - 1) {
                add((x, y), (x + 1, y))?;
            }
            if !walkable(x + 1, y) {
                add((x + 1, y), (x + 1, y + 1))?;
            }
            if !walkable(x, y + 1) {
                add((x + 1, y + 1), (x, y + 1))?;
            }
            if !walkable(x - 1, y) {
                add((x, y + 1), (x, y))?;
            }
        }
    }
    let edge_count = next_edge.len();
    let mut loops = Vec::new();
    while let Some((&start, _)) = next_edge.iter().next() {
        let mut current = start;
        let mut ring = Vec::new();
        loop {
            let following = next_edge
                .remove(&current)
                .ok_or(NavError::SelfIntersecting)?;
            ring.push(Point::new(Fx::from_int(current.0), Fx::from_int(current.1)));
            current = following;
            if current == start {
                break;
            }
            if ring.len() > edge_count {
                return Err(NavError::SelfIntersecting);
            }
        }
        let ring = strip_collinear(ring);
        if ring.len() >= 3 {
            loops.push(ring);
        }
    }
    Ok(loops)
}

fn strip_collinear(mut ring: Vec<Point>) -> Vec<Point> {
    loop {
        let mut changed = false;
        let mut i = 0;
        while ring.len() > 3 && i < ring.len() {
            let a = ring[(i + ring.len() - 1) % ring.len()];
            let b = ring[i];
            let c = ring[(i + 1) % ring.len()];
            let cross = (i128::from(b.x.raw()) - i128::from(a.x.raw()))
                * (i128::from(c.y.raw()) - i128::from(a.y.raw()))
                - (i128::from(b.y.raw()) - i128::from(a.y.raw()))
                    * (i128::from(c.x.raw()) - i128::from(a.x.raw()));
            if cross == 0 {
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
