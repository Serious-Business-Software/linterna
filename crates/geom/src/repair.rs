//! Repairing rounded rings into valid polygons (shapes and maps contract, fixed rule 8).

use fixed::{Fx, Vec2Fx};

use crate::ring::{on_segment, orient, segments_meet};
use crate::{GeomError, Polygon, RingSide, point_in_ring, ring_area2, ring_is_simple, round_div};

/// The most ring splits one `repair` call may make.
const MAX_SPLITS: usize = 64;

/// Step 1: drops repeated consecutive vertices and collinear vertices (a reversal included)
/// until none remain. `None` when fewer than three vertices are left.
fn clean(mut ring: Vec<Vec2Fx>) -> Option<Vec<Vec2Fx>> {
    let mut i = 0;
    while ring.len() >= 3 && i < ring.len() {
        let n = ring.len();
        let (prev, here, next) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
        if here == next || orient(prev, here, next) == 0 {
            ring.remove(i);
            i = i.saturating_sub(1);
        } else {
            i += 1;
        }
    }
    (ring.len() >= 3).then_some(ring)
}

/// Where two meeting segments meet: a shared or touching endpoint as it is, else the proper
/// crossing rounded by rule 1.
fn meeting(a: Vec2Fx, b: Vec2Fx, c: Vec2Fx, d: Vec2Fx) -> Result<Vec2Fx, GeomError> {
    for (p, from, to) in [(c, a, b), (d, a, b), (a, c, d), (b, c, d)] {
        if on_segment(from, to, p) {
            return Ok(p);
        }
    }
    let wide = |v: Vec2Fx| [i128::from(v.x.raw()), i128::from(v.y.raw())];
    let ([ax, ay], [bx, by], [cx, cy], [dx, dy]) = (wide(a), wide(b), wide(c), wide(d));
    let (e, f) = ([bx - ax, by - ay], [dx - cx, dy - cy]);
    let mut den = e[0] * f[1] - e[1] * f[0];
    let mut num = (cx - ax) * f[1] - (cy - ay) * f[0];
    if den < 0 {
        (den, num) = (-den, -num);
    }
    let axis = |start: i128, step: i128| -> Result<Fx, GeomError> {
        let value = round_div(start * den + step * num, den)?;
        Ok(Fx(i32::try_from(value).map_err(|_| GeomError::OutOfRange)?))
    };
    Ok(Vec2Fx::new(axis(ax, e[0])?, axis(ay, e[1])?))
}

/// Step 2 for one ring: the first pair `(i, j)` of non-adjacent segments that cross or touch.
fn first_meeting(ring: &[Vec2Fx]) -> Option<(usize, usize)> {
    let n = ring.len();
    let segment = |i: usize| (ring[i], ring[(i + 1) % n]);
    (0..n).find_map(|i| {
        let (a, b) = segment(i);
        (i + 2..n)
            .filter(|&j| !(i == 0 && j == n - 1))
            .find(|&j| {
                let (c, d) = segment(j);
                segments_meet(a, b, c, d)
            })
            .map(|j| (i, j))
    })
}

/// Rotates a ring to start at its smallest `(x, y)` vertex.
fn canonical(mut ring: Vec<Vec2Fx>) -> Vec<Vec2Fx> {
    let key = |p: &Vec2Fx| (p.x.raw(), p.y.raw());
    let first = (0..ring.len()).min_by_key(|&i| key(&ring[i])).unwrap_or(0);
    ring.rotate_left(first);
    ring
}

fn rings_meet(first: &[Vec2Fx], second: &[Vec2Fx]) -> bool {
    let (n, m) = (first.len(), second.len());
    (0..n).any(|i| {
        let (a, b) = (first[i], first[(i + 1) % n]);
        (0..m).any(|j| segments_meet(a, b, second[j], second[(j + 1) % m]))
    })
}

// Index outer intervals along the more spread-out axis. Prefix maxima
// let a query skip every earlier interval that ends before its point.
struct OwnerIndex {
    axis: usize,
    spans: Vec<(Fx, Fx, usize)>,
}

impl OwnerIndex {
    fn new(polygons: &[Polygon]) -> Self {
        let mut lo = [i32::MAX; 2];
        let mut hi = [i32::MIN; 2];
        for polygon in polygons {
            let p = polygon.outer[0];
            for (k, v) in [p.x.raw(), p.y.raw()].into_iter().enumerate() {
                lo[k] = lo[k].min(v);
                hi[k] = hi[k].max(v);
            }
        }
        let axis = usize::from(hi[1].abs_diff(lo[1]) > hi[0].abs_diff(lo[0]));
        let mut spans: Vec<_> = polygons
            .iter()
            .enumerate()
            .map(|(id, poly)| {
                let mut values = poly.outer.iter().map(|v| [v.x, v.y][axis]);
                let first = values.next().expect("cleaned outer");
                let (min, max) = values.fold((first, first), |(a, b), v| (a.min(v), b.max(v)));
                (min, max, id)
            })
            .collect();
        spans.sort_unstable_by_key(|span| span.0);
        for i in 1..spans.len() {
            spans[i].1 = spans[i].1.max(spans[i - 1].1);
        }
        Self { axis, spans }
    }

    fn candidates(&self, point: Vec2Fx) -> impl Iterator<Item = usize> + '_ {
        let value = [point.x, point.y][self.axis];
        let start = self.spans.partition_point(|s| s.1 < value);
        let end = self.spans.partition_point(|s| s.0 <= value);
        self.spans[start..end].iter().map(|s| s.2)
    }
}

/// Turns rounded rings into valid polygons (rule 8): (1) drop repeated and collinear vertices;
/// (2) split each ring at the first pair of crossing or touching non-adjacent segments, in (ring,
/// segment, segment) order, and return to (1), at most 64 splits in all (`Degenerate` past
/// that); (3) counterclockwise rings are outers and clockwise ones holes, rings whose absolute
/// doubled area is below `min_area2` are dropped, and each hole goes to the smallest outer that
/// strictly contains its first vertex (a hole no outer contains is dropped); (4) every ring
/// starts at its smallest `(x, y)` vertex, holes are sorted by it, polygons are ordered by their
/// outer's, and each must be valid (simple rings, holes strictly inside, nothing touching), else
/// `Degenerate`.
pub fn repair(rings: Vec<Vec<Vec2Fx>>, min_area2: i128) -> Result<Vec<Polygon>, GeomError> {
    repair_with_report(rings, min_area2).map(|(polygons, _)| polygons)
}

/// What `repair` dropped: rings that cleaned away to fewer than three vertices, slivers under
/// `min_area2`, and holes no outer contains, with the sum of their absolute doubled areas as
/// they were when dropped (a ring that cleaned away counts none).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RepairReport {
    pub dropped_rings: u32,
    pub dropped_area2: i128,
}

/// `repair`, also reporting what it dropped, so an importer can count it.
pub fn repair_with_report(
    rings: Vec<Vec<Vec2Fx>>,
    min_area2: i128,
) -> Result<(Vec<Polygon>, RepairReport), GeomError> {
    let mut report = RepairReport::default();
    let mut lose = |ring: Option<&Vec<Vec2Fx>>| {
        report.dropped_rings += 1;
        report.dropped_area2 += ring.map_or(0, |ring| ring_area2(ring).abs());
    };
    let mut kept = |ring: Vec<Vec2Fx>| {
        let cleaned = clean(ring);
        if cleaned.is_none() {
            lose(None);
        }
        cleaned
    };
    let mut pending: Vec<Vec<Vec2Fx>> = rings.into_iter().filter_map(&mut kept).collect();
    let mut done = Vec::new();
    let mut splits = 0;
    // Keep the next ring at the end so processing takes ownership
    // without cloning the vertices or shifting all remaining rings.
    pending.reverse();
    while let Some(ring) = pending.pop() {
        let Some((i, j)) = first_meeting(&ring) else {
            done.push(ring);
            continue;
        };
        splits += 1;
        if splits > MAX_SPLITS {
            return Err(GeomError::Degenerate);
        }
        let n = ring.len();
        let at = meeting(ring[i], ring[(i + 1) % n], ring[j], ring[(j + 1) % n])?;
        let first: Vec<Vec2Fx> = std::iter::once(at)
            .chain(ring[i + 1..=j].iter().copied())
            .collect();
        let second = std::iter::once(at)
            .chain(ring[j + 1..].iter().chain(&ring[..=i]).copied())
            .collect();
        // Clean in input order and process both parts before later rings.
        let parts = [first, second].map(&mut kept);
        pending.extend(parts.into_iter().rev().flatten());
    }
    let (big, small): (Vec<_>, Vec<_>) = done
        .into_iter()
        .partition(|ring| ring_area2(ring).abs() >= min_area2);
    small.iter().for_each(|ring| lose(Some(ring)));
    let (outers, holes): (Vec<_>, Vec<_>) = big.into_iter().partition(|ring| ring_area2(ring) > 0);
    let mut polygons: Vec<Polygon> = outers
        .into_iter()
        .map(|outer| Polygon {
            outer: canonical(outer),
            holes: Vec::new(),
        })
        .collect();
    let index = (polygons.len() >= 16 && holes.len() >= 4).then(|| OwnerIndex::new(&polygons));
    for hole in holes.into_iter().map(canonical) {
        let contains = |&k: &usize| point_in_ring(&polygons[k].outer, hole[0]) == RingSide::Inside;
        // An equal area must still favor the first outer in input order.
        let key = |&k: &usize| (ring_area2(&polygons[k].outer), k);
        let owner = match &index {
            Some(index) => index.candidates(hole[0]).filter(contains).min_by_key(key),
            None => (0..polygons.len()).filter(contains).min_by_key(key),
        };
        match owner {
            Some(k) => polygons[k].holes.push(hole),
            None => lose(Some(&hole)),
        }
    }
    let key = |ring: &Vec<Vec2Fx>| (ring[0].x.raw(), ring[0].y.raw());
    polygons.sort_by_key(|polygon| key(&polygon.outer));
    for polygon in &mut polygons {
        polygon.holes.sort_by_key(key);
        let holes = &polygon.holes;
        let inside = |hole: &Vec<Vec2Fx>| {
            ring_is_simple(hole)
                && hole
                    .iter()
                    .all(|&p| point_in_ring(&polygon.outer, p) == RingSide::Inside)
                && !rings_meet(&polygon.outer, hole)
        };
        let apart = (0..holes.len())
            .all(|a| (a + 1..holes.len()).all(|b| !rings_meet(&holes[a], &holes[b])));
        if !ring_is_simple(&polygon.outer) || !holes.iter().all(inside) || !apart {
            return Err(GeomError::Degenerate);
        }
    }
    Ok((polygons, report))
}
