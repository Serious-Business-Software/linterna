//! Navigation sources read from a shape layer (shapes and maps contract, rule 16).

use fixed::{CHUNK_SHIFT, Fx, Vec2Fx, WorldPos};
use geom::{RingSide, merge_shared_edges, point_in_ring};
use world::WorldAabb;
use world::shapes::{
    MAX_REGION_SIDE, Shape, ShapeFilter, ShapeFlags, ShapeGeometry, ShapeId, ShapeLayer,
};

use crate::dynamic::NavSource;
use crate::geom::{NavError, Point, polygon_area2, segments_touch};

/// One navigation area's source (`NavSource::from_shapes`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavArea {
    /// The `NAV_AREA` shape.
    pub area: ShapeId,
    /// Its boundary and holes, relative to the origin, with the clearance radius.
    pub source: NavSource,
    /// How many courtyards were filled: floor that blockers ring off entirely, which nothing
    /// outside can reach and which is so left out with the blockers around it.
    pub filled: u32,
    /// How many blockers were dropped for lying wholly inside another blocker or in a filled
    /// courtyard, where they block nothing more (a building part inside its building).
    pub dropped: u32,
}

/// Why a shape layer gives no navigation sources.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavShapeError {
    /// Blockers of `area` that cannot be its holes: `first` alone against the area (straddling
    /// its boundary, enclosing it, or touching or enclosing its holes) when `second` is `None`,
    /// else the pair `first < second` that meet only at a point or overlap without abutting.
    Overlap {
        area: ShapeId,
        first: ShapeId,
        second: Option<ShapeId>,
    },
    /// The area's source failed to build, or a point does not fit Q16.16 relative to the origin.
    Build(ShapeId, NavError),
    /// More than `MAX_REGION_RESULTS` navigation areas touch one `MAX_REGION_SIDE` tile of the
    /// region; query a smaller region.
    TooManyAreas,
    /// More than `MAX_REGION_RESULTS` shapes touch this area's bounds, too many to sort into
    /// blockers.
    TooManyBlockers(ShapeId),
}

fn raw(pos: WorldPos) -> [i64; 2] {
    std::array::from_fn(|k| (i64::from(pos.chunk[k]) << CHUNK_SHIFT) + i64::from(pos.local[k].0))
}

fn pos(raw: [i64; 2]) -> WorldPos {
    let chunk = raw.map(|v| (v >> CHUNK_SHIFT) as i32);
    let local = raw.map(|v| Fx((v & ((1 << CHUNK_SHIFT) - 1)) as i32));
    WorldPos { chunk, local }
}

/// A shape's ring relative to `origin`, or `None` when a point does not fit Q16.16.
fn place(shape: &Shape, ring: &[Vec2Fx], origin: WorldPos) -> Option<Vec<Point>> {
    let (anchor, origin) = (raw(shape.anchor), raw(origin));
    let axis = |k: usize, v: Fx| i32::try_from(anchor[k] - origin[k] + i64::from(v.0)).ok();
    let at = |p: &Vec2Fx| Some(Vec2Fx::new(Fx(axis(0, p.x)?), Fx(axis(1, p.y)?)));
    ring.iter().map(at).collect()
}

fn edges(ring: &[Point]) -> Vec<(Point, Point)> {
    let n = ring.len();
    (0..n).map(|i| (ring[i], ring[(i + 1) % n])).collect()
}

fn rings_touch(a: &[Point], b: &[Point]) -> bool {
    let edges_b = edges(b);
    edges(a)
        .into_iter()
        .any(|(p, q)| edges_b.iter().any(|&(r, t)| segments_touch(p, q, r, t)))
}

fn inside(ring: &[Point], p: Point) -> bool {
    point_in_ring(ring, p) == RingSide::Inside
}

/// Whether a blocker is a hole of the area (`Some(true)`), apart from it (`Some(false)`) or in the
/// way of it (`None`). Rings that do not touch are nested or apart, which one vertex decides.
fn relation(
    outer: &[Point],
    holes: &[Vec<Point>],
    ring: &[Point],
    own: &[Vec<Point>],
) -> Option<bool> {
    if rings_touch(outer, ring) {
        return None;
    }
    if !inside(outer, ring[0]) {
        // Apart, or the area lies in one of the blocker's holes, unless the blocker encloses it.
        let in_hole = |h: &Vec<Point>| !rings_touch(outer, h) && inside(h, outer[0]);
        return (!inside(ring, outer[0]) || own.iter().any(in_hole)).then_some(false);
    }
    for hole in holes {
        if rings_touch(hole, ring) || inside(ring, hole[0]) {
            return None;
        }
        if inside(hole, ring[0]) {
            return Some(false);
        }
    }
    Some(true)
}

impl NavSource {
    /// One source per `NAV_AREA` filled shape touching `region`, ascending by `ShapeId`, in
    /// coordinates relative to `origin` with clearance `radius` (rule 16). Its holes are the area's
    /// own, then every `NAV_BLOCK` or `SOLID` filled shape inside it, blockers that touch merged
    /// into one outline (`geom::merge_shared_edges`). Courtyards a merged outline rings off are
    /// filled and counted; blockers inside another blocker or a courtyard are dropped and counted,
    /// and so are area holes in a courtyard. A blocker's own holes are covered by it. Each source is
    /// built once to check it.
    pub fn from_shapes(
        layer: &ShapeLayer,
        region: WorldAabb,
        origin: WorldPos,
        radius: Fx,
    ) -> Result<Vec<NavArea>, NavShapeError> {
        let filter = ShapeFilter {
            require: ShapeFlags::NAV_AREA,
            ..ShapeFilter::ALL
        };
        // `region` caps a query's side, so a larger region is queried in closed tiles.
        let (min, max, side) = (
            raw(region.min()),
            raw(region.max()),
            i64::from(MAX_REGION_SIDE.0),
        );
        let mut ids = Vec::new();
        let mut x0 = min[0];
        loop {
            let x1 = (x0 + side).min(max[0]);
            let mut y0 = min[1];
            loop {
                let y1 = (y0 + side).min(max[1]);
                // A tile is a part of the valid region with positive sides, so it is always valid.
                if let Ok(tile) = WorldAabb::new(pos([x0, y0]), pos([x1, y1])) {
                    let found = layer.region(tile, &filter);
                    ids.extend(found.map_err(|_| NavShapeError::TooManyAreas)?);
                }
                if y1 == max[1] {
                    break;
                }
                y0 = y1;
            }
            if x1 == max[0] {
                break;
            }
            x0 = x1;
        }
        ids.sort_unstable();
        ids.dedup();
        let area = |id| area_source(layer, id, origin, radius);
        ids.into_iter().map(area).collect()
    }
}

fn area_source(
    layer: &ShapeLayer,
    id: ShapeId,
    origin: WorldPos,
    radius: Fx,
) -> Result<NavArea, NavShapeError> {
    let range = NavShapeError::Build(id, NavError::OutOfRange);
    let area = layer.get(id).ok_or(range)?;
    let ShapeGeometry::Filled { outer, holes } = &area.geometry else {
        return Err(NavShapeError::Build(id, NavError::Degenerate));
    };
    let outer = place(area, outer, origin).ok_or(range)?;
    let mut all: Vec<Vec<Point>> = holes
        .iter()
        .map(|h| place(area, h, origin).ok_or(range))
        .collect::<Result<_, _>>()?;
    let own_holes = all.clone();
    let overlap = |first, second| NavShapeError::Overlap {
        area: id,
        first,
        second,
    };
    let mut offences: Vec<(ShapeId, Option<ShapeId>)> = Vec::new();
    let mut blockers: Vec<(ShapeId, Vec<Point>)> = Vec::new();
    let found = layer
        .region(area.bounds(), &ShapeFilter::ALL)
        .map_err(|_| NavShapeError::TooManyBlockers(id))?;
    for b in found.into_iter().filter(|&b| b != id) {
        let Some(shape) = layer.get(b) else { continue };
        let blocks =
            shape.flags.contains(ShapeFlags::NAV_BLOCK) || shape.flags.contains(ShapeFlags::SOLID);
        let ShapeGeometry::Filled {
            outer: ring,
            holes: own,
        } = &shape.geometry
        else {
            continue;
        };
        if !blocks {
            continue;
        }
        let ring = place(shape, ring, origin).ok_or(range)?;
        let own: Vec<Vec<Point>> = own
            .iter()
            .map(|h| place(shape, h, origin).ok_or(range))
            .collect::<Result<_, _>>()?;
        match relation(&outer, &own_holes, &ring, &own) {
            None => offences.push((b, None)),
            Some(true) => blockers.push((b, ring)),
            Some(false) => {}
        }
    }
    // Blockers whose rings touch form one group, which must merge into one outline: abutting along
    // whole or partial edges merges, touching only at a point does not.
    let n = blockers.len();
    let touch: Vec<Vec<bool>> = (0..n)
        .map(|i| {
            (0..n)
                .map(|j| i != j && rings_touch(&blockers[i].1, &blockers[j].1))
                .collect()
        })
        .collect();
    let mut group: Vec<usize> = (0..n).collect();
    for i in 0..n {
        for j in i + 1..n {
            if touch[i][j] {
                let (gi, gj) = (group[i], group[j]);
                group.iter_mut().filter(|g| **g == gj).for_each(|g| *g = gi);
            }
        }
    }
    // Each group's blocker count, outline and the courtyards it rings off.
    let mut groups: Vec<(u32, Vec<Point>, Vec<Vec<Point>>)> = Vec::new();
    for g in 0..n {
        let members: Vec<usize> = (0..n).filter(|&k| group[k] == g).collect();
        let rings: Vec<Vec<Point>> = members.iter().map(|&k| blockers[k].1.clone()).collect();
        let Some(&first) = members.first() else {
            continue;
        };
        if let Some((ring, yards)) = outline(&rings) {
            groups.push((members.len() as u32, ring, yards));
            continue;
        }
        // Name the lowest touching pair that cannot merge alone, else the group's first two.
        let pairs = members
            .iter()
            .flat_map(|&i| members.iter().map(move |&j| (i, j)));
        let bad = pairs
            .filter(|&(i, j)| i < j && touch[i][j])
            .find(|&(i, j)| outline(&[blockers[i].1.clone(), blockers[j].1.clone()]).is_none());
        let (i, j) = bad.unwrap_or((first, *members.get(1).unwrap_or(&first)));
        offences.push((blockers[i].0, (i != j).then_some(blockers[j].0)));
    }
    // Groups do not touch, but one may lie inside another's outline, in its solid (a building
    // part inside its building) or in a courtyard: it blocks nothing more, so it is dropped and
    // counted. An area hole inside an outline can only be in a courtyard, and is dropped too.
    let covered: Vec<bool> = groups
        .iter()
        .map(|(_, inner, _)| {
            groups
                .iter()
                .any(|(_, ring, _)| ring != inner && inside(ring, inner[0]))
        })
        .collect();
    let dropped = groups
        .iter()
        .zip(&covered)
        .filter(|(_, c)| **c)
        .map(|(g, _)| g.0)
        .sum();
    if let Some(&(first, second)) = offences.iter().min() {
        return Err(overlap(first, second));
    }
    let kept = groups
        .iter()
        .zip(&covered)
        .filter(|(_, c)| !**c)
        .map(|(g, _)| g);
    let kept: Vec<_> = kept.collect();
    all.retain(|hole| !kept.iter().any(|(_, ring, _)| inside(ring, hole[0])));
    let filled = kept.iter().map(|(_, _, yards)| yards.len() as u32).sum();
    all.extend(kept.into_iter().map(|(_, ring, _)| ring.clone()));
    let source = NavSource::new(&outer, &all).with_radius(radius);
    source.build(&[]).map_err(|e| NavShapeError::Build(id, e))?;
    Ok(NavArea {
        area: id,
        source,
        filled,
        dropped,
    })
}

/// The one counterclockwise outline that rings merge into, and the clockwise courtyards inside
/// it; `None` when they merge into anything else (rings that touch only at a point, or overlap).
fn outline(rings: &[Vec<Point>]) -> Option<(Vec<Point>, Vec<Vec<Point>>)> {
    let merged = merge_shared_edges(rings).ok()?;
    let (mut outer, yards): (Vec<_>, Vec<_>) =
        merged.into_iter().partition(|r| polygon_area2(r) > 0);
    (outer.len() == 1).then(|| (outer.remove(0), yards))
}
