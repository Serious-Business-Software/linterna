//! Which splats a camera draws, and in what order: exact places in, sorted ids out, without a graphics card.

use assets3d::{SPLATS_IN_BLOCK, Splat3d, SplatBlock3d, SplatCloudAsset3d};
use render::d3::splat_order::{SplatOrder, SplatPlaces, SplatScratch, SplatView};

/// A cloud of blocks a unit wide, each with its lowest corner at one of `corners`, and `count` splats in it.
fn cloud(corners: &[[f32; 3]], count: usize) -> SplatCloudAsset3d {
    let block = |c: &[f32; 3]| SplatBlock3d {
        origin: c.map(f32::to_bits),
        step: (1.0f32 / 32_767.0).to_bits(),
    };
    let splat = |i: usize| {
        let mix = |k: usize| ((i * k + 77) * 7_919 % 32_768) as u16;
        Splat3d {
            place: [mix(3), mix(11), mix(29)],
            size: [80; 3],
            color: [255; 4],
            ..Splat3d::default()
        }
    };
    SplatCloudAsset3d {
        blocks: corners.iter().map(block).collect(),
        splats: (0..count).map(splat).collect(),
    }
}

/// Everything from -100 to 100 is in the picture, which looks along -z.
fn wide(nearer: [f32; 3]) -> SplatView {
    let s = 0.01;
    SplatView {
        clip: [
            [s, 0.0, 0.0, 0.0],
            [0.0, s, 0.0, 0.0],
            [0.0, 0.0, -s / 2.0, 0.0],
            [0.0, 0.0, 0.5, 1.0],
        ],
        nearer,
    }
}

fn place(cloud: &SplatCloudAsset3d, id: u32) -> [f32; 3] {
    let (block, n) = (id as usize / 256, id as usize % 256 - 1);
    let (origin, step) = (
        cloud.blocks[block].origin,
        f32::from_bits(cloud.blocks[block].step),
    );
    let at = cloud.splats[block * SPLATS_IN_BLOCK + n].place;
    [0, 1, 2].map(|i| f32::from_bits(origin[i]) + step * f32::from(at[i]))
}

fn depths(cloud: &SplatCloudAsset3d, order: &SplatOrder, nearer: [f32; 3]) -> Vec<f32> {
    let depth = |id: &u32| {
        let at = place(cloud, *id);
        nearer[0] * at[0] + nearer[1] * at[1] + nearer[2] * at[2]
    };
    order.ids.iter().map(depth).collect()
}

/// The most that a splat is out of order.
fn error(depths: &[f32]) -> f32 {
    let mut nearest = f32::MIN;
    let behind = |&d: &f32| {
        nearest = nearest.max(d);
        nearest - d
    };
    depths.iter().map(behind).fold(0.0, f32::max)
}

const ALL: (usize, f32) = (SPLATS_IN_BLOCK, 1.0);

#[test]
fn splats_are_sorted_from_far_to_near_whichever_way_the_camera_looks() {
    let asset = cloud(&[[-3.0, 0.0, 0.0], [2.0, 1.0, -4.0], [0.0, -5.0, 2.0]], 700);
    let places = SplatPlaces::new(&asset);
    let (mut order, mut scratch) = (SplatOrder::default(), SplatScratch::default());
    for nearer in [
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
        [0.6, -0.8, 0.0],
        [2.0, 5.0, -3.0],
    ] {
        assert!(order.update(&places, &wide(nearer), ALL, &mut scratch));
        let depths = depths(&asset, &order, nearer);
        assert_eq!(depths.len(), 700);
        assert!(error(&depths) < 0.002, "{}", error(&depths));
        let ends = order.ends(&places).unwrap();
        assert_eq!(ends, [depths[0], depths[699]]);
        let mut ids = order.ids.clone();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 700, "each splat once");
        // A cut between two depths has the farther ones before it.
        let cut = order.farther(&places, depths[300] + 0.003);
        assert!(depths[..cut].iter().all(|d| *d <= depths[300] + 0.006));
        assert!(depths[cut..].iter().all(|d| *d >= depths[300]));
    }
}

#[test]
fn a_block_far_away_does_not_blur_the_order_of_the_rest() {
    let mut corners: Vec<[f32; 3]> = (0..60).map(|i| [0.0, 0.0, i as f32 * 0.05]).collect();
    corners.push([0.0, 0.0, -80_000.0]);
    let asset = cloud(&corners, 61 * SPLATS_IN_BLOCK);
    let places = SplatPlaces::new(&asset);
    let mut order = SplatOrder::default();
    let mut view = wide([0.0, 0.0, 1.0]);
    // Far enough to see it.
    view.clip[2][2] = -1e-6;
    order.update(&places, &view, ALL, &mut SplatScratch::default());
    let depths = depths(&asset, &order, view.nearer);
    assert_eq!(depths.len(), 61 * SPLATS_IN_BLOCK);
    assert!(depths[..SPLATS_IN_BLOCK].iter().all(|d| *d < -70_000.0));
    let rest = error(&depths[SPLATS_IN_BLOCK..]);
    assert!(rest < 0.001, "{rest}");
}

#[test]
fn nothing_is_sorted_again_until_the_camera_turns_or_other_blocks_are_seen() {
    let asset = cloud(&[[0.0; 3], [50.0, 0.0, 0.0]], 510);
    let places = SplatPlaces::new(&asset);
    let (mut order, mut scratch) = (SplatOrder::default(), SplatScratch::default());
    let mut view = wide([0.0, 0.0, 1.0]);
    assert!(order.update(&places, &view, ALL, &mut scratch));
    assert!(!order.update(&places, &view, ALL, &mut scratch));
    // A step to the side.
    view.clip[3][0] = 0.1;
    assert!(!order.update(&places, &view, ALL, &mut scratch));
    // The second block leaves the picture.
    view.clip[3][0] = 0.9;
    assert!(order.update(&places, &view, ALL, &mut scratch));
    assert_eq!(order.ids.len(), SPLATS_IN_BLOCK);
    assert!(order.ids.iter().all(|id| *id < 256));
    view.nearer = [0.1, 0.0, 1.0];
    assert!(order.update(&places, &view, ALL, &mut scratch));
    assert!(order.update(&places, &view, (100, 1.5), &mut scratch));
    assert_eq!(order.ids.len(), 100);
    // Nothing left.
    view.clip[3][0] = 9.0;
    assert!(order.update(&places, &view, ALL, &mut scratch));
    assert!(order.ids.is_empty());
    assert_eq!(order.ends(&places), None);
}

#[test]
fn a_block_stays_while_the_edge_of_a_splat_is_in_the_picture() {
    let mut asset = cloud(&[[101.0, 0.0, 0.0]], 10);
    let seen = |asset: &SplatCloudAsset3d, grow| {
        let mut order = SplatOrder::default();
        let places = SplatPlaces::new(asset);
        order.update(
            &places,
            &wide([0.0, 0.0, 1.0]),
            (SPLATS_IN_BLOCK, grow),
            &mut SplatScratch::default(),
        );
        order.ids.len()
    };
    // Past the 2 in a hundred that are always kept.
    asset.blocks[0].origin[0] = 103.0f32.to_bits();
    assert_eq!(seen(&asset, 1.0), 0);
    // One standard deviation of exp(0) = 1 reaches 2.8 units.
    asset.splats[4].size = [0, 160, 0];
    assert_eq!(seen(&asset, 1.0), 10);
    asset.blocks[0].origin[0] = 105.5f32.to_bits();
    assert_eq!(seen(&asset, 1.0), 0);
    assert_eq!(seen(&asset, 2.0), 10);
}

#[test]
fn fewer_splats_are_the_first_of_every_block_drawn_larger() {
    let mut asset = cloud(&[[0.0; 3], [5.0, 0.0, 0.0]], 510);
    // The first hundred of each block cover four times as much as each of the others.
    for (i, s) in asset.splats.iter_mut().enumerate() {
        s.size = if i % SPLATS_IN_BLOCK < 100 {
            [100; 3]
        } else {
            [89; 3]
        };
    }
    let places = SplatPlaces::new(&asset);
    assert_eq!(places.thin(510), (SPLATS_IN_BLOCK, 1.0));
    let (keep, grow) = places.thin(200);
    assert_eq!(keep, 100);
    // 100 and 155 of exp(-11/8) = 0.2528 each as much: 139.2 of 100.
    assert!((grow - 1.18).abs() < 0.001, "{grow}");
    let ids = places.every(keep);
    assert_eq!(ids.len(), 200);
    assert!(ids.iter().all(|id| (1..=100).contains(&(id % 256))));
    // Even a limit of nothing leaves something to see, and nothing grows without bound.
    assert_eq!(places.thin(0), (1, 2.0));
}
