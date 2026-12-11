//! Splitting convex colliders (shapes and maps contract, fixed rule 8).

use geom::GeomError;

use crate::config::POLYGON_VERTEX_CEILING;
use crate::{ConvexShape, PhysicsError, Vec2Fx};

/// A cutting line in the collider's local frame: through `point`, along `direction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SplitLine {
    pub point: Vec2Fx,
    pub direction: Vec2Fx,
}

/// A convex collider's core polygon in its local frame, counterclockwise; circles and capsules
/// have none.
pub(crate) fn core(shape: &ConvexShape) -> Result<Vec<Vec2Fx>, PhysicsError> {
    match shape {
        ConvexShape::Box { half_extents } | ConvexShape::Aabb { half_extents } => {
            let (x, y) = (half_extents.x, half_extents.y);
            Ok(vec![
                Vec2Fx::new(x.neg(), y.neg()),
                Vec2Fx::new(x, y.neg()),
                Vec2Fx::new(x, y),
                Vec2Fx::new(x.neg(), y),
            ])
        }
        ConvexShape::Polygon { vertices } => Ok(vertices.clone()),
        ConvexShape::Circle { .. } | ConvexShape::Capsule { .. } => Err(
            PhysicsError::InvalidValue("split needs a box, AABB or polygon"),
        ),
    }
}

pub(crate) fn geom_error(error: GeomError) -> PhysicsError {
    match error {
        GeomError::OutOfRange => PhysicsError::LimitExceeded("split out of range"),
        _ => PhysicsError::InvalidValue("split shape"),
    }
}

/// Whether a repaired piece is usable: at least `min_area_raw` (raw units squared) and at most
/// `max_vertices` vertices.
pub(crate) fn piece_fits(piece: &[Vec2Fx], min_area_raw: i64, max_vertices: u32) -> bool {
    let limit = max_vertices as usize;
    let area2 = geom::ring_area2(piece);
    piece.len() <= limit && area2 >= 2 * i128::from(min_area_raw)
}

/// Splits a box, AABB or polygon along `line` into `[left, right]` of its direction, each a
/// polygon in the parent collider's frame, strictly convex and starting at its canonical first
/// vertex. `None` when the line misses, a piece keeps fewer than three vertices, a piece's area
/// is below `min_area_raw`, or a piece needs more vertices than any configuration's `max_polygon_vertices` accepts
/// (64); `fracture` checks the world's own limit.
pub fn split_convex(
    shape: &ConvexShape,
    line: SplitLine,
    min_area_raw: i64,
) -> Result<Option<[ConvexShape; 2]>, PhysicsError> {
    let core = core(shape)?;
    let [left, right] =
        geom::split_convex_polygon(&core, line.point, line.direction).map_err(geom_error)?;
    let (Some(left), Some(right)) = (left, right) else {
        return Ok(None);
    };
    let fits = |piece: &[Vec2Fx]| piece_fits(piece, min_area_raw, POLYGON_VERTEX_CEILING);
    if !fits(&left) || !fits(&right) {
        return Ok(None);
    }
    Ok(Some([
        ConvexShape::Polygon { vertices: left },
        ConvexShape::Polygon { vertices: right },
    ]))
}
