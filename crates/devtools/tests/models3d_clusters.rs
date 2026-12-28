//! A mesh is cut into clusters of neighbouring triangles, and those are joined into groups, the same way every time.

mod support {
    pub mod ball;
}

use devtools::models3d_clusters::{CLUSTER_TRIS, GROUP_CLUSTERS, group, place_ids, split};
use std::collections::{BTreeMap, BTreeSet};
use support::ball::{Mesh, ball};

/// The triangles of each cluster.
fn cut(mesh: &Mesh) -> Vec<Vec<[u32; 3]>> {
    let clusters = split(&mesh.0, &mesh.1);
    let tris = |c: Vec<u32>| c.into_iter().map(|t| mesh.1[t as usize]).collect();
    clusters.into_iter().map(tris).collect()
}

fn groups_of(mesh: &Mesh, clusters: &[Vec<[u32; 3]>]) -> Vec<Vec<u32>> {
    let each: Vec<&[[u32; 3]]> = clusters.iter().map(Vec::as_slice).collect();
    group(&each, &mesh.0, &place_ids(&mesh.0))
}

#[test]
fn every_triangle_is_in_one_cluster() {
    for n in [1, 3, 11, 40] {
        let mesh = ball(n, 0.1);
        let clusters = split(&mesh.0, &mesh.1);
        assert_eq!(clusters.len(), mesh.1.len().div_ceil(CLUSTER_TRIS));
        let mut all: Vec<u32> = clusters.iter().flatten().copied().collect();
        all.sort_unstable();
        assert!(all.into_iter().eq(0..mesh.1.len() as u32), "{n}");
        for c in &clusters {
            assert!(c.len() <= CLUSTER_TRIS && c.is_sorted(), "{n}");
        }
    }
    assert!(split(&[], &[]).is_empty());
}

#[test]
fn a_cluster_is_a_compact_piece() {
    let mesh = ball(40, 0.0);
    let clusters = cut(&mesh);
    let wide = clusters.iter().map(|c| {
        let ends = |k: usize| {
            let at = c.iter().flatten().map(|&v| mesh.0[v as usize][k]);
            at.fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(v), h.max(v)))
        };
        (0..3).map(|k| ends(k).1 - ends(k).0).fold(0.0, f32::max)
    });
    let mut wide: Vec<f32> = wide.collect();
    wide.sort_by(f32::total_cmp);
    // 150 even pieces of a ball of radius 1 are 0.29 wide.
    assert!(wide[wide.len() / 2] < 0.5, "{wide:?}");
}

#[test]
fn groups_hold_every_cluster_once_and_mostly_neighbours() {
    let mesh = ball(50, 0.1);
    let clusters = cut(&mesh);
    let groups = groups_of(&mesh, &clusters);
    let all: BTreeSet<u32> = groups.iter().flatten().copied().collect();
    assert_eq!(all.len(), clusters.len());
    assert_eq!(groups.iter().map(Vec::len).sum::<usize>(), clusters.len());
    assert!(
        groups
            .iter()
            .all(|g| (1..=GROUP_CLUSTERS).contains(&g.len()))
    );
    assert!(groups.len() < clusters.len() / 4, "{} groups", groups.len());
    // Most edges between clusters are inside a group.
    let mut owner = vec![0; clusters.len()];
    for (g, members) in groups.iter().enumerate() {
        members.iter().for_each(|&c| owner[c as usize] = g);
    }
    let mut edges: BTreeMap<[u32; 2], Vec<usize>> = BTreeMap::new();
    for (c, tris) in clusters.iter().enumerate() {
        for [a, b, d] in tris {
            for [a, b] in [[a, b], [b, d], [d, a]] {
                edges.entry([*a.min(b), *a.max(b)]).or_default().push(c);
            }
        }
    }
    let between: Vec<_> = edges.values().filter(|c| c[0] != c[1]).collect();
    let inside = between.iter().filter(|c| owner[c[0]] == owner[c[1]]);
    let share = inside.count() as f32 / between.len() as f32;
    assert!(share > 0.45, "only {share} of the edges are inside a group");
}

#[test]
fn pieces_that_touch_nothing_are_joined_too() {
    // Many small balls, each alone.
    let (mut positions, mut tris) = (Vec::new(), Vec::new());
    for i in 0..64 {
        let (p, t) = ball(4, 0.0);
        let base = positions.len() as u32;
        positions.extend(p.iter().map(|[x, y, z]| [x + (i * 4) as f32, *y, *z]));
        tris.extend(t.iter().map(|t| t.map(|v| v + base)));
    }
    let mesh = (positions, tris);
    let clusters = cut(&mesh);
    let groups = groups_of(&mesh, &clusters);
    assert!(
        groups.len() <= clusters.len().div_ceil(4),
        "{} groups",
        groups.len()
    );
}

#[test]
fn vertices_in_one_place_share_a_number() {
    let ids = place_ids(&[
        [0.0, 1.0, 2.0],
        [3.0; 3],
        [-0.0, 1.0, 2.0],
        [3.0; 3],
        [4.0; 3],
    ]);
    assert_eq!((ids[0], ids[1]), (ids[2], ids[3]));
    assert_eq!(ids.iter().collect::<BTreeSet<_>>().len(), 3);
}

#[test]
fn the_number_of_threads_changes_nothing() {
    let mesh = ball(60, 0.2);
    let run = |threads| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build();
        pool.unwrap().install(|| {
            let clusters = cut(&mesh);
            let groups = groups_of(&mesh, &clusters);
            (clusters, groups)
        })
    };
    let one = run(1);
    assert!(one == run(8));
    assert!(one == run(3));
}
