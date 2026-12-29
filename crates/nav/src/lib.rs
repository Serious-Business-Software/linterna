//! Deterministic navigation meshes and steering for fixed-point worlds.
#![forbid(unsafe_code)]

pub mod dynamic;
pub mod geom;
mod index;
pub use index::NavQueries;
pub mod mesh;
pub mod offset;
pub mod path;
pub mod query;
pub mod shapes;
pub mod steering;
pub mod tilemap;
/// Triangulation, now in `geom` (shapes and maps contract, SA-17b): the same functions with the
/// same signatures and errors, wrapping `geom::triangulate` and `geom::triangulate_simple`.
pub mod triangulate {
    use crate::geom::{NavError, Point};
    use ::geom::GeomError;

    pub use ::geom::Triangulation;

    /// `geom::triangulate_simple`, with its errors as `NavError`.
    pub fn triangulate_simple(outer: &[Point]) -> Result<Triangulation, NavError> {
        ::geom::triangulate_simple(outer).map_err(nav_error)
    }

    /// `geom::triangulate`, with its errors as `NavError`.
    pub fn triangulate(outer: &[Point], holes: &[Vec<Point>]) -> Result<Triangulation, NavError> {
        ::geom::triangulate(outer, holes).map_err(nav_error)
    }

    /// Triangulation fails only with these four; anything else would be a new geom error.
    fn nav_error(error: GeomError) -> NavError {
        match error {
            GeomError::TooFewPoints => NavError::TooFewVertices,
            GeomError::SelfIntersecting => NavError::SelfIntersecting,
            GeomError::HoleOutside => NavError::HoleOutside,
            GeomError::OutOfRange => NavError::OutOfRange,
            _ => NavError::Degenerate,
        }
    }
}

pub use crate::geom::{NavError, NavPolygon, point_in_polygon, polygon_area2};
pub use dynamic::{DynamicNavMesh, NavSource};
pub use mesh::{NavMesh, Portal, merge_triangles};
pub use offset::shrink_polygons;
pub use path::{
    NavLimits, NavPath, PathError, PolygonPath, closest_on_polygon, closest_on_segment,
};
pub use query::NavRayHit;
pub use shapes::{NavArea, NavShapeError};
pub use steering::{SteeringAgent, arrive, avoid, flee, follow_path, seek, separation};
pub use tilemap::{tile_mesh, tile_mesh_with_radius};
pub use triangulate::{Triangulation, triangulate, triangulate_simple};
