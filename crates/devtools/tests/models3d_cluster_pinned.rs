//! Clusters and their errors are the same as before the search for the nearest triangle became faster.

mod support {
    pub mod ball;
    pub mod parts;
}

use devtools::models3d_levels::PartLevels;
use devtools::models3d_opt::optimize_submesh;
use support::ball::ball;
use support::parts::part;

#[test]
fn clusters_are_as_they_were() {
    let opt = optimize_submesh(&part(&ball(42, 0.1)), false);
    let levels = PartLevels::new(&opt, None, false);
    let clusters = levels.clusters.unwrap();
    let errors = clusters.groups.iter().map(|g| g.error);
    let numbers = errors.chain(clusters.simpler).chain(levels.indices);
    // FNV-1a.
    let digest = numbers
        .flat_map(u32::to_le_bytes)
        .fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        });
    assert_eq!((clusters.groups.len(), digest), (51, 0xc45c_15e3_78da_7c54));
}
