//! A cloud can be turned about the axis that points up and moved, so that it lies over a model.

use assets3d::{SPLATS_IN_BLOCK, Splat3d, SplatCloudAsset3d};
use devtools::splat_convert::{SplatPlacing, SplatSettings, SplatUp, convert, convert_placed};
use devtools::splat_ply::PlySplat;

/// Splats 1 to 4 units along x, each long along x, wide along y and thin along z.
fn row() -> Vec<PlySplat> {
    let one = |i: u8| PlySplat {
        pos: [f32::from(i), 0.5, 0.0],
        harmonic: [f32::from(i) * 0.2; 3],
        opacity: 5.0,
        log_size: [-1.0, -3.0, -5.0],
        turn: [1.0, 0.0, 0.0, 0.0],
    };
    (1..5).map(one).collect()
}

fn settings(up: SplatUp) -> SplatSettings {
    SplatSettings {
        up,
        ..SplatSettings::default()
    }
}

fn placed(turn: f64, shift: [f64; 3]) -> SplatCloudAsset3d {
    let to = SplatPlacing { turn, shift };
    convert_placed(&row(), &settings(SplatUp::Y), &to)
        .unwrap()
        .cloud
}

/// The places of the splats in the order of their colour, and the way that the long side of the first lies.
fn lies(cloud: &SplatCloudAsset3d) -> (Vec<[f32; 3]>, [f32; 3]) {
    let mut all: Vec<(usize, &Splat3d)> = cloud.splats.iter().enumerate().collect();
    all.sort_by_key(|(_, s)| s.color);
    let place = |(i, s): &(usize, &Splat3d)| {
        let block = cloud.blocks[i / SPLATS_IN_BLOCK];
        let step = f32::from_bits(block.step);
        [0, 1, 2].map(|n| f32::from_bits(block.origin[n]) + step * f32::from(s.place[n]))
    };
    let s = all[0].1;
    let mut q = [0.0f32; 4];
    let kept = (0..4).filter(|&n| n != usize::from(s.left_out)).zip(s.turn);
    kept.for_each(|(n, v)| q[n] = (f32::from(v) - 128.0) / 127.0 * 0.5f32.sqrt());
    q[usize::from(s.left_out)] = (1.0 - q.iter().map(|v| v * v).sum::<f32>()).sqrt();
    let [x, y, z, w] = q;
    let long = [
        1.0 - 2.0 * (y * y + z * z),
        2.0 * (x * y + z * w),
        2.0 * (x * z - y * w),
    ];
    (all.iter().map(place).collect(), long)
}

fn near(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.02)
}

#[test]
fn a_turn_goes_to_the_left_seen_from_above_and_then_it_is_moved() {
    let half = 0.5f32.sqrt();
    // Where +x goes.
    let ways = [
        (0.0, [1.0, 0.0, 0.0]),
        (45.0, [half, 0.0, -half]),
        (90.0, [0.0, 0.0, -1.0]),
        (180.0, [-1.0, 0.0, 0.0]),
        (-90.0, [0.0, 0.0, 1.0]),
        (270.0, [0.0, 0.0, 1.0]),
        (30.0, [0.75f32.sqrt(), 0.0, -0.5]),
        (360.0, [1.0, 0.0, 0.0]),
    ];
    for (turn, [x, _, z]) in ways {
        let (places, long) = lies(&placed(turn, [10.0, 2.0, -3.0]));
        for (i, p) in (1u8..).zip(places) {
            let far = f32::from(i);
            assert!(
                near(p, [10.0 + far * x, 2.5, -3.0 + far * z]),
                "{turn}: {p:?}"
            );
        }
        let same = near(long, [x, 0.0, z]) || near(long, [-x, 0.0, -z]);
        assert!(same, "{turn}: {long:?}");
    }
}

#[test]
fn it_is_turned_after_the_axes_of_the_file() {
    for up in [SplatUp::MinusY, SplatUp::Z] {
        let to = SplatPlacing {
            turn: 90.0,
            shift: [0.0; 3],
        };
        let there = convert_placed(&row(), &settings(up), &to).unwrap().cloud;
        let before = convert(&row(), &settings(up)).unwrap().cloud;
        let ((before, _), (after, _)) = (lies(&before), lies(&there));
        for ([x, y, z], after) in before.into_iter().zip(after) {
            assert!(near(after, [z, y, -x]), "{up:?}");
        }
    }
}

#[test]
fn a_cloud_that_stays_has_the_bytes_that_it_had() {
    let set = settings(SplatUp::MinusY);
    let plain = convert(&row(), &set).unwrap();
    let to = SplatPlacing::default();
    let still = convert_placed(&row(), &set, &to).unwrap();
    assert_eq!(plain.cloud.encode().unwrap(), still.cloud.encode().unwrap());
    assert_eq!(plain.bounds, still.bounds);
    // Zeros of the file that `up` turned over are written as -0, as in packs made before there was a turn.
    let flat: Vec<PlySplat> = row()
        .into_iter()
        .map(|s| PlySplat {
            pos: [s.pos[0], 0.0, 0.0],
            ..s
        })
        .collect();
    let origin = convert(&flat, &set).unwrap().cloud.blocks[0].origin;
    assert_eq!(origin, [1.0f32, -0.0, -0.0].map(f32::to_bits));
}

#[test]
fn what_makes_no_sense_is_refused() {
    let tries = [
        (400.0, 0.0, "turn"),
        (f64::NAN, 0.0, "turn"),
        (0.0, 20_000.0, "move"),
        (0.0, f64::INFINITY, "move"),
    ];
    for (turn, x, name) in tries {
        let to = SplatPlacing {
            turn,
            shift: [x, 0.0, 0.0],
        };
        let found = convert_placed(&row(), &settings(SplatUp::Y), &to);
        assert!(found.unwrap_err().to_string().starts_with(name));
    }
}
