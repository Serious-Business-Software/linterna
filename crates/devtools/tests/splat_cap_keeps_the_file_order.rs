//! Which splats stay under `max_splats`, and in which order.

use devtools::splat_convert::{SplatSettings, convert};
use devtools::splat_ply::PlySplat;
use fixed::rand;
use std::cmp::Reverse;

/// The splats that are kept of a file with these brightnesses. All lie at one place, so they keep their order.
fn kept(levels: &[u32], max_splats: usize) -> Vec<usize> {
    let splat = |&level: &u32| PlySplat {
        pos: [0.0; 3],
        harmonic: [0.0; 3],
        opacity: level as f32 / 4.0,
        log_size: [-2.0; 3],
        turn: [1.0, 0.0, 0.0, 0.0],
    };
    let all: Vec<_> = levels.iter().map(splat).collect();
    let set = SplatSettings {
        max_splats,
        ..SplatSettings::default()
    };
    let converted = convert(&all, &set).unwrap();
    converted.from.into_iter().flatten().collect()
}

#[test]
fn the_most_visible_stay_and_equal_ones_keep_their_order() {
    for file in 0..60 {
        let len = 2 + rand(1, file, 0, 0) % 600;
        let different = [1, 2, 5, 16][file as usize % 4];
        let mut levels: Vec<u32> = (0..len).map(|n| rand(2, file, n, 0) % different).collect();
        match file % 5 {
            0 => levels.sort(),
            1 => levels.sort_by_key(|level| Reverse(*level)),
            _ => {}
        }
        let len = len as usize;
        let mut want: Vec<usize> = (0..len).collect();
        want.sort_by_key(|&n| Reverse(levels[n]));
        for max in [1, len / 3, len / 2, len / 2 + 1, len - 1] {
            let max = max.max(1);
            assert_eq!(kept(&levels, max), want[..max], "{max} of {levels:?}");
        }
    }
}
