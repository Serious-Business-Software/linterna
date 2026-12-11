//! Subtracting a convex cutter from a polygon (shapes and maps contract, fixed rule 8). Every
//! target and cutter edge is split at every point where the two boundaries meet, held as exact
//! reduced rationals so the same point reached from either edge is the same key; each piece of
//! edge is classified by an exact test point; the kept pieces are linked into rings; and only the
//! output coordinates round, once each by rule 1. The rings are never repaired.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use fixed::{Fx, Vec2Fx};

use crate::ring::orient;
use crate::wide::cmp_products;
use crate::{GeomError, RingSide, ring_area2, ring_is_simple, round_div};

/// A filled polygon: a counterclockwise outer ring and clockwise holes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Polygon {
    pub outer: Vec<Vec2Fx>,
    pub holes: Vec<Vec<Vec2Fx>>,
}

/// The most points a cutter may have.
const MAX_CUTTER_POINTS: usize = 64;

fn wide(v: Vec2Fx) -> [i128; 2] {
    [i128::from(v.x.raw()), i128::from(v.y.raw())]
}

fn sub(a: [i128; 2], b: [i128; 2]) -> [i128; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn cross(a: [i128; 2], b: [i128; 2]) -> i128 {
    a[0] * b[1] - a[1] * b[0]
}

fn dot(a: [i128; 2], b: [i128; 2]) -> i128 {
    a[0] * b[0] + a[1] * b[1]
}

fn gcd(mut a: i128, mut b: i128) -> i128 {
    (a, b) = (a.abs(), b.abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// An exact point `(x / den, y / den)` in raw units as `(x, y, den)`, with `den > 0`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Point(i128, i128, i128);

/// The point at parameter `n / d` (`d > 0`) along `a -> a + e`, unreduced.
fn along(a: [i128; 2], e: [i128; 2], (n, d): (i128, i128)) -> Point {
    Point(a[0] * d + e[0] * n, a[1] * d + e[1] * n, d)
}

fn reduced(p: Point) -> Point {
    let g = gcd(gcd(p.0, p.1), p.2).max(1);
    Point(p.0 / g, p.1 / g, p.2 / g)
}

/// The sign of `orient(a, b, p)` for a rational `p`.
fn side(a: [i128; 2], b: [i128; 2], p: Point) -> Ordering {
    let e = sub(b, a);
    cmp_products(e[0], p.1 - a[1] * p.2, e[1], p.0 - a[0] * p.2)
}

fn ring_side(ring: &[[i128; 2]], p: Point) -> RingSide {
    let n = ring.len();
    let mut winding = 0i32;
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        let turn = side(a, b, p);
        let within = |k: usize, v: i128| a[k].min(b[k]) * p.2 <= v && v <= a[k].max(b[k]) * p.2;
        if turn == Ordering::Equal && within(0, p.0) && within(1, p.1) {
            return RingSide::Boundary;
        }
        let (ya, yb) = (a[1] * p.2, b[1] * p.2);
        if ya <= p.1 {
            if yb > p.1 && turn == Ordering::Greater {
                winding += 1;
            }
        } else if yb <= p.1 && turn == Ordering::Less {
            winding -= 1;
        }
    }
    if winding == 0 {
        RingSide::Outside
    } else {
        RingSide::Inside
    }
}

/// A kept piece of boundary, directed with the result's area on its left.
struct Edge {
    from: Point,
    to: Point,
    dir: [i128; 2],
    parent: (usize, usize),
}

/// The order in which outgoing directions are tried after arriving along `-r`: the first turn
/// clockwise from `r`, going straight back last.
fn clockwise_before(r: [i128; 2], w1: [i128; 2], w2: [i128; 2]) -> bool {
    let group = |w: [i128; 2]| match (cross(r, w).cmp(&0), dot(r, w) > 0) {
        (Ordering::Less, _) => 0,
        (Ordering::Equal, false) => 1,
        (Ordering::Greater, _) => 2,
        (Ordering::Equal, true) => 3,
    };
    let (g1, g2) = (group(w1), group(w2));
    g1 < g2 || (g1 == g2 && cross(w1, w2) < 0)
}

/// A cutter is convex, counterclockwise and has 3 to 64 points (rule 8).
pub(crate) fn check_cutter(cutter: &[Vec2Fx]) -> Result<(), GeomError> {
    let n = cutter.len();
    if n < 3 {
        return Err(GeomError::TooFewPoints);
    }
    if n > MAX_CUTTER_POINTS {
        return Err(GeomError::TooManyPoints);
    }
    let turns = (0..n).all(|i| orient(cutter[(i + n - 1) % n], cutter[i], cutter[(i + 1) % n]) > 0);
    if !turns || !ring_is_simple(cutter) {
        return Err(GeomError::NotConvex);
    }
    Ok(())
}

fn validate(target: &Polygon, cutter: &[Vec2Fx]) -> Result<(), GeomError> {
    if target.holes.iter().any(|hole| hole.len() < 3) || target.outer.len() < 3 {
        return Err(GeomError::TooFewPoints);
    }
    let bad_hole = |hole: &Vec<Vec2Fx>| ring_area2(hole) >= 0 || !ring_is_simple(hole);
    if ring_area2(&target.outer) <= 0
        || !ring_is_simple(&target.outer)
        || target.holes.iter().any(bad_hole)
    {
        return Err(GeomError::NotSimple);
    }
    check_cutter(cutter)
}

/// `target` minus the convex, counterclockwise `cutter` (at most 64 points), as rounded rings:
/// outer pieces counterclockwise and holes clockwise, in the order of their first kept edge
/// (target rings first, then the cutter), never repaired. Hole assignment belongs to `repair`.
pub fn subtract_convex(target: &Polygon, cutter: &[Vec2Fx]) -> Result<Vec<Vec<Vec2Fx>>, GeomError> {
    validate(target, cutter)?;
    let all = std::iter::once(&target.outer)
        .chain(&target.holes)
        .map(Vec::as_slice);
    let rings: Vec<Vec<[i128; 2]>> = all
        .chain([cutter])
        .map(|ring| ring.iter().map(|&p| wide(p)).collect())
        .collect();
    let cut = rings.len() - 1;
    let edge = |k: usize, i: usize| (rings[k][i], rings[k][(i + 1) % rings[k].len()]);
    let mut params: Vec<Vec<Vec<(i128, i128)>>> = rings
        .iter()
        .map(|ring| vec![vec![(0, 1), (1, 1)]; ring.len()])
        .collect();
    let pairs = (0..cut).flat_map(|k| (0..rings[k].len()).map(move |i| (k, i)));
    for (k, i) in pairs.collect::<Vec<_>>() {
        for j in 0..rings[cut].len() {
            let ((a, b), (c, d)) = (edge(k, i), edge(cut, j));
            let (e, f, r) = (sub(b, a), sub(d, c), sub(c, a));
            let denom = cross(e, f);
            if denom != 0 {
                let sign = denom.signum();
                let (t, u, denom) = (sign * cross(r, f), sign * cross(r, e), sign * denom);
                if (0..=denom).contains(&t) && (0..=denom).contains(&u) {
                    params[k][i].push((t, denom));
                    params[cut][j].push((u, denom));
                }
            } else if cross(r, e) == 0 {
                for (k, index, from, step, ends) in [(k, i, a, e, [c, d]), (cut, j, c, f, [a, b])] {
                    let length = dot(step, step);
                    for end in ends {
                        let t = dot(sub(end, from), step);
                        if (0..=length).contains(&t) {
                            params[k][index].push((t, length));
                        }
                    }
                }
            }
        }
    }
    let mut edges = Vec::new();
    for (k, lists) in params.iter_mut().enumerate() {
        for (i, list) in lists.iter_mut().enumerate() {
            list.sort_by(|p, q| cmp_products(p.0, q.1, q.0, p.1));
            list.dedup_by(|p, q| cmp_products(p.0, q.1, q.0, p.1) == Ordering::Equal);
            let (a, b) = edge(k, i);
            let e = sub(b, a);
            for pair in list.windows(2) {
                let test = along(a, e, (pair[0].0 + pair[1].0, pair[0].1 + pair[1].1));
                let (from, to) = (reduced(along(a, e, pair[0])), reduced(along(a, e, pair[1])));
                let keep = if k < cut {
                    let cutter = &rings[cut];
                    let m = cutter.len();
                    let sides: Vec<Ordering> = (0..m)
                        .map(|j| side(cutter[j], cutter[(j + 1) % m], test))
                        .collect();
                    if sides.contains(&Ordering::Less) {
                        true
                    } else if let Some(j) = sides.iter().position(|s| *s == Ordering::Equal) {
                        dot(e, sub(cutter[(j + 1) % m], cutter[j])) < 0
                    } else {
                        false
                    }
                } else {
                    let outside =
                        |hole: &Vec<[i128; 2]>| ring_side(hole, test) == RingSide::Outside;
                    ring_side(&rings[0], test) == RingSide::Inside
                        && rings[1..cut].iter().all(outside)
                };
                match (keep, k < cut) {
                    (false, _) => {}
                    (true, true) => edges.push(Edge {
                        from,
                        to,
                        dir: e,
                        parent: (k, i),
                    }),
                    (true, _) => edges.push(Edge {
                        from: to,
                        to: from,
                        dir: [-e[0], -e[1]],
                        parent: (k, i),
                    }),
                }
            }
        }
    }
    let mut outgoing: BTreeMap<Point, Vec<usize>> = BTreeMap::new();
    for (index, edge) in edges.iter().enumerate() {
        outgoing.entry(edge.from).or_default().push(index);
    }
    let mut used = vec![false; edges.len()];
    let mut result = Vec::new();
    for start in 0..edges.len() {
        if used[start] {
            continue;
        }
        let mut ring: Vec<(Point, (usize, usize))> = Vec::new();
        let mut current = start;
        loop {
            used[current] = true;
            let here = &edges[current];
            if ring.last().is_none_or(|last| last.1 != here.parent) {
                ring.push((here.from, here.parent));
            }
            let back = [-here.dir[0], -here.dir[1]];
            let candidates = outgoing.get(&here.to).into_iter().flatten().copied();
            let next = candidates
                .filter(|&k| !used[k] || k == start)
                .reduce(|best, k| {
                    if clockwise_before(back, edges[k].dir, edges[best].dir) {
                        k
                    } else {
                        best
                    }
                })
                .ok_or(GeomError::Degenerate)?;
            if next == start {
                break;
            }
            current = next;
        }
        if ring.len() > 1 && ring.last().map(|last| last.1) == Some(edges[start].parent) {
            ring.remove(0);
        }
        let round = |v: i128, den: i128| -> Result<Fx, GeomError> {
            Ok(Fx(
                i32::try_from(round_div(v, den)?).map_err(|_| GeomError::OutOfRange)?
            ))
        };
        result.push(
            ring.iter()
                .map(|(p, _)| Ok(Vec2Fx::new(round(p.0, p.2)?, round(p.1, p.2)?)))
                .collect::<Result<Vec<_>, GeomError>>()?,
        );
    }
    Ok(result)
}
