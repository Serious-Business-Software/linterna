//! Clouds that bones moved are sorted and left out by where their splats are now, without a graphics card.

use assets3d::{
    SPLAT_WEIGHT, SPLATS_IN_BLOCK, Splat3d, SplatBlock3d, SplatBones3d, SplatCloudAsset3d,
    SplatSkin3d,
};
use render::d3::splat_order::{SplatOrder, SplatPlaces, SplatScratch, SplatView};
use render::d3::splat_pose::{Rows, from_capture};

const STILL: Rows = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
];

fn by(x: f32, y: f32, z: f32) -> Rows {
    let mut m = STILL;
    [m[0][3], m[1][3], m[2][3]] = [x, y, z];
    m
}

fn bits(m: Rows) -> [[u32; 4]; 3] {
    m.map(|r| r.map(f32::to_bits))
}

/// A row of splats 0.01 apart along x from the origin, `size` large.
fn row(count: usize, size: u8) -> SplatCloudAsset3d {
    let splat = |i: usize| Splat3d {
        place: [i as u16 * 10, 0, 0],
        size: [size; 3],
        color: [255; 4],
        ..Splat3d::default()
    };
    let block = SplatBlock3d {
        origin: [0; 3],
        step: 0.001f32.to_bits(),
    };
    SplatCloudAsset3d {
        blocks: vec![block; count.div_ceil(SPLATS_IN_BLOCK)],
        splats: (0..count).map(splat).collect(),
    }
}

/// Each splat moved by one bone alone.
fn skin(back: &[Rows], of: impl Iterator<Item = u8>) -> SplatSkin3d {
    let alone = |joint| SplatBones3d {
        joints: [joint, 0, 0, 0],
        weights: [0; 3],
    };
    SplatSkin3d {
        from_rest: back.iter().copied().map(bits).collect(),
        splats: of.map(alone).collect(),
    }
}

/// Places from -1 to 1 are in the picture, which looks along -z.
const VIEW: SplatView = SplatView {
    clip: [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, -0.5, 0.0],
        [0.0, 0.0, 0.5, 1.0],
    ],
    nearer: [0.0, 0.0, 1.0],
};

const ALL: (usize, f32) = (SPLATS_IN_BLOCK, 1.0);

fn order(places: &SplatPlaces, thin: (usize, f32)) -> SplatOrder {
    let mut order = SplatOrder::default();
    order.update(places, &VIEW, thin, &mut SplatScratch::default());
    order
}

fn posed(rest: &SplatPlaces, skin: &SplatSkin3d, pose: &[Rows], keep: usize) -> SplatPlaces {
    let mut out = SplatPlaces::default();
    rest.posed(skin, &from_capture(skin, pose), keep, &mut out);
    out
}

#[test]
fn splats_are_sorted_where_the_bones_put_them() {
    let rest = SplatPlaces::new(&row(3, 40));
    let skin = skin(&[STILL; 3], 0..3);
    assert_eq!(order(&rest, ALL).ids, [1, 2, 3]);
    let pose = [by(0.0, 0.0, 0.5), by(0.0, 0.0, -0.5), STILL];
    let now = posed(&rest, &skin, &pose, SPLATS_IN_BLOCK);
    let sorted = order(&now, ALL);
    assert_eq!(sorted.ids, [2, 3, 1]);
    assert_eq!(sorted.ends(&now), Some([-0.5, 0.5]));
    assert_eq!(sorted.farther(&now, 0.1), 2);
}

#[test]
fn a_pose_counts_from_how_the_model_was_at_rest() {
    let rest = SplatPlaces::new(&row(2, 40));
    // Both bones were 5 to the right at rest. The second is there still, and the third has no pose.
    let skin = skin(&[by(-5.0, 0.0, 0.0); 3], [0, 1].into_iter());
    let bones = from_capture(&skin, &[by(5.0, 0.0, 0.25), by(5.0, 0.0, 0.0)]);
    assert_eq!(bones, [by(0.0, 0.0, 0.25), STILL, STILL]);
    let mut now = SplatPlaces::default();
    rest.posed(&skin, &bones, SPLATS_IN_BLOCK, &mut now);
    assert_eq!(order(&now, ALL).ends(&now), Some([0.0, 0.25]));
}

#[test]
fn weights_mix_what_the_bones_do() {
    let rest = SplatPlaces::new(&row(2, 40));
    let mut skin = skin(&[STILL; 4], [3, 3].into_iter());
    skin.splats[1] = SplatBones3d {
        joints: [0, 1, 2, 3],
        weights: [SPLAT_WEIGHT / 3, 0, SPLAT_WEIGHT / 3],
    };
    // A third each of 0.9, 0.3 and 0; the third bone has no say.
    let pose = [
        by(0.0, 0.0, 0.9),
        by(0.0, 0.0, 0.3),
        by(0.0, 0.0, 9.0),
        STILL,
    ];
    let now = posed(&rest, &skin, &pose, SPLATS_IN_BLOCK);
    let [far, near] = order(&now, ALL).ends(&now).unwrap();
    assert!(far == 0.0 && (near - 0.4).abs() < 1e-6, "{far} {near}");
}

#[test]
fn a_block_comes_and_goes_with_its_bone() {
    let rest = SplatPlaces::new(&row(2 * SPLATS_IN_BLOCK, 40));
    let skin = skin(&[STILL; 2], (0..510).map(|i| (i / 255) as u8));
    let seen = |x: f32| {
        let now = posed(&rest, &skin, &[STILL, by(x, 0.0, 0.0)], SPLATS_IN_BLOCK);
        order(&now, ALL).ids.len()
    };
    // The second starts at 2.55, outside the picture, which ends at 1.
    assert_eq!(order(&rest, ALL).ids.len(), 255);
    assert_eq!([seen(0.0), seen(-3.0), seen(9.0)], [255, 510, 255]);
}

#[test]
fn a_splat_that_a_bone_stretches_is_not_left_out_too_early() {
    // It reaches exp(-1) * 2.83 = 1.04 around its middle.
    let rest = SplatPlaces::new(&row(1, 144));
    let skin = skin(&[STILL], [0].into_iter());
    // It makes a line along (1, -1) 1.9 times as long, though no row or column adds up to more than 0.1.
    let mut lean = STILL;
    [lean[0][1], lean[1][0]] = [-0.9, -0.9];
    let seen = |x: f32| {
        lean[0][3] = x;
        let now = posed(&rest, &skin, &[lean], SPLATS_IN_BLOCK);
        order(&now, ALL).ids.len()
    };
    let mut seen = seen;
    assert_eq!([seen(2.8), seen(3.2)], [1, 0]);
}

#[test]
fn only_the_splats_that_are_drawn_count() {
    let rest = SplatPlaces::new(&row(SPLATS_IN_BLOCK, 40));
    // The first ten stay, the others go far away.
    let skin = skin(&[STILL; 2], (0..255).map(|i| u8::from(i >= 10)));
    let now = posed(&rest, &skin, &[STILL, by(0.0, 0.0, -900.0)], 10);
    let sorted = order(&now, (10, 1.0));
    assert_eq!(sorted.ids.len(), 10);
    assert_eq!(sorted.ends(&now), Some([0.0, 0.0]));
    let within = [[0.0; 3], [2.6, 0.0, 0.0]];
    let [low, high] = now.around(&rest, within).unwrap();
    assert!(low[2] > -0.1 && high[0] < 0.2, "{low:?} {high:?}");
}

#[test]
fn a_stray_block_does_not_widen_the_box() {
    let rest = SplatPlaces::new(&row(2 * SPLATS_IN_BLOCK, 40));
    let skin = skin(&[STILL], (0..510).map(|_| 0));
    let now = posed(&rest, &skin, &[by(0.0, 7.0, 0.0)], SPLATS_IN_BLOCK);
    let around = |x: f32| now.around(&rest, [[0.0; 3], [x, 0.0, 0.0]]);
    let [low, high] = around(2.6).unwrap();
    assert!(low[1] > 6.9 && high[1] < 7.1 && high[0] < 2.7, "{high:?}");
    assert!(around(6.0).unwrap()[1][0] > 5.0);
    assert!(around(1.0).is_none());
}

#[test]
fn an_order_is_made_anew_when_told_that_the_splats_moved() {
    let rest = SplatPlaces::new(&row(2, 40));
    let skin = skin(&[STILL; 2], 0..2);
    let (mut order, mut scratch) = (SplatOrder::default(), SplatScratch::default());
    assert!(order.update(&rest, &VIEW, ALL, &mut scratch));
    assert!(!order.update(&rest, &VIEW, ALL, &mut scratch));
    let now = posed(&rest, &skin, &[by(0.0, 0.0, 0.1), STILL], SPLATS_IN_BLOCK);
    order.forget();
    assert!(order.update(&now, &VIEW, ALL, &mut scratch));
    assert_eq!(order.ids, [2, 1]);
}
