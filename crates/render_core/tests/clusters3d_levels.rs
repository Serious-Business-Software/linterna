//! How often each cluster was made simpler, and the clusters one by one.

use render_core::clusters3d::{Cluster, ClusterTree};

/// A strip of one unit for each cluster, `made_by` and `used_by` as given.
fn tree(groups: usize, clusters: &[(Option<u32>, Option<u32>)]) -> ClusterTree {
    let made = (0..).zip(clusters).map(|(i, &(made_by, used_by))| Cluster {
        made_by,
        used_by,
        first: i * 3,
        count: 3,
    });
    let indices: Vec<u32> = (0..clusters.len() as u32 * 3).collect();
    let errors: Vec<f32> = (0..groups).map(|g| g as f32).collect();
    let corner = |v: u32| {
        [
            (v / 3) as f32 + [0.0, 1.0, 0.0][v as usize % 3],
            (v % 3 / 2) as f32,
            0.0,
        ]
    };
    ClusterTree::new(&errors, made.collect(), &indices, corner).unwrap()
}

#[test]
fn a_level_is_one_more_than_the_highest_it_was_made_from() {
    let tree = tree(
        4,
        &[
            // The full mesh.
            (None, Some(0)),
            (None, Some(0)),
            (None, Some(1)),
            (None, Some(3)),
            (None, None),
            // Made once, from the first two.
            (Some(0), Some(1)),
            (Some(0), Some(2)),
            // Made of one of those and one of the full mesh, so twice.
            (Some(1), Some(3)),
            (Some(2), None),
            // The highest counts, not the last or the lowest.
            (Some(3), None),
        ],
    );
    assert_eq!(tree.levels(), [0, 0, 0, 0, 0, 1, 1, 2, 2, 3]);
}

#[test]
fn a_mesh_that_was_never_made_simpler_is_all_level_0() {
    assert_eq!(tree(0, &[(None, None), (None, None)]).levels(), [0, 0]);
}

#[test]
fn each_gives_the_picked_clusters_in_view_with_their_own_indices() {
    let tree = tree(0, &[(None, None); 5]);
    let seen = |from: f32| {
        let picked = [0, 1, 3, 4];
        let each = tree.each(&picked, move |place| place.middle[0] > from);
        each.collect::<Vec<_>>()
    };
    assert_eq!(seen(-1.0), [(0, 0..3), (1, 3..6), (3, 9..12), (4, 12..15)]);
    assert_eq!(seen(1.0), [(1, 3..6), (3, 9..12), (4, 12..15)]);
    assert_eq!(seen(9.0), []);
}
