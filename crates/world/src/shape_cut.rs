//! `ShapeLayer::cut` (shapes and maps contract, fixed rule 8): a convex or circle cutter subtracted
//! from filled shapes and clipped out of polylines, keeping IDs, all or nothing.

use crate::coords::{raw_pos, world_pos};
use crate::geometry::{GRID_MAX, GRID_MIN};
use crate::shapes::*;
use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use geom::raw::orient;
use geom::{
    Polygon, clip_polyline, repair_with_report, ring_area2, ring_is_simple, round_div,
    subtract_convex,
};

/// A cutter, relative to the cut position: a convex, counterclockwise ring of at most 64 points,
/// or a circle of 8 to 64 sides. Either is at most `MAX_SHAPE_EXTENT` across.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cutter {
    Convex(Vec<Vec2Fx>),
    Circle { radius: Fx, sides: u8 },
}

impl Cutter {
    /// The cutter's ring. Circle vertex `k` sits at `k / sides` turns from +X (the angle's bits
    /// rounded by rule 1), each axis `radius` times the cosine or sine rounded once by rule 1.
    fn ring(&self) -> Result<Vec<Vec2Fx>, ShapeError> {
        let bad = ShapeError::InvalidCutter;
        let ring = match self {
            Cutter::Convex(points) => points.clone(),
            Cutter::Circle { radius, sides } => {
                if !(8..=64).contains(sides) || radius.raw() <= 0 {
                    return Err(bad);
                }
                let scale = |t: Fx| -> Result<Fx, ShapeError> {
                    let value = round_div(i128::from(radius.raw()) * i128::from(t.raw()), 1 << 16);
                    Ok(Fx(value
                        .ok()
                        .and_then(|v| i32::try_from(v).ok())
                        .ok_or(bad)?))
                };
                let mut ring = Vec::new();
                for k in 0..i128::from(*sides) {
                    let bits = round_div(k << 32, i128::from(*sides)).map_err(|_| bad)?;
                    let (sin, cos) = Angle(bits as u32).sin_cos();
                    ring.push(Vec2Fx::new(scale(cos)?, scale(sin)?));
                }
                ring
            }
        };
        let n = ring.len();
        let turns = (0..n).all(|i| orient(ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]) > 0);
        let span = |f: fn(&Vec2Fx) -> i32| {
            let values = ring.iter().map(|p| i64::from(f(p)));
            values.clone().max().unwrap_or(0) - values.min().unwrap_or(0)
        };
        let extent = i64::from(MAX_SHAPE_EXTENT.raw());
        if !(3..=64).contains(&n) || !turns || !ring_is_simple(&ring) {
            return Err(bad);
        }
        if span(|p| p.x.raw()) > extent || span(|p| p.y.raw()) > extent {
            return Err(bad);
        }
        Ok(ring)
    }
}

/// What a cut does to one target: the piece that keeps its ID, if any, and the others in order.
struct Outcome {
    id: ShapeId,
    keeper: Option<Shape>,
    others: Vec<Shape>,
}

impl ShapeLayer {
    /// Subtracts the cutter at `at` from every filled shape and clips it out of every polyline that
    /// matches `filter` and touches it, in ascending ID (fixed rule 8). An unchanged target keeps
    /// its ID and reports nothing; otherwise the piece holding the target's first vertex keeps the
    /// ID (`Replaced`), or the target is `Removed`, and every other piece is `Added` in the order
    /// of its first vertex. Filled pieces are repaired, a target whose repair would drop a ring
    /// with area is refused (a cut never adds material), and pieces whose outer is under
    /// `min_area_raw` are dropped with their holes;
    /// new polyline ends have no ghosts, and a closed polyline cut once becomes one open polyline
    /// starting where the cut ends. A target that cannot be repaired fails the whole cut with
    /// `CutDegenerate` and changes nothing.
    pub fn cut(
        &mut self,
        cutter: &Cutter,
        at: WorldPos,
        filter: &ShapeFilter,
        min_area_raw: i64,
    ) -> Result<Vec<ShapeChange>, ShapeError> {
        let origin = raw_pos(at);
        let world: Vec<[i64; 2]> = cutter
            .ring()?
            .iter()
            .map(|p| {
                [
                    origin[0] + i64::from(p.x.raw()),
                    origin[1] + i64::from(p.y.raw()),
                ]
            })
            .collect();
        if world
            .iter()
            .flatten()
            .any(|v| !(GRID_MIN..=GRID_MAX).contains(v))
        {
            return Err(ShapeError::OutOfRange);
        }
        let min = [0, 1].map(|k| world.iter().map(|p| p[k]).min().unwrap_or(0));
        let max = [0, 1].map(|k| world.iter().map(|p| p[k]).max().unwrap_or(0));
        let mut plan = Vec::new();
        for (id, shape) in self.candidates(min, max) {
            if filter.matches(shape) {
                plan.extend(cut_one(id, shape, &world, min_area_raw)?);
            }
        }
        let mut next = self.clone();
        let mut changes = Vec::new();
        for outcome in plan {
            changes.push(match outcome.keeper {
                Some(keeper) => next.replace(outcome.id, keeper)?,
                None => next.remove(outcome.id)?,
            });
            for piece in outcome.others {
                changes.push(next.insert(piece)?.1);
            }
        }
        *self = next;
        Ok(changes)
    }
}

/// One target's outcome, or `None` when the cut leaves it unchanged.
fn cut_one(
    id: ShapeId,
    shape: &Shape,
    world: &[[i64; 2]],
    min_area_raw: i64,
) -> Result<Option<Outcome>, ShapeError> {
    let degenerate = ShapeError::CutDegenerate(id);
    let anchor = raw_pos(shape.anchor);
    let local = |p: &[i64; 2]| -> Result<Vec2Fx, ShapeError> {
        let axis = |k: usize| i32::try_from(p[k] - anchor[k]).map_err(|_| degenerate);
        Ok(Vec2Fx::new(Fx(axis(0)?), Fx(axis(1)?)))
    };
    let cutter = world.iter().map(local).collect::<Result<Vec<_>, _>>()?;
    let to_world = |ring: &[Vec2Fx]| -> Vec<WorldPos> {
        let at = |p: &Vec2Fx| {
            world_pos([
                anchor[0] + i64::from(p.x.raw()),
                anchor[1] + i64::from(p.y.raw()),
            ])
        };
        ring.iter().map(at).collect()
    };
    let build = |geometry| {
        Shape::from_world(shape.class, shape.flags, shape.data, geometry).map_err(|_| degenerate)
    };
    let (first, mut pieces) = match &shape.geometry {
        ShapeGeometry::Filled { outer, holes } => {
            let target = Polygon {
                outer: outer.to_vec(),
                holes: holes.iter().map(|hole| hole.to_vec()).collect(),
            };
            let original: Vec<Vec<Vec2Fx>> = std::iter::once(&target.outer)
                .chain(&target.holes)
                .cloned()
                .collect();
            let rings = subtract_convex(&target, &cutter).map_err(|_| degenerate)?;
            if rings == original {
                return Ok(None);
            }
            // Repair keeps every ring of any area; dropping one with area (a hole whose first
            // vertex the cut put on the outer) would add material, so the cut is refused.
            let (repaired, report) = repair_with_report(rings, 0).map_err(|_| degenerate)?;
            if report.dropped_area2 != 0 {
                return Err(degenerate);
            }
            if repaired == [target.clone()] {
                return Ok(None);
            }
            let min_area2 = 2 * i128::from(min_area_raw);
            let big = |polygon: &Polygon| ring_area2(&polygon.outer) >= min_area2;
            let mut pieces = Vec::new();
            for polygon in repaired.into_iter().filter(big) {
                let holes = polygon.holes.iter().map(|hole| to_world(hole)).collect();
                pieces.push(build(WorldGeometry::Filled {
                    outer: to_world(&polygon.outer),
                    holes,
                })?);
            }
            (outer[0], pieces)
        }
        ShapeGeometry::Polyline {
            points,
            closed,
            ghost,
        } => {
            let mut line = points.to_vec();
            if *closed {
                line.push(points[0]);
            }
            let mut parts = clip_polyline(&line, &cutter).map_err(|_| degenerate)?;
            if parts == [line.clone()] {
                return Ok(None);
            }
            let wraps = parts.len() >= 2
                && parts[0][0] == points[0]
                && parts[parts.len() - 1].last() == Some(&points[0]);
            if *closed && wraps {
                let head = parts.remove(0);
                parts.last_mut().ok_or(degenerate)?.extend(&head[1..]);
            }
            let last = parts.len().saturating_sub(1);
            let mut pieces = Vec::new();
            for (index, part) in parts.iter().enumerate() {
                let head = !*closed && index == 0 && part.first() == points.first();
                let tail = !*closed && index == last && part.last() == points.last();
                let ghost = [ghost[0].filter(|_| head), ghost[1].filter(|_| tail)]
                    .map(|g| g.map(|g| to_world(&[g])[0]));
                pieces.push(build(WorldGeometry::Polyline {
                    points: to_world(part),
                    closed: false,
                    ghost,
                })?);
            }
            (points[0], pieces)
        }
    };
    let first = [
        anchor[0] + i64::from(first.x.raw()),
        anchor[1] + i64::from(first.y.raw()),
    ];
    let holds = |piece: &Shape| match &piece.geometry {
        ShapeGeometry::Filled { .. } => piece.contains(first),
        ShapeGeometry::Polyline { points, .. } => {
            let base = raw_pos(piece.anchor);
            points.iter().any(|p| {
                [
                    base[0] + i64::from(p.x.raw()),
                    base[1] + i64::from(p.y.raw()),
                ] == first
            })
        }
    };
    let start = |piece: &Shape| {
        let base = raw_pos(piece.anchor);
        let p = match &piece.geometry {
            ShapeGeometry::Filled { outer, .. } => outer[0],
            ShapeGeometry::Polyline { points, .. } => points[0],
        };
        (
            base[0] + i64::from(p.x.raw()),
            base[1] + i64::from(p.y.raw()),
        )
    };
    pieces.sort_by_key(start);
    let keeper = pieces
        .iter()
        .position(holds)
        .map(|index| pieces.remove(index));
    Ok(Some(Outcome {
        id,
        keeper,
        others: pieces,
    }))
}
