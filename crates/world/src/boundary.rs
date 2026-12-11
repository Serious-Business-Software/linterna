//! A shape's collision boundary (shapes and maps contract, fixed rules 2 and 15): canonical
//! subdivision and chain-length splits. Shared-edge stitching arrives in SM0-13.

use std::sync::Arc;

use fixed::Vec2Fx;
use geom::Sidedness;

use crate::shapes::*;

/// The most segments in one run: `physics::MAX_CHAIN_POINTS - 1`, which physics asserts.
#[doc(hidden)]
pub const MAX_RUN_SEGMENTS: usize = 4095;

/// One run of a shape's collision boundary, anchor-relative. `ring` is 0 for a polyline or an
/// outer ring and `1 + hole` for a hole; `piece` numbers a ring's runs in ascending
/// `first_segment`, the index of the run's first segment after subdivision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundaryRun {
    pub ring: u16,
    pub piece: u16,
    pub first_segment: u32,
    pub points: Arc<[Vec2Fx]>,
    pub closed: bool,
    pub ghost: [Option<Vec2Fx>; 2],
    pub sided: Sidedness,
}

/// The stored points with every segment longer than `MAX_SEGMENT` subdivided; a closed ring's
/// closing segment is subdivided too, and the result does not repeat its first point.
fn subdivided(points: &[Vec2Fx], closed: bool) -> Vec<Vec2Fx> {
    let mut out = Vec::new();
    let ends = points.len() - usize::from(!closed);
    for (i, &a) in points.iter().enumerate() {
        out.push(a);
        if i < ends {
            let b = points[(i + 1) % points.len()];
            out.extend(geom::subdivide(a, b, MAX_SEGMENT).expect("stored shapes fit the grid"));
        }
    }
    out
}

/// Splits one subdivided ring or polyline into runs of at most `MAX_RUN_SEGMENTS` segments.
/// One-sided runs take the adjacent boundary point as the ghost at each split, and an open
/// polyline's own ghosts at its ends.
fn runs(
    ring: u16,
    points: Vec<Vec2Fx>,
    closed: bool,
    ends: [Option<Vec2Fx>; 2],
    sided: Sidedness,
) -> Vec<BoundaryRun> {
    let count = points.len() - usize::from(!closed);
    if closed && count <= MAX_RUN_SEGMENTS {
        let ghost = [None, None];
        let points = points.into();
        return vec![BoundaryRun {
            ring,
            piece: 0,
            first_segment: 0,
            points,
            closed,
            ghost,
            sided,
        }];
    }
    let at = |i: usize| points[i % points.len()];
    let starts = (0..count).step_by(MAX_RUN_SEGMENTS);
    starts
        .enumerate()
        .map(|(piece, start)| {
            let end = (start + MAX_RUN_SEGMENTS).min(count);
            let before = match start {
                0 if !closed => ends[0],
                0 => Some(at(count - 1)),
                _ => Some(at(start - 1)),
            };
            let after = if end == count && !closed {
                ends[1]
            } else {
                Some(at(end + 1))
            };
            let ghost = if sided == Sidedness::One {
                [before, after]
            } else {
                [None, None]
            };
            BoundaryRun {
                ring,
                piece: piece as u16,
                first_segment: start as u32,
                points: (start..=end).map(at).collect(),
                closed: false,
                ghost,
                sided,
            }
        })
        .collect()
}

impl ShapeLayer {
    /// A shape's collision boundary (fixed rule 15): one run per polyline (one-sided when
    /// `ONE_SIDED`), one closed one-sided run per filled ring facing out of the solid, split
    /// into pieces of at most `MAX_RUN_SEGMENTS` segments. `None` for an unknown shape.
    pub fn boundary(&self, id: ShapeId) -> Option<Vec<BoundaryRun>> {
        let shape = self.get(id)?;
        Some(match &shape.geometry {
            ShapeGeometry::Polyline {
                points,
                closed,
                ghost,
            } => {
                let one = shape.flags.contains(ShapeFlags::ONE_SIDED);
                let sided = if one { Sidedness::One } else { Sidedness::Two };
                runs(0, subdivided(points, *closed), *closed, *ghost, sided)
            }
            ShapeGeometry::Filled { outer, holes } => std::iter::once(outer)
                .chain(holes)
                .enumerate()
                .flat_map(|(ring, points)| {
                    runs(
                        ring as u16,
                        subdivided(points, true),
                        true,
                        [None, None],
                        Sidedness::One,
                    )
                })
                .collect(),
        })
    }
}
