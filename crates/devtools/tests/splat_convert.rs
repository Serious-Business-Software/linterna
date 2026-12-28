//! Trained splats in the engine's axes and units, checked by undoing the packing.

use assets3d::{SPLATS_IN_BLOCK, Splat3d, SplatCloudAsset3d};
use devtools::splat_convert::{SplatSettings, SplatUp, convert};
use devtools::splat_ply::PlySplat;

const PLAIN: PlySplat = PlySplat {
    pos: [0.0; 3],
    harmonic: [0.0; 3],
    opacity: 10.0,
    log_size: [-2.0; 3],
    turn: [1.0, 0.0, 0.0, 0.0],
};

fn settings(up: SplatUp) -> SplatSettings {
    SplatSettings {
        up,
        ..SplatSettings::default()
    }
}

fn places(cloud: &SplatCloudAsset3d) -> Vec<[f32; 3]> {
    let place = |(i, s): (usize, &Splat3d)| {
        let block = cloud.blocks[i / SPLATS_IN_BLOCK];
        let (origin, step) = (block.origin.map(f32::from_bits), f32::from_bits(block.step));
        [0, 1, 2].map(|n| origin[n] + step * f32::from(s.place[n]))
    };
    cloud.splats.iter().enumerate().map(place).collect()
}

/// The columns are the splat's axes, each as long as its standard deviation.
fn ellipsoid(s: &Splat3d) -> [[f32; 3]; 3] {
    let part = s
        .turn
        .map(|b| (f32::from(b) - 128.0) / 127.0 * 0.5f32.sqrt());
    let mut q = [0.0f32; 4];
    let left = usize::from(s.left_out);
    (0..4)
        .filter(|&n| n != left)
        .zip(part)
        .for_each(|(n, v)| q[n] = v);
    q[left] = (1.0 - part.iter().map(|v| v * v).sum::<f32>()).sqrt();
    let [x, y, z, w] = q;
    let columns = [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y + z * w),
            2.0 * (x * z - y * w),
        ],
        [
            2.0 * (x * y - z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z + x * w),
        ],
        [
            2.0 * (x * z + y * w),
            2.0 * (y * z - x * w),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ];
    [0, 1, 2].map(|n| columns[n].map(|v| v * (f32::from(s.size[n]) / 16.0 - 10.0).exp()))
}

fn close(a: [f32; 3], b: [f32; 3], by: f32) {
    let near = (0..3).all(|n| (a[n] - b[n]).abs() <= by);
    assert!(near, "{a:?} is not {b:?}");
}

#[test]
fn colour_opacity_and_size_are_the_trained_ones() {
    let splat = PlySplat {
        // 0.5 + 0.2820948 * 1.7724539 = 1, and half of that is 3/4.
        harmonic: [1.772_453_9, 0.886_226_9, -9.0],
        opacity: 0.0,
        log_size: [-2.0, 1.0f32.exp(), -30.0],
        ..PLAIN
    };
    let packed = convert(&[splat], &SplatSettings::default())
        .unwrap()
        .cloud
        .splats[0];
    // The sigmoid of 0 is a half.
    assert_eq!(packed.color, [255, 191, 0, 128]);
    // 16 * (10 - 2) and 16 * (10 + 2.718); what is thinner than can be stored is as thin as can be.
    assert_eq!(packed.size, [128, 203, 0]);
}

#[test]
fn up_turns_places_and_shapes_alike() {
    // Long in y, and then turned by 90 degrees about z: long in x, with y the second axis of the splat.
    let half = 0.5f32.sqrt();
    let splat = PlySplat {
        pos: [1.0, 2.0, 3.0],
        log_size: [-3.0, 0.0, -1.0],
        turn: [2.0 * half, 0.0, 0.0, 2.0 * half],
        ..PLAIN
    };
    // Where the file's x, y and z axes point in the engine.
    for (up, place, axes) in [
        (
            SplatUp::Y,
            [1.0, 2.0, 3.0],
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        ),
        (
            SplatUp::MinusY,
            [1.0, -2.0, -3.0],
            [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]],
        ),
        (
            SplatUp::Z,
            [1.0, 3.0, -2.0],
            [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
        ),
    ] {
        let cloud = convert(&[splat], &settings(up)).unwrap().cloud;
        close(places(&cloud)[0], place, 1e-4);
        // In the file: the first axis along y, the second against x, the third along z.
        let [first, second, third] = ellipsoid(&cloud.splats[0]);
        close(first, axes[1].map(|v: f32| v * (-3.0f32).exp()), 0.02);
        close(second, axes[0].map(|v: f32| -v), 0.02);
        close(third, axes[2].map(|v: f32| v * (-1.0f32).exp()), 0.02);
    }
}

#[test]
fn every_turn_survives_packing() {
    for i in 0..500u32 {
        // Turns all over, of any length and sign.
        let part = |k: u32| ((i * k) % 97) as f32 / 48.0 - 1.0;
        let turn = [part(31), part(57), part(71), part(89) + 0.001];
        let long = PlySplat {
            turn,
            log_size: [0.0; 3],
            ..PLAIN
        };
        let cloud = convert(&[long], &settings(SplatUp::Y)).unwrap().cloud;
        let length = turn.iter().map(|v| v * v).sum::<f32>().sqrt();
        let [w, x, y, z] = turn.map(|v| v / length);
        let first = [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y + z * w),
            2.0 * (x * z - y * w),
        ];
        close(ellipsoid(&cloud.splats[0])[0], first, 0.025);
    }
}

#[test]
fn scale_makes_places_and_sizes_larger() {
    let splat = PlySplat {
        pos: [1.0, 0.0, 0.0],
        ..PLAIN
    };
    let double = SplatSettings {
        // e, which adds 16 to each size.
        scale: std::f64::consts::E,
        ..SplatSettings::default()
    };
    let converted = convert(&[splat], &double).unwrap();
    close(
        places(&converted.cloud)[0],
        [std::f32::consts::E, 0.0, 0.0],
        1e-4,
    );
    assert_eq!(converted.cloud.splats[0].size, [144; 3]);
    // The box is one standard deviation, exp(-1), wide on each side.
    assert_eq!(converted.bounds[0][1], -24_109);
    assert_eq!(converted.bounds[1][1], 24_109);
}

#[test]
fn splats_that_make_no_sense_are_left_out_and_counted() {
    let bad = [
        PlySplat {
            pos: [f32::NAN, 0.0, 0.0],
            ..PLAIN
        },
        PlySplat {
            pos: [0.0, 1e30, 0.0],
            ..PLAIN
        },
        PlySplat {
            harmonic: [0.0, f32::INFINITY, 0.0],
            ..PLAIN
        },
        PlySplat {
            opacity: f32::NAN,
            ..PLAIN
        },
        PlySplat {
            log_size: [0.0, 0.0, f32::NAN],
            ..PLAIN
        },
        PlySplat {
            turn: [0.0; 4],
            ..PLAIN
        },
        PlySplat {
            turn: [f32::INFINITY; 4],
            ..PLAIN
        },
    ];
    let mut all = bad.to_vec();
    all.extend([
        PLAIN,
        PlySplat {
            opacity: -9.0,
            ..PLAIN
        },
    ]);
    let converted = convert(&all, &SplatSettings::default()).unwrap();
    assert_eq!(converted.cloud.splats.len(), 1);
    let expected = [
        "left out 7 of 9 splats: not finite, or more than 16384 units away",
        "left out 1 of 9 splats: too faint to see",
    ];
    assert_eq!(converted.warnings, expected);
    assert!(convert(&bad, &SplatSettings::default()).is_err());
    assert!(convert(&[], &SplatSettings::default()).is_err());
}

#[test]
fn over_the_limit_the_largest_and_most_solid_stay() {
    let sized = |i: usize| PlySplat {
        pos: [i as f32, 0.0, 0.0],
        log_size: [i as f32 / 4.0 - 4.0; 3],
        ..PLAIN
    };
    let all: Vec<_> = (0..8).map(sized).collect();
    let three = SplatSettings {
        max_splats: 3,
        ..SplatSettings::default()
    };
    let converted = convert(&all, &three).unwrap();
    let kept: Vec<_> = places(&converted.cloud)
        .iter()
        .map(|p| p[0].round() as i32)
        .collect();
    assert_eq!(kept, [7, 6, 5], "the largest first");
    assert!(converted.warnings[0].contains("5 of 8 splats"));
    for max_splats in [0, 1_000_001] {
        let set = SplatSettings {
            max_splats,
            ..three
        };
        assert!(convert(&all, &set).is_err());
    }
    for scale in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(convert(&all, &SplatSettings { scale, ..three }).is_err());
    }
}

#[test]
fn places_stay_exact_beside_a_splat_far_away() {
    let grid =
        |i: usize| [(i % 10) as f32, (i / 10 % 10) as f32, (i / 100) as f32].map(|v| v * 0.1);
    let mut all: Vec<_> = (0..1000)
        .map(|i| PlySplat {
            pos: grid(i),
            ..PLAIN
        })
        .collect();
    all.insert(
        500,
        PlySplat {
            pos: [10_000.0, 0.0, 0.0],
            ..PLAIN
        },
    );
    let converted = convert(&all, &settings(SplatUp::Y)).unwrap();
    let cloud = &converted.cloud;
    let seen = |(i, _): &(usize, &[f32; 3])| cloud.splats[*i].color[3] > 0;
    let found = places(cloud);
    let found: Vec<_> = found
        .iter()
        .enumerate()
        .filter(seen)
        .map(|(_, p)| *p)
        .collect();
    assert_eq!(found.len(), 1001);
    for splat in &all {
        let near = |p: &&[f32; 3]| (0..3).all(|n| (p[n] - splat.pos[n]).abs() < 1e-4);
        assert_eq!(found.iter().filter(near).count(), 1, "{:?}", splat.pos);
    }
    // The box does not reach for it either.
    assert!(converted.bounds[1][0] < 2 * 65_536);
    // What is packed is a sound file, and the same one every time.
    let bytes = cloud.encode().unwrap();
    assert_eq!(&SplatCloudAsset3d::decode(&bytes).unwrap(), cloud);
    let again = convert(&all, &settings(SplatUp::Y)).unwrap();
    assert_eq!(again.cloud.encode().unwrap(), bytes);
}
