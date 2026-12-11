//! Deterministic navigation meshes and steering for fixed-point worlds.
#![forbid(unsafe_code)]

pub mod dynamic;
pub mod geom;
pub mod mesh;
pub mod offset;
pub mod path;
pub mod query;
pub mod steering;
pub mod tilemap;
pub mod triangulate;

pub use crate::geom::{NavError, NavPolygon, point_in_polygon, polygon_area2};
pub use dynamic::{DynamicNavMesh, NavSource};
pub use mesh::{NavMesh, Portal, merge_triangles};
pub use offset::shrink_polygons;
pub use path::{
    NavLimits, NavPath, PathError, PolygonPath, closest_on_polygon, closest_on_segment,
};
pub use query::NavRayHit;
pub use steering::{SteeringAgent, arrive, avoid, flee, follow_path, seek, separation};
pub use tilemap::{tile_mesh, tile_mesh_with_radius};
pub use triangulate::{Triangulation, triangulate, triangulate_simple};
