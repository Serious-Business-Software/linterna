//! The vector shape layer beside tile maps (shapes and maps contract): shape types, flags,
//! limits and errors.

use fixed::{Fx, Vec2Fx, WorldPos};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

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
