//! Makes ever simpler versions of a large mesh, in pieces that fit together at any mix of levels.
//!
//! In each round neighbouring clusters are grouped, each group is made half as large with its border kept, and cut into
//! clusters again. What a group had to keep of its border is freed when a later round groups it differently.

use crate::models3d_cluster_error::Piece;
use crate::models3d_clusters::{group, place_ids, split};
use crate::models3d_lod::Collapse;
use crate::models3d_lod_attrs::{AttrQuadrics, Channel, MAX_UV_SHIFT, varying};
use crate::models3d_qem::bounding_radius;
use assets3d::{Cluster3d, ClusterGroup3d, ClusteredPart3d};
use rayon::prelude::*;

/// A group that keeps more than this share of its triangles is not worth a level.
const MOST_KEPT: f64 = 0.85;

/// A mesh to cut into clusters: for each vertex its place, normal, colour with both texture coordinates, and whether it
/// has to stay.
pub struct ClusterMesh<'a> {
    pub positions: &'a [[f32; 3]],
    pub normals: &'a [[f32; 3]],
    pub attrs: &'a [[f32; 8]],
    pub locked: &'a [bool],
    pub indices: &'a [u32],
}

/// A cluster that nothing simpler replaces yet.
struct Live {
    tris: Vec<[u32; 3]>,
    /// Its number, and the error of the group that made it.
    id: u32,
    error: f64,
}

/// What a group was made into: its error, and the new clusters.
type Simpler = (f64, Vec<Vec<[u32; 3]>>);

/// Cuts a mesh into clusters and makes its simpler versions. Returns the indices of the full mesh in the order of its
/// clusters, and the rest.
pub fn cluster_levels(mesh: &ClusterMesh<'_>) -> (Vec<u32>, ClusteredPart3d) {
    let tris = |indices: &[u32]| -> Vec<[u32; 3]> {
        indices
            .chunks_exact(3)
            .map(|t| [t[0], t[1], t[2]])
            .collect()
    };
    let all = tris(mesh.indices);
    let place = place_ids(mesh.positions);
    let pos: Vec<_> = mesh.positions.iter().map(|p| p.map(f64::from)).collect();
    let channels = varying(&pos, &all, mesh.attrs);
    let (mut indices, mut clusters) = (Vec::with_capacity(mesh.indices.len() * 2), Vec::new());
    let mut add = |tris: Vec<[u32; 3]>, made_by: Option<u32>, error: f64| {
        clusters.push(Cluster3d {
            made_by,
            used_by: None,
            first: indices.len() as u32,
            count: tris.len() as u32 * 3,
        });
        indices.extend(tris.iter().flatten());
        Live {
            tris,
            id: clusters.len() as u32 - 1,
            error,
        }
    };
    let mut live: Vec<Live> = cut(mesh.positions, &all)
        .into_iter()
        .map(|c| add(c, None, 0.0))
        .collect();
    // For each group its error and the clusters it replaces.
    let mut groups: Vec<(f64, Vec<u32>)> = Vec::new();
    while live.len() > 1 {
        let each: Vec<&[[u32; 3]]> = live.iter().map(|c| c.tris.as_slice()).collect();
        let joined = group(&each, mesh.positions, &place);
        let border = borders(&each, &joined, &place);
        let made: Vec<Option<Simpler>> = joined
            .par_iter()
            .map(|members| {
                let old: Vec<_> = members
                    .iter()
                    .flat_map(|&c| each[c as usize])
                    .copied()
                    .collect();
                let (error, new) = simplify(mesh, &channels, &old, |v| border[place[v] as usize])?;
                Some((error, cut(mesh.positions, &new)))
            })
            .collect();
        if made.iter().all(Option::is_none) {
            break;
        }
        let mut before: Vec<_> = live.into_iter().map(Some).collect();
        live = Vec::new();
        for (members, made) in joined.iter().zip(made) {
            let old: Vec<Live> = members
                .iter()
                .filter_map(|&c| before[c as usize].take())
                .collect();
            let Some((own, new)) = made else {
                live.extend(old);
                continue;
            };
            let id = groups.len() as u32;
            let most = old.iter().map(|c| c.error).fold(0.0, f64::max);
            let ids = old.iter().map(|c| c.id).collect();
            groups.push((most + own, ids));
            live.extend(new.into_iter().map(|c| add(c, Some(id), most + own)));
        }
    }
    let part = in_order(
        groups,
        clusters,
        indices.split_off(mesh.indices.len() / 3 * 3),
    );
    (indices, part)
}

fn cut(positions: &[[f32; 3]], tris: &[[u32; 3]]) -> Vec<Vec<[u32; 3]>> {
    let of = |c: Vec<u32>| c.into_iter().map(|t| tris[t as usize]).collect();
    split(positions, tris).into_iter().map(of).collect()
}

/// For each place, whether more than one group has a vertex there.
fn borders(clusters: &[&[[u32; 3]]], groups: &[Vec<u32>], place: &[u32]) -> Vec<bool> {
    let mut first = vec![u32::MAX; place.len()];
    let mut shared = vec![false; place.len()];
    for (g, members) in (0..).zip(groups) {
        for &v in members.iter().flat_map(|&c| clusters[c as usize]).flatten() {
            let at = place[v as usize] as usize;
            shared[at] |= first[at] != u32::MAX && first[at] != g;
            first[at] = g;
        }
    }
    shared
}

/// Halves the triangles of a group and measures what that changed. `None` when too few could go.
fn simplify(
    mesh: &ClusterMesh<'_>,
    channels: &[Channel],
    old: &[[u32; 3]],
    border: impl Fn(usize) -> bool,
) -> Option<(f64, Vec<[u32; 3]>)> {
    let mut vertices: Vec<u32> = old.iter().flatten().copied().collect();
    vertices.sort_unstable();
    vertices.dedup();
    let here = |v: u32| vertices.binary_search(&v).unwrap_or_default() as u32;
    let old: Vec<_> = old.iter().map(|t| t.map(here)).collect();
    let of = |v: &u32| *v as usize;
    let pos: Vec<_> = vertices
        .iter()
        .map(|v| mesh.positions[of(v)].map(f64::from))
        .collect();
    let attrs: Vec<_> = vertices.iter().map(|v| mesh.attrs[of(v)]).collect();
    let normals: Vec<_> = vertices.iter().map(|v| mesh.normals[of(v)]).collect();
    let locked = vertices
        .iter()
        .map(|v| mesh.locked[of(v)] || border(of(v)))
        .collect();
    let radius = bounding_radius(&pos);
    let quadrics = AttrQuadrics::with(&pos, &old, &attrs, channels, &[], radius);
    let weight = radius * MAX_UV_SHIFT * radius * MAX_UV_SHIFT;
    let limits = (quadrics, weight, f64::INFINITY);
    let mut work = Collapse::new(pos.clone(), old.clone(), locked, None, true, limits);
    work.collapse_until(old.len() / 2);
    let new: Vec<[u32; 3]> = work.left().collect();
    if new.len() as f64 > old.len() as f64 * MOST_KEPT {
        return None;
    }
    let piece = Piece {
        pos: &pos,
        normals: &normals,
        attrs: &attrs,
        channels,
        bend: None,
    };
    let error = piece.error(&old, &new);
    let there = |t: [u32; 3]| t.map(|v| vertices[v as usize]);
    Some((error, new.into_iter().map(there).collect()))
}

/// Puts the groups in the order of their errors. A group that uses another's clusters has no smaller error and came
/// later, so it stays behind it.
fn in_order(
    groups: Vec<(f64, Vec<u32>)>,
    mut clusters: Vec<Cluster3d>,
    simpler: Vec<u32>,
) -> ClusteredPart3d {
    // The next larger number when `f32` rounds down.
    let bits = |e: f64| match e as f32 {
        near if f64::from(near) < e => near.next_up().to_bits(),
        near => near.to_bits(),
    };
    let mut order: Vec<_> = (0..groups.len()).collect();
    order.sort_by_key(|&g| (bits(groups[g].0), g));
    let mut now = vec![0; groups.len()];
    for (at, &g) in (0..).zip(&order) {
        now[g] = at;
    }
    for c in &mut clusters {
        c.made_by = c.made_by.map(|g| now[g as usize]);
    }
    for (g, (_, uses)) in groups.iter().enumerate() {
        for &c in uses {
            clusters[c as usize].used_by = Some(now[g]);
        }
    }
    let error = |&g: &usize| ClusterGroup3d {
        error: bits(groups[g].0),
    };
    ClusteredPart3d {
        groups: order.iter().map(error).collect(),
        clusters,
        simpler,
    }
}
