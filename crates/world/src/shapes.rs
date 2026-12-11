//! The vector shape layer beside tile maps (shapes and maps contract): shape types, flags,
//! limits and errors, validation and the canonical stored form (fixed rule 2).

use crate::coords::{raw_pos, world_pos};
use crate::geometry::{GRID_MAX, GRID_MIN, WorldAabb};
use fixed::{Fx, Vec2Fx, WorldPos};
use geom::raw::{orient, segments_meet};
use geom::{RingSide, point_in_ring, ring_area2, ring_is_simple};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub use crate::boundary::*;
pub use crate::shape_cut::Cutter;
pub use crate::shape_draw::{ShapeStyle, draw_shapes};
pub use crate::shape_layer::*;

/// A shape's ID in its layer. 0 is never valid, and IDs are never reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ShapeId(pub u32);

/// A game-defined class: road, water, building.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ShapeClass(pub u16);

/// An inclusive class range.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ClassRange {
    pub min: u16,
    pub max: u16,
}

impl ClassRange {
    pub const ALL: Self = Self {
        min: 0,
        max: u16::MAX,
    };

    pub fn contains(self, class: ShapeClass) -> bool {
        (self.min..=self.max).contains(&class.0)
    }
}

/// Engine flags in bits 0..8; bits 8..16 are the game's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ShapeFlags(pub u16);

impl ShapeFlags {
    pub const SOLID: Self = Self(1);
    pub const OPAQUE: Self = Self(1 << 1);
    pub const ONE_SIDED: Self = Self(1 << 2);
    pub const NAV_BLOCK: Self = Self(1 << 3);
    pub const NAV_AREA: Self = Self(1 << 4);
    pub const GAME_SHIFT: u32 = 8;

    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// Which shapes a query sees: every `require` flag set, no `exclude` flag set, and a class in
/// `classes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShapeFilter {
    pub require: ShapeFlags,
    pub exclude: ShapeFlags,
    pub classes: ClassRange,
}

impl ShapeFilter {
    pub const ALL: Self = Self {
        require: ShapeFlags(0),
        exclude: ShapeFlags(0),
        classes: ClassRange::ALL,
    };

    pub fn matches(&self, shape: &Shape) -> bool {
        shape.flags.contains(self.require)
            && shape.flags.0 & self.exclude.0 == 0
            && self.classes.contains(shape.class)
    }
}

/// A layer ray or cast hit (rule 4): the fraction of the displacement, quantized toward the
/// start, the shape, the ring (0 for a polyline or outer ring, `1 + hole` for a hole) and the
/// segment index within the ring after subdivision. A start inside a filled shape hits it at
/// time zero with no normal, ring 0 and segment 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShapeHit {
    pub toi: Fx,
    pub shape: ShapeId,
    pub ring: u16,
    pub segment: u32,
    pub normal: Option<Vec2Fx>,
}

/// Stored geometry, relative to the shape's anchor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShapeGeometry {
    Polyline {
        points: Arc<[Vec2Fx]>,
        closed: bool,
        ghost: [Option<Vec2Fx>; 2],
    },
    Filled {
        outer: Arc<[Vec2Fx]>,
        holes: Vec<Arc<[Vec2Fx]>>,
    },
}

/// One shape in canonical form (fixed rule 2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shape {
    pub class: ShapeClass,
    pub flags: ShapeFlags,
    pub data: u32,
    pub anchor: WorldPos,
    pub geometry: ShapeGeometry,
}

/// Authored geometry in world positions, before canonicalization.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorldGeometry {
    Polyline {
        points: Vec<WorldPos>,
        closed: bool,
        ghost: [Option<WorldPos>; 2],
    },
    Filled {
        outer: Vec<WorldPos>,
        holes: Vec<Vec<WorldPos>>,
    },
}

/// The largest extent of one shape on each axis: 4096 units.
pub const MAX_SHAPE_EXTENT: Fx = Fx(4096 << 16);
/// The longest boundary segment after subdivision (rule 2): 128 units.
pub const MAX_SEGMENT: Fx = Fx(128 << 16);
/// The largest side of a `region` query: 4096 units.
pub const MAX_REGION_SIDE: Fx = Fx(4096 << 16);
/// The longest displacement of a layer ray or shape cast: 1024 units.
pub const MAX_SHAPE_QUERY: Fx = Fx(1024 << 16);
/// The most shapes one `region` query may match.
pub const MAX_REGION_RESULTS: usize = 65_536;
pub const MAX_RING_POINTS: usize = 4096;
pub const MAX_HOLES: usize = 256;

/// Why a shape or layer operation was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeError {
    TooFewPoints,
    TooManyPoints,
    TooManyHoles,
    ZeroLengthSegment,
    ExtentTooLarge,
    Collinear,
    /// Valid geometry that is not in canonical form (fixed rule 2): a ring wound the wrong way, a
    /// closed ring not starting at its smallest vertex, or holes out of order.
    NotCanonical,
    NotSimple,
    HoleOutside,
    HolesTouch,
    GhostNotAllowed,
    FlagsNeedFilled,
    InvalidId,
    DuplicateId(ShapeId),
    UnknownShape(ShapeId),
    IdSpaceFull,
    TooManyShapes,
    QueryLimit,
    OutOfRange,
    CutDegenerate(ShapeId),
    InvalidCutter,
    BaseMismatch,
    InvalidDiff,
}

impl std::fmt::Display for ShapeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(self, f)
    }
}

impl std::error::Error for ShapeError {}

fn key(v: Vec2Fx) -> (i32, i32) {
    (v.x.raw(), v.y.raw())
}

/// The rotation of a closed ring that starts at its smallest `(x, y)` vertex.
fn rotated(ring: &[Vec2Fx]) -> Vec<Vec2Fx> {
    let start = (0..ring.len()).min_by_key(|&i| key(ring[i])).unwrap_or(0);
    ring[start..]
        .iter()
        .chain(&ring[..start])
        .copied()
        .collect()
}

impl Shape {
    /// Builds the canonical shape: anchored at the bounds' minimum corner (ghosts included), outer
    /// ring counterclockwise and holes clockwise, closed rings starting at their smallest vertex,
    /// holes sorted, then validated. Nothing is subdivided or simplified.
    pub fn from_world(
        class: ShapeClass,
        flags: ShapeFlags,
        data: u32,
        geometry: WorldGeometry,
    ) -> Result<Shape, ShapeError> {
        let all: Vec<WorldPos> = match &geometry {
            WorldGeometry::Polyline { points, ghost, .. } => points
                .iter()
                .chain(ghost.iter().flatten())
                .copied()
                .collect(),
            WorldGeometry::Filled { outer, holes } => outer
                .iter()
                .chain(holes.iter().flatten())
                .copied()
                .collect(),
        };
        let raw: Vec<[i64; 2]> = all.into_iter().map(raw_pos).collect();
        if raw
            .iter()
            .flatten()
            .any(|v| !(GRID_MIN..=GRID_MAX).contains(v))
        {
            return Err(ShapeError::OutOfRange);
        }
        let min = [0, 1].map(|axis| raw.iter().map(|p| p[axis]).min().unwrap_or(0));
        let local = |pos: &WorldPos| -> Result<Vec2Fx, ShapeError> {
            let [x, y] = [0, 1].map(|axis| raw_pos(*pos)[axis] - min[axis]);
            if x.max(y) > i64::from(MAX_SHAPE_EXTENT.raw()) {
                return Err(ShapeError::ExtentTooLarge);
            }
            Ok(Vec2Fx::new(Fx(x as i32), Fx(y as i32)))
        };
        let ring = |points: &[WorldPos]| points.iter().map(local).collect::<Result<Vec<_>, _>>();
        let geometry = match geometry {
            WorldGeometry::Polyline {
                points,
                closed,
                ghost,
            } => {
                let mut points = ring(&points)?;
                if closed {
                    points = rotated(&points);
                }
                let ghost = [
                    ghost[0].as_ref().map(local).transpose()?,
                    ghost[1].as_ref().map(local).transpose()?,
                ];
                ShapeGeometry::Polyline {
                    points: points.into(),
                    closed,
                    ghost,
                }
            }
            WorldGeometry::Filled { outer, holes } => {
                let orient_ring =
                    |points: &[WorldPos], ccw: bool| -> Result<Arc<[Vec2Fx]>, ShapeError> {
                        let mut points = ring(points)?;
                        if (ring_area2(&points) > 0) != ccw {
                            points.reverse();
                        }
                        Ok(rotated(&points).into())
                    };
                let mut holes = holes
                    .iter()
                    .map(|hole| orient_ring(hole, false))
                    .collect::<Result<Vec<_>, _>>()?;
                holes.sort_by_key(|hole| hole.first().copied().map(key));
                ShapeGeometry::Filled {
                    outer: orient_ring(&outer, true)?,
                    holes,
                }
            }
        };
        let shape = Shape {
            class,
            flags,
            data,
            anchor: world_pos(min),
            geometry,
        };
        shape.validate()?;
        Ok(shape)
    }

    /// Checks every rule of the canonical form (fixed rule 2).
    pub fn validate(&self) -> Result<(), ShapeError> {
        let nav = ShapeFlags::NAV_AREA.union(ShapeFlags::NAV_BLOCK);
        match &self.geometry {
            ShapeGeometry::Polyline {
                points,
                closed,
                ghost,
            } => {
                if self.flags.0 & nav.0 != 0 {
                    return Err(ShapeError::FlagsNeedFilled);
                }
                if ghost.iter().any(Option::is_some)
                    && (*closed || !self.flags.contains(ShapeFlags::ONE_SIDED))
                {
                    return Err(ShapeError::GhostNotAllowed);
                }
                check_points(points, if *closed { 3 } else { 2 }, *closed)?;
                let ends = [(ghost[0], points[0]), (ghost[1], points[points.len() - 1])];
                if ends.iter().any(|&(g, end)| g == Some(end)) {
                    return Err(ShapeError::ZeroLengthSegment);
                }
                if *closed && **points != *rotated(points) {
                    return Err(ShapeError::NotCanonical);
                }
            }
            ShapeGeometry::Filled { outer, holes } => {
                if holes.len() > MAX_HOLES {
                    return Err(ShapeError::TooManyHoles);
                }
                for (index, ring) in std::iter::once(outer).chain(holes).enumerate() {
                    check_points(ring, 3, true)?;
                    if !ring_is_simple(ring) {
                        return Err(ShapeError::NotSimple);
                    }
                    if (ring_area2(ring) > 0) != (index == 0) || **ring != *rotated(ring) {
                        return Err(ShapeError::NotCanonical);
                    }
                }
                if holes
                    .windows(2)
                    .any(|pair| key(pair[0][0]) >= key(pair[1][0]))
                {
                    return Err(ShapeError::NotCanonical);
                }
                check_holes(outer, holes)?;
            }
        }
        self.check_anchor()
    }

    /// 1 for a polyline, 1 + holes for a filled shape.
    pub fn rings(&self) -> u16 {
        match &self.geometry {
            ShapeGeometry::Polyline { .. } => 1,
            ShapeGeometry::Filled { holes, .. } => 1 + holes.len() as u16,
        }
    }

    /// The closed bounds of every stored point, ghosts included. A flat shape has zero height or
    /// width.
    pub fn bounds(&self) -> WorldAabb {
        let max = self.points().fold([0, 0], |max: [i64; 2], p| {
            [
                max[0].max(i64::from(p.x.raw())),
                max[1].max(i64::from(p.y.raw())),
            ]
        });
        let min = raw_pos(self.anchor);
        WorldAabb {
            min,
            max: [min[0] + max[0], min[1] + max[1]],
        }
    }

    /// Whether a filled shape holds the raw point, its boundary and its holes' boundaries
    /// included. Polylines hold nothing.
    pub(crate) fn contains(&self, raw: [i64; 2]) -> bool {
        self.side(raw) != RingSide::Outside
    }

    /// Where a raw point lies against a filled shape's area, holes cut out; polylines have no
    /// inside.
    pub(crate) fn side(&self, raw: [i64; 2]) -> RingSide {
        let bounds = self.bounds();
        let within = (0..2).all(|k| (bounds.min[k]..=bounds.max[k]).contains(&raw[k]));
        let ShapeGeometry::Filled { outer, holes } = &self.geometry else {
            return RingSide::Outside;
        };
        let p = Vec2Fx::new(
            Fx((raw[0] - bounds.min[0]) as i32),
            Fx((raw[1] - bounds.min[1]) as i32),
        );
        if !within || point_in_ring(outer, p) == RingSide::Outside {
            return RingSide::Outside;
        }
        let mut side = point_in_ring(outer, p);
        for hole in holes {
            match point_in_ring(hole, p) {
                RingSide::Inside => return RingSide::Outside,
                RingSide::Boundary => side = RingSide::Boundary,
                RingSide::Outside => (),
            }
        }
        side
    }

    /// Whether the shape's geometry (a filled shape's area, a polyline's segments) meets the
    /// closed raw box. Only the box's part inside the shape's bounds matters, which keeps every
    /// coordinate anchor-relative and small.
    pub(crate) fn touches(&self, min: [i64; 2], max: [i64; 2]) -> bool {
        let bounds = self.bounds();
        let low = [0, 1].map(|k| min[k].max(bounds.min[k]) - bounds.min[k]);
        let high = [0, 1].map(|k| max[k].min(bounds.max[k]) - bounds.min[k]);
        if low[0] > high[0] || low[1] > high[1] {
            return false;
        }
        let at = |x: i64, y: i64| Vec2Fx::new(Fx(x as i32), Fx(y as i32));
        let corners = [
            at(low[0], low[1]),
            at(high[0], low[1]),
            at(high[0], high[1]),
            at(low[0], high[1]),
        ];
        let inside = |p: Vec2Fx| {
            (low[0]..=high[0]).contains(&i64::from(p.x.raw()))
                && (low[1]..=high[1]).contains(&i64::from(p.y.raw()))
        };
        let meets = |a: Vec2Fx, b: Vec2Fx| {
            inside(a) || (0..4).any(|i| segments_meet(a, b, corners[i], corners[(i + 1) % 4]))
        };
        let cyclic =
            |ring: &[Vec2Fx]| (0..ring.len()).any(|i| meets(ring[i], ring[(i + 1) % ring.len()]));
        match &self.geometry {
            ShapeGeometry::Polyline { points, closed, .. } => {
                points.windows(2).any(|pair| meets(pair[0], pair[1]))
                    || (*closed && cyclic(points))
                    || points.last().is_some_and(|&p| inside(p))
            }
            ShapeGeometry::Filled { outer, holes } => {
                cyclic(outer)
                    || holes.iter().any(|hole| cyclic(hole))
                    || self.contains([low[0] + bounds.min[0], low[1] + bounds.min[1]])
            }
        }
    }

    fn points(&self) -> Box<dyn Iterator<Item = Vec2Fx> + '_> {
        match &self.geometry {
            ShapeGeometry::Polyline { points, ghost, .. } => Box::new(
                points
                    .iter()
                    .copied()
                    .chain(ghost.iter().flatten().copied()),
            ),
            ShapeGeometry::Filled { outer, holes } => Box::new(
                outer
                    .iter()
                    .chain(holes.iter().flat_map(|h| h.iter()))
                    .copied(),
            ),
        }
    }

    /// The anchor is rebased and is the bounds' minimum corner, within the grid and the extent.
    fn check_anchor(&self) -> Result<(), ShapeError> {
        let extent = i64::from(MAX_SHAPE_EXTENT.raw());
        let mut low = [i64::MAX; 2];
        for p in self.points() {
            let [x, y] = [i64::from(p.x.raw()), i64::from(p.y.raw())];
            if x.min(y) < 0 || x.max(y) > extent {
                return Err(ShapeError::ExtentTooLarge);
            }
            low = [low[0].min(x), low[1].min(y)];
        }
        let bounds = self.bounds();
        let inside = bounds
            .min
            .iter()
            .chain(&bounds.max)
            .all(|v| (GRID_MIN..=GRID_MAX).contains(v));
        if low != [0, 0] || self.anchor != self.anchor.rebase() || !inside {
            return Err(ShapeError::OutOfRange);
        }
        Ok(())
    }
}

/// Point counts, zero-length segments and collinear consecutive vertices, wrapping when closed.
fn check_points(points: &[Vec2Fx], fewest: usize, closed: bool) -> Result<(), ShapeError> {
    let n = points.len();
    if n < fewest {
        return Err(ShapeError::TooFewPoints);
    }
    if n > MAX_RING_POINTS {
        return Err(ShapeError::TooManyPoints);
    }
    let segments = if closed { n } else { n - 1 };
    if (0..segments).any(|i| points[i] == points[(i + 1) % n]) {
        return Err(ShapeError::ZeroLengthSegment);
    }
    let corners = if closed { n } else { n - 2 };
    if (0..corners).any(|i| orient(points[i], points[(i + 1) % n], points[(i + 2) % n]) == 0) {
        return Err(ShapeError::Collinear);
    }
    Ok(())
}

/// Holes lie strictly inside the outer ring, outside each other, and no two rings touch.
fn check_holes(outer: &[Vec2Fx], holes: &[Arc<[Vec2Fx]>]) -> Result<(), ShapeError> {
    let edges = |ring: &[Vec2Fx]| {
        let n = ring.len();
        (0..n)
            .map(move |i| (ring[i], ring[(i + 1) % n]))
            .collect::<Vec<_>>()
    };
    let rings: Vec<Vec<_>> = std::iter::once(outer)
        .chain(holes.iter().map(|h| &**h))
        .map(edges)
        .collect();
    for (i, first) in rings.iter().enumerate() {
        for second in &rings[i + 1..] {
            let touch = first
                .iter()
                .any(|&(a, b)| second.iter().any(|&(c, d)| segments_meet(a, b, c, d)));
            if touch {
                return Err(ShapeError::HolesTouch);
            }
        }
    }
    for (i, hole) in holes.iter().enumerate() {
        let nested = holes
            .iter()
            .enumerate()
            .any(|(j, other)| i != j && point_in_ring(other, hole[0]) == RingSide::Inside);
        if point_in_ring(outer, hole[0]) != RingSide::Inside || nested {
            return Err(ShapeError::HoleOutside);
        }
    }
    Ok(())
}
