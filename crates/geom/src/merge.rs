//! Shared-edge cancellation (shapes and maps contract, rules 15 and 16): abutting rings joined the
//! way physics stitches them, by dropping exactly reversed edge pairs. Not a general union.

use crate::GeomError;
use crate::ring::{on_segment, orient, ring_is_simple};
use fixed::{Fx, Vec2Fx};

type Key = (i32, i32);

fn key(v: Vec2Fx) -> Key {
    (v.x.raw(), v.y.raw())
}

fn point((x, y): Key) -> Vec2Fx {
    Vec2Fx::new(Fx(x), Fx(y))
}

/// Splits every edge at each vertex of another ring that lies on it strictly between its ends,
/// then drops every piece whose exact reverse (the same two points, the other way) is also a
/// piece, and rejoins the rest into closed rings. So rings abut along whole or partial edges: a
/// small ring against the middle of a larger one's side cancels where they meet. Each ring keeps
/// the winding its edges had, loses the vertices left straight between collinear edges, and starts
/// at its smallest `(x, y)` vertex; rings come out sorted by that vertex. Abutting
/// counterclockwise rings so give one counterclockwise outline, and a ring of them around open
/// space gives an outer ring and a clockwise inner one.
///
/// A ring of fewer than three points is `TooFewPoints`. A piece given twice in the same direction
/// (rings overlapping along an edge the same way), a vertex where two remaining pieces start (rings
/// meeting only at a point), or a rejoined ring that is not simple is `NotSimple`, and a ring that
/// collapses to fewer than three vertices is `Degenerate`. Output rings are not checked against
/// each other, so rings that overlap without sharing an edge come back unchanged.
pub fn merge_shared_edges(rings: &[Vec<Vec2Fx>]) -> Result<Vec<Vec<Vec2Fx>>, GeomError> {
    if rings.iter().any(|ring| ring.len() < 3) {
        return Err(GeomError::TooFewPoints);
    }
    let mut edges = Vec::new();
    for (r, ring) in rings.iter().enumerate() {
        let n = ring.len();
        for i in 0..n {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            // Other rings' vertices strictly inside this edge, in order from `a`.
            let along = |v: &Vec2Fx| {
                let d = [
                    i128::from(b.x.0) - i128::from(a.x.0),
                    i128::from(b.y.0) - i128::from(a.y.0),
                ];
                d[0] * (i128::from(v.x.0) - i128::from(a.x.0))
                    + d[1] * (i128::from(v.y.0) - i128::from(a.y.0))
            };
            let others = rings.iter().enumerate().filter(|&(o, _)| o != r);
            let mut cuts: Vec<Vec2Fx> = others
                .flat_map(|(_, other)| other.iter().copied())
                .filter(|&v| v != a && v != b && on_segment(a, b, v))
                .collect();
            cuts.sort_unstable_by_key(along);
            cuts.dedup();
            let mut from = a;
            for to in cuts.into_iter().chain([b]) {
                edges.push((key(from), key(to)));
                from = to;
            }
        }
    }
    edges.sort_unstable();
    if edges.windows(2).any(|w| w[0] == w[1]) {
        return Err(GeomError::NotSimple);
    }
    let kept: Vec<(Key, Key)> = edges
        .iter()
        .filter(|&&(a, b)| edges.binary_search(&(b, a)).is_err())
        .copied()
        .collect();
    if kept.windows(2).any(|w| w[0].0 == w[1].0) {
        return Err(GeomError::NotSimple);
    }
    // Edges are sorted by start, so the first unused one starts a ring at its smallest vertex.
    let mut used = vec![false; kept.len()];
    let mut out = Vec::new();
    for first in 0..kept.len() {
        let (mut i, mut ring) = (first, Vec::new());
        while !used[i] {
            used[i] = true;
            ring.push(point(kept[i].0));
            let next = kept.binary_search_by_key(&kept[i].1, |e| e.0);
            i = next.map_err(|_| GeomError::NotSimple)?;
        }
        if ring.is_empty() {
            continue;
        }
        if i != first {
            return Err(GeomError::NotSimple);
        }
        out.push(straighten(ring)?);
    }
    out.sort_unstable_by_key(|ring| key(ring[0]));
    Ok(out)
}

/// The ring without vertices that lie straight between their neighbours, rotated to start at its
/// smallest vertex; `Degenerate` below three vertices and `NotSimple` when it crosses itself.
fn straighten(mut ring: Vec<Vec2Fx>) -> Result<Vec<Vec2Fx>, GeomError> {
    loop {
        let n = ring.len();
        if n < 3 {
            return Err(GeomError::Degenerate);
        }
        let straight = |i: usize| {
            let (a, b, c) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
            orient(a, b, c) == 0 && on_segment(a, c, b)
        };
        let Some(i) = (0..n).find(|&i| straight(i)) else {
            break;
        };
        ring.remove(i);
    }
    let start = (0..ring.len()).min_by_key(|&i| key(ring[i])).unwrap_or(0);
    ring.rotate_left(start);
    if !ring_is_simple(&ring) {
        return Err(GeomError::NotSimple);
    }
    Ok(ring)
}
