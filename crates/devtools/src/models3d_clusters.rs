//! Cuts a large mesh into clusters of triangles, and joins neighbouring clusters into groups.
//!
//! Every choice is made in a total order, with only basic `f64` operations, so the same mesh gives the same clusters on
//! every machine and with any number of threads.

use rayon::prelude::*;
use std::collections::BTreeMap;

/// The most triangles in a cluster. Small enough to follow the size on screen closely, large enough that a picture takes
/// few draws.
pub const CLUSTER_TRIS: usize = 128;
/// The most clusters that are made simpler together.
pub const GROUP_CLUSTERS: usize = 8;

/// A number for each place that vertices stand on: vertices in one place share it.
pub fn place_ids(positions: &[[f32; 3]]) -> Vec<u32> {
    // Adding 0 turns -0 into 0.
    let key = |i: u32| positions[i as usize].map(|v| (v + 0.0).to_bits());
    let mut order: Vec<u32> = (0..positions.len() as u32).collect();
    order.par_sort_unstable_by_key(|&i| (key(i), i));
    let mut ids = vec![0; positions.len()];
    let mut next = 0;
    for pair in order.windows(2) {
        next += u32::from(key(pair[0]) != key(pair[1]));
        ids[pair[1] as usize] = next;
    }
    ids
}

/// Cuts triangles, each with three times its middle, into clusters near each other. All but the last cluster of a cut
/// are full, and inside a cluster the triangles keep their order.
fn split_into(tris: &mut [(u32, [f64; 3])], out: &mut Vec<Vec<u32>>) {
    let clusters = tris.len().div_ceil(CLUSTER_TRIS);
    if clusters <= 1 {
        if !tris.is_empty() {
            let mut cluster: Vec<u32> = tris.iter().map(|t| t.0).collect();
            cluster.sort_unstable();
            out.push(cluster);
        }
        return;
    }
    let ends = |k: usize| {
        let each = tris.iter().map(|t| t.1[k]);
        each.fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(v), h.max(v)))
    };
    let long = [0, 1, 2].map(|k| ends(k).1 - ends(k).0);
    let axis = (1..3).fold(0, |best, k| if long[k] > long[best] { k } else { best });
    let half = clusters.div_ceil(2) * CLUSTER_TRIS;
    tris.select_nth_unstable_by(half, |a, b| {
        a.1[axis].total_cmp(&b.1[axis]).then(a.0.cmp(&b.0))
    });
    let (near, far) = tris.split_at_mut(half);
    let (mut a, mut b) = (Vec::new(), Vec::new());
    if clusters > 32 {
        rayon::join(|| split_into(near, &mut a), || split_into(far, &mut b));
    } else {
        split_into(near, &mut a);
        split_into(far, &mut b);
    }
    out.append(&mut a);
    out.append(&mut b);
}

/// Cuts triangles into clusters, as lists of their numbers.
pub fn split(positions: &[[f32; 3]], tris: &[[u32; 3]]) -> Vec<Vec<u32>> {
    let middle = |t: &[u32; 3]| {
        let [a, b, c] = t.map(|v| positions[v as usize].map(f64::from));
        [0, 1, 2].map(|k| a[k] + b[k] + c[k])
    };
    let mut all: Vec<_> = (0..).zip(tris.iter().map(middle)).collect();
    let mut out = Vec::with_capacity(tris.len().div_ceil(CLUSTER_TRIS));
    split_into(&mut all, &mut out);
    out
}

/// The edges between places that only one triangle of a cluster has, as `[smaller, larger]`.
fn rim(tris: &[[u32; 3]], place: &[u32]) -> Vec<[u32; 2]> {
    let mut edges: Vec<[u32; 2]> = tris
        .iter()
        .map(|t| t.map(|v| place[v as usize]))
        .flat_map(|[a, b, c]| [[a, b], [b, c], [c, a]])
        .map(|[a, b]| [a.min(b), a.max(b)])
        .collect();
    edges.sort_unstable();
    edges
        .chunk_by(|a, b| a == b)
        .filter(|same| same.len() == 1)
        .map(|same| same[0])
        .collect()
}

/// How many edges each pair of neighbouring clusters shares.
fn neighbours(clusters: &[&[[u32; 3]]], place: &[u32]) -> BTreeMap<[u32; 2], u32> {
    let rims: Vec<_> = clusters.par_iter().map(|c| rim(c, place)).collect();
    let mut edges: Vec<([u32; 2], u32)> = (0..)
        .zip(rims)
        .flat_map(|(c, rim)| rim.into_iter().map(move |e| (e, c)))
        .collect();
    edges.par_sort_unstable();
    let mut shared = BTreeMap::new();
    for same in edges.chunk_by(|a, b| a.0 == b.0) {
        for (i, a) in same.iter().enumerate() {
            for b in &same[i + 1..] {
                *shared.entry([a.1, b.1]).or_insert(0) += 1;
            }
        }
    }
    shared
}

/// Where a place lies along a curve that fills space, so that what is near on the curve is near in space.
pub(crate) fn along_curve(at: [f64; 3], low: [f64; 3], size: f64) -> u64 {
    (0..3).fold(0, |key, k| {
        let step = ((at[k] - low[k]) / size.max(1e-300) * 1023.0).clamp(0.0, 1023.0) as u64;
        (0..10).fold(key, |key, bit| key | (step >> bit & 1) << (3 * bit + k))
    })
}

/// Joins clusters into groups of up to [`GROUP_CLUSTERS`]. Those that share the most edges go together, so a border that
/// a group had to keep tends to end up inside a group the next time.
pub fn group(clusters: &[&[[u32; 3]]], positions: &[[f32; 3]], place: &[u32]) -> Vec<Vec<u32>> {
    let mut groups: Vec<Vec<u32>> = (0..clusters.len() as u32).map(|c| vec![c]).collect();
    let mut shared = neighbours(clusters, place);
    let mut size = 1;
    while size < GROUP_CLUSTERS && !shared.is_empty() {
        size *= 2;
        let mut pairs: Vec<_> = shared.iter().map(|(&pair, &edges)| (edges, pair)).collect();
        pairs.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        let mut into: Vec<Option<u32>> = vec![None; groups.len()];
        let mut joined = Vec::new();
        for (_, [a, b]) in pairs {
            if into[a as usize].is_none() && into[b as usize].is_none() {
                (into[a as usize], into[b as usize]) =
                    (Some(joined.len() as u32), Some(joined.len() as u32));
                let mut both = std::mem::take(&mut groups[a as usize]);
                both.append(&mut groups[b as usize]);
                joined.push(both);
            }
        }
        for (g, to) in into.iter_mut().enumerate().filter(|(_, to)| to.is_none()) {
            *to = Some(joined.len() as u32);
            joined.push(std::mem::take(&mut groups[g]));
        }
        let mut next = BTreeMap::new();
        for ([a, b], edges) in shared {
            let [a, b] = [a, b].map(|g| into[g as usize].unwrap_or(g));
            if a != b {
                *next.entry([a.min(b), a.max(b)]).or_insert(0) += edges;
            }
        }
        (groups, shared) = (joined, next);
    }
    join_small(groups, clusters, positions)
}

/// Joins small groups with others near them, neighbours or not: pieces that touch nothing get simpler together too.
fn join_small(
    groups: Vec<Vec<u32>>,
    clusters: &[&[[u32; 3]]],
    positions: &[[f32; 3]],
) -> Vec<Vec<u32>> {
    let (small, mut out): (Vec<_>, Vec<_>) = groups
        .into_iter()
        .partition(|g| g.len() <= GROUP_CLUSTERS / 2);
    let start = |g: &Vec<u32>| {
        let first = clusters[g[0] as usize][0][0];
        positions[first as usize].map(f64::from)
    };
    let at: Vec<_> = small.iter().map(start).collect();
    let low = [0, 1, 2].map(|k| at.iter().fold(f64::MAX, |l, p| l.min(p[k])));
    let far = |p: &[f64; 3]| (0..3).fold(0.0, |f: f64, k| f.max(p[k] - low[k]));
    let size = at.iter().map(far).fold(0.0, f64::max);
    let mut order: Vec<_> = small.into_iter().zip(&at).collect();
    order.sort_by_key(|(g, p)| (along_curve(**p, low, size), g[0]));
    let mut open: Vec<u32> = Vec::new();
    for (mut g, _) in order {
        if open.len() + g.len() > GROUP_CLUSTERS {
            out.push(std::mem::take(&mut open));
        }
        open.append(&mut g);
    }
    out.extend((!open.is_empty()).then_some(open));
    for g in &mut out {
        g.sort_unstable();
    }
    out.sort_unstable();
    out
}
