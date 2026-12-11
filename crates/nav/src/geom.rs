//! Navigation geometry types. The shared polygon predicates live in `geom::poly` and are
//! re-exported here.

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

pub use ::geom::poly::{
    collinear, cross, point_in_polygon, point_on_segment, polygon_area2, segments_touch,
};

/// A convex navigation polygon with shared portal edges recorded as neighbour indices.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavPolygon {
    /// Vertex indices into the mesh's vertex array, in counterclockwise order.
    pub vertices: Vec<u32>,
    /// For each edge `i` from vertex `i` to `i + 1`, the polygon across it, or `None` at the boundary.
    pub neighbors: Vec<Option<u32>>,
}
