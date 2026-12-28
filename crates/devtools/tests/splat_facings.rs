//! The way that splats face in a pack: across the surface that they lie on, evened out with their neighbours.

use assets3d::{SplatCloudAsset3d, SplatFacing3d};
use devtools::splat_convert::{SplatSettings, SplatUp, convert};
use devtools::splat_facings::facings;
use devtools::splat_near::BoxTree;
use devtools::splat_ply::PlySplat;

/// Numbers from 0 to 1 without an order that shows.
fn mix(i: usize, k: usize) -> f64 {
    let x = (i as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15 ^ (k as u64) << 7);
    let x = (x ^ x >> 31).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    (x >> 40) as f64 / (1u64 << 24) as f64
}

/// A disc whose thin side is along `n`, or a ball.
fn splat(pos: [f64; 3], n: [f64; 3], flat: bool) -> PlySplat {
    let long = n.iter().map(|v| v * v).sum::<f64>().sqrt();
    let [x, y, z] = n.map(|v| v / long);
    let w = ((1.0 + z.max(-0.999_9)) * 0.5).sqrt();
    PlySplat {
        pos: pos.map(|v| v as f32),
        harmonic: [0.0; 3],
        opacity: 6.0,
        log_size: [-3.0, -3.0, if flat { -7.0 } else { -3.0 }],
        turn: [w, -y / (2.0 * w), x / (2.0 * w), 0.0].map(|v| v as f32),
    }
}

fn cloud(splats: &[PlySplat]) -> SplatCloudAsset3d {
    let set = SplatSettings {
        up: SplatUp::Y,
        ..SplatSettings::default()
    };
    convert(splats, &set).unwrap().cloud
}

fn way(f: &SplatFacing3d) -> [f64; 3] {
    let [x, y] = f.around.map(|v| (f64::from(v) - 128.0) / 127.0);
    let z = 1.0 - x.abs() - y.abs();
    let [x, y] = match z < 0.0 {
        true => [(1.0 - y.abs()).copysign(x), (1.0 - x.abs()).copysign(y)],
        false => [x, y],
    };
    let long = (x * x + y * y + z * z).sqrt();
    [x / long, y / long, z / long]
}

fn places(cloud: &SplatCloudAsset3d) -> Vec<[f64; 3]> {
    let at = |(i, s): (usize, &assets3d::Splat3d)| {
        let block = cloud.blocks[i / assets3d::SPLATS_IN_BLOCK];
        let step = f64::from(f32::from_bits(block.step));
        [0, 1, 2].map(|k| f64::from(f32::from_bits(block.origin[k])) + step * f64::from(s.place[k]))
    };
    cloud.splats.iter().enumerate().map(at).collect()
}

/// The mean and the least of how well the splats of a ball face away from its middle, or towards it.
fn outward(cloud: &SplatCloudAsset3d, found: &[SplatFacing3d]) -> [f64; 2] {
    let along = places(cloud).into_iter().zip(found).map(|(p, f)| {
        let long = p.iter().map(|v| v * v).sum::<f64>().sqrt();
        let n = way(f);
        ((p[0] * n[0] + p[1] * n[1] + p[2] * n[2]) / long).abs()
    });
    let mean = along.clone().sum::<f64>() / found.len() as f64;
    [mean, along.fold(1.0, f64::min)]
}

/// Discs on a ball of radius 1, each leaning by up to `lean` to every side.
fn ball(count: usize, lean: f64) -> Vec<PlySplat> {
    let one = |i: usize| {
        let z = 1.0 - 2.0 * (i as f64 + 0.5) / count as f64;
        let (sin, cos) = (i as f64 * 2.399_963).sin_cos();
        let r = (1.0 - z * z).sqrt();
        let p = [r * cos, r * sin, z];
        splat(
            p,
            [0, 1, 2].map(|k| p[k] + lean * (2.0 * mix(i, k) - 1.0)),
            true,
        )
    };
    (0..count).map(one).collect()
}

#[test]
fn splats_face_away_from_the_surface() {
    let cloud = cloud(&ball(3_000, 0.0));
    let found = facings(&cloud);
    let [mean, least] = outward(&cloud, &found);
    assert!(mean > 0.998 && least > 0.98, "{mean} {least}");
    assert!(found.iter().all(|f| f.sure > 230));
}

#[test]
fn neighbours_even_out_splats_that_lean() {
    let ball = ball(3_000, 0.8);
    let cloud = cloud(&ball);
    let [mean, _] = outward(&cloud, &facings(&cloud));
    // The same splats one by one, each with no neighbour to be evened out with.
    let alone = ball.iter().map(|s| {
        let cloud = self::cloud(&[*s]);
        outward(&cloud, &facings(&cloud))[0]
    });
    let alone = alone.sum::<f64>() / ball.len() as f64;
    let [before, after] = [alone, mean].map(|v| 1.0 - v);
    assert!(before > 0.08 && after < before * 0.4, "{before} {after}");
}

#[test]
fn round_splats_and_a_heap_of_discs_face_no_way() {
    let at = |i| [mix(i, 5), mix(i, 6), mix(i, 7)];
    let round: Vec<_> = (0..500)
        .map(|i| splat(at(i), [0.0, 0.0, 1.0], false))
        .collect();
    assert!(facings(&cloud(&round)).iter().all(|f| f.sure == 0));
    let any = |i| [mix(i, 1) - 0.5, mix(i, 2) - 0.5, mix(i, 3) - 0.5];
    let heap: Vec<_> = (0..500).map(|i| splat(at(i), any(i), true)).collect();
    let found = facings(&cloud(&heap));
    let mean = found.iter().map(|f| f64::from(f.sure)).sum::<f64>() / 500.0;
    assert!(mean < 130.0, "{mean}");
}

#[test]
fn few_splats_in_one_place_are_fine() {
    let one = splat([0.0; 3], [1.0, 0.0, 0.0], true);
    let found = facings(&cloud(&[one]));
    assert!(
        way(&found[0])[0].abs() > 0.99 && found[0].sure > 230,
        "{found:?}"
    );
    let found = facings(&cloud(&[one; 40]));
    assert!(found.iter().all(|f| way(f)[0].abs() > 0.99));
    assert!(facings(&SplatCloudAsset3d::default()).is_empty());
}

#[test]
fn the_same_splats_give_the_same_bytes() {
    let cloud = cloud(&ball(2_000, 0.5));
    assert_eq!(facings(&cloud), facings(&cloud));
}

#[test]
fn the_tree_finds_what_looking_at_everything_finds() {
    // Half of them in a grid, where many are as far away as each other.
    let point = |i: usize| match i % 2 {
        0 => [mix(i, 1), mix(i, 2), mix(i, 3)],
        _ => [1, 2, 3].map(|k| (mix(i, k) * 4.0).floor() / 4.0),
    };
    let all: Vec<[f64; 3]> = (0..700).map(point).collect();
    let tree = BoxTree::new(all.iter().map(|&p| [p; 2]).collect());
    for me in 0..200 {
        let p = [0, 1, 2].map(|k| mix(me, k + 9) * 2.0 - 0.5);
        let p = if me % 3 == 0 { all[me] } else { p };
        let far = |i: usize| {
            (0..3)
                .map(|k| (all[i][k] - p[k]) * (all[i][k] - p[k]))
                .sum::<f64>()
        };
        let mut every: Vec<_> = (0..700).map(|i| (far(i), i)).collect();
        every.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for most in [1, 7, 16] {
            assert_eq!(tree.nearest(p, most, far), every[..most], "{me}");
        }
    }
    assert!(
        BoxTree::new(Vec::new())
            .nearest([0.0; 3], 4, |_| 0.0)
            .is_empty()
    );
}
