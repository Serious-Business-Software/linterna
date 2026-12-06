//! Building a navigation mesh from the walkable cells of a tile-map region.

use std::collections::BTreeMap;

use fixed::{Fx, Vec2Fx};
use world::{TileCoord, TileMap};

use crate::geom::NavError;
use crate::mesh::{NavMesh, merge_triangles};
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
