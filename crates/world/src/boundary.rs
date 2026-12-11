//! A shape's collision boundary (shapes and maps contract, fixed rules 2 and 15): shared-edge
//! stitching, canonical subdivision and chain-length splits.

use std::collections::BTreeSet;
use std::sync::Arc;

use fixed::Vec2Fx;
use geom::Sidedness;

use crate::coords::raw_pos;
use crate::shapes::*;

type Raw = [i64; 2];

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

/// The directed stored edges, in world raw units, of every filled shape with the same class and
/// flags whose bounds touch the shape being built: enough to judge sharing and continuations at
/// any vertex of that shape.
struct Seams {
    edges: BTreeSet<(Raw, Raw)>,
    reversed: BTreeSet<(Raw, Raw)>,
}

fn world_ring(anchor: Raw, ring: &[Vec2Fx]) -> Vec<Raw> {
    let at = |p: &Vec2Fx| {
        [
            anchor[0] + i64::from(p.x.raw()),
            anchor[1] + i64::from(p.y.raw()),
        ]
    };
    ring.iter().map(at).collect()
}

impl Seams {
    fn around(layer: &ShapeLayer, shape: &Shape) -> Seams {
        let (mut edges, mut reversed) = (BTreeSet::new(), BTreeSet::new());
        let bounds = shape.bounds();
        for (_, other) in layer.iter() {
            let ShapeGeometry::Filled { outer, holes } = &other.geometry else {
                continue;
            };
            let near = other.bounds();
            let touch =
                (0..2).all(|i| near.min[i] <= bounds.max[i] && bounds.min[i] <= near.max[i]);
            if (other.class, other.flags) != (shape.class, shape.flags) || !touch {
                continue;
            }
            for ring in std::iter::once(outer).chain(holes) {
                let points = world_ring(raw_pos(other.anchor), ring);
                for (i, &a) in points.iter().enumerate() {
                    let b = points[(i + 1) % points.len()];
                    edges.insert((a, b));
                    reversed.insert((b, a));
                }
            }
        }
        Seams { edges, reversed }
    }

    /// An edge is kept unless another shape holds its exact reverse.
    fn kept(&self, a: Raw, b: Raw) -> bool {
        !self.edges.contains(&(b, a))
    }

    /// The single kept edge leaving (`out`) or entering `v`, as its far end.
    fn single(&self, v: Raw, out: bool) -> Option<Raw> {
        let set = if out { &self.edges } else { &self.reversed };
        let range = set.range((v, [i64::MIN; 2])..=(v, [i64::MAX; 2]));
        let mut kept = range.filter(|&&(_, w)| {
            if out {
                self.kept(v, w)
            } else {
                self.kept(w, v)
            }
        });
        match (kept.next(), kept.next()) {
            (Some(&(_, w)), None) => Some(w),
            _ => None,
        }
    }

    /// The ghost at a run end on vertex `v` (anchor-relative to `anchor`): the adjacent
    /// subdivided point along the one kept edge continuing the stitched outline, if exactly one.
    fn ghost(&self, anchor: Raw, v: Vec2Fx, out: bool) -> Option<Vec2Fx> {
        let rel = |p: Raw| {
            Vec2Fx::new(
                fixed::Fx((p[0] - anchor[0]) as i32),
                fixed::Fx((p[1] - anchor[1]) as i32),
            )
        };
        let at = world_ring(anchor, &[v])[0];
        let far = rel(self.single(at, out)?);
        let (a, b) = if out { (v, far) } else { (far, v) };
        let inner = geom::subdivide(a, b, MAX_SEGMENT).expect("stored shapes fit the grid");
        Some(
            if out { inner.first() } else { inner.last() }
                .copied()
                .unwrap_or(far),
        )
    }
}

/// One filled ring after stitching: maximal runs of kept segments, split at vertex 0 and by
/// length, with ghosts from the neighbor segment or, at a dropped edge, the stitched outline.
fn stitched(ring: u16, stored: &[Vec2Fx], anchor: Raw, seams: &Seams) -> Vec<BoundaryRun> {
    let world = world_ring(anchor, stored);
    let kept_edges: Vec<bool> = (0..stored.len())
        .map(|i| seams.kept(world[i], world[(i + 1) % world.len()]))
        .collect();
    if kept_edges.iter().all(|&k| k) {
        return runs(
            ring,
            subdivided(stored, true),
            true,
            [None, None],
            Sidedness::One,
        );
    }
    let (mut points, mut kept) = (Vec::new(), Vec::new());
    for (i, &a) in stored.iter().enumerate() {
        let inner = geom::subdivide(a, stored[(i + 1) % stored.len()], MAX_SEGMENT)
            .expect("stored shapes fit the grid");
        kept.extend(std::iter::repeat_n(kept_edges[i], inner.len() + 1));
        points.push(a);
        points.extend(inner);
    }
    let count = points.len();
    let at = |i: usize| points[i % count];
    let mut out = Vec::new();
    let mut start = 0;
    while start < count {
        if !kept[start] {
            start += 1;
            continue;
        }
        let mut end = start;
        while end < count && kept[end] && end - start < MAX_RUN_SEGMENTS {
            end += 1;
        }
        let before = if kept[(start + count - 1) % count] {
            Some(at(start + count - 1))
        } else {
            seams.ghost(anchor, at(start), false)
        };
        let after = if kept[end % count] {
            Some(at(end + 1))
        } else {
            seams.ghost(anchor, at(end), true)
        };
        let piece = out.len() as u16;
        let run_points = (start..=end).map(at).collect();
        out.push(BoundaryRun {
            ring,
            piece,
            first_segment: start as u32,
            points: run_points,
            closed: false,
            ghost: [before, after],
            sided: Sidedness::One,
        });
        start = end;
    }
    out
}

impl ShapeLayer {
    /// A shape's collision boundary (fixed rule 15): one run per polyline (one-sided when
    /// `ONE_SIDED`); for a filled shape, one-sided runs facing out of the solid with every edge
    /// another same-class, same-flag filled shape holds reversed dropped, split at vertex 0 and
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
            ShapeGeometry::Filled { outer, holes } => {
                let seams = Seams::around(self, shape);
                let anchor = raw_pos(shape.anchor);
                let rings = std::iter::once(outer).chain(holes).enumerate();
                rings
                    .flat_map(|(ring, points)| stitched(ring as u16, points, anchor, &seams))
                    .collect()
            }
        })
    }
}
