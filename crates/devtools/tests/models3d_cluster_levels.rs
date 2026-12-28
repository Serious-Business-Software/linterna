//! The simpler versions of a mesh fit together at any mix of levels.

mod support {
    pub mod ball;
    pub mod built;
}

use support::ball::ball;
use support::built::built;

#[test]
fn any_mix_of_levels_is_closed() {
    let b = built(ball(24, 0.12), |_| [1.0; 8]);
    let groups = b.part.groups.len();
    let whole = b.closed(&b.drawn(&vec![true; groups])).0;
    let mut dice = 7u32;
    let mut sizes = Vec::new();
    for turn in 0..60 {
        let chosen = (0..groups).map(|_| {
            dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (dice >> 16) % 60 < turn
        });
        let tris = b.drawn(&b.settle(chosen.collect()));
        let (volume, open) = b.closed(&tris);
        assert_eq!(open, 0, "turn {turn}: holes");
        assert!(
            (volume / whole - 1.0).abs() < 0.1,
            "turn {turn}: {volume} of {whole}"
        );
        sizes.push(tris.len());
    }
    let full = b.mesh.1.len();
    assert!(
        sizes.iter().any(|&n| n < full / 12) && sizes.iter().any(|&n| n > full / 2),
        "{sizes:?}"
    );
}

#[test]
fn locked_vertices_and_open_edges_stay() {
    // A flat sheet of 32 by 32 squares: all of it is in one plane, so only its outline has to stay.
    let n = 32;
    let at = |x: u32, y: u32| y * (n + 1) + x;
    let positions: Vec<_> = (0..(n + 1) * (n + 1))
        .map(|v| [(v % (n + 1)) as f32, (v / (n + 1)) as f32, 0.0])
        .collect();
    let squares = (0..n * n).map(|c| (c % n, c / n));
    let tris = squares.flat_map(|(x, y)| {
        let [a, b, c, d] = [at(x, y), at(x + 1, y), at(x + 1, y + 1), at(x, y + 1)];
        [[a, b, c], [a, c, d]]
    });
    let b = built((positions, tris.collect()), |_| [0.5; 8]);
    let last = b.part.groups.last().unwrap();
    assert!(
        f32::from_bits(last.error) < 1e-5,
        "{}",
        f32::from_bits(last.error)
    );
    let tris = b.drawn(&vec![false; b.part.groups.len()]);
    assert!(tris.len() < (n * n) as usize / 3, "{}", tris.len());
    let used: std::collections::BTreeSet<u32> = tris.iter().flatten().copied().collect();
    for i in 0..=n {
        for v in [at(i, 0), at(i, n), at(0, i), at(n, i)] {
            assert!(used.contains(&v), "{v} is gone");
        }
    }
}

#[test]
fn the_result_is_in_order_and_always_the_same() {
    let run = |threads| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build();
        pool.unwrap()
            .install(|| built(ball(24, 0.1), |p| [p[0]; 8]))
    };
    let [one, many] = [run(1), run(8)];
    assert!(one.full == many.full && one.part == many.part);
    let part = &one.part;
    assert!(part.groups.is_sorted_by_key(|g| f32::from_bits(g.error)));
    let mut next = 0;
    for c in &part.clusters {
        assert_eq!(c.first, next);
        assert!((1..=128).contains(&(c.count / 3)));
        assert_eq!(c.made_by.is_none(), (c.first as usize) < one.full.len());
        if let (Some(by), Some(user)) = (c.made_by, c.used_by) {
            assert!(by < user);
        }
        next += c.count;
    }
    assert_eq!(next as usize, one.full.len() + part.simpler.len());
    let mut before: Vec<u32> = one.mesh.1.iter().flatten().copied().collect();
    let mut after = one.full.clone();
    before.sort_unstable();
    after.sort_unstable();
    assert!(before == after);
}

#[test]
fn a_mesh_of_one_cluster_has_no_levels() {
    let b = built(ball(3, 0.0), |_| [1.0; 8]);
    assert_eq!((b.part.clusters.len(), b.part.groups.len()), (1, 0));
    assert!(b.part.simpler.is_empty());
}
