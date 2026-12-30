//! The shapes of a blob move smoothly between two ticks, and a box holds all of them.

use fixed::{Fx, Vec3Fx};
use game::d3::Blob3;
use render_core::blob3d::BlobShape3d;

fn mm(n: i32) -> Fx {
    Fx::ratio(n, 1000)
}

#[test]
fn shapes_move_from_one_tick_to_the_next() {
    let at = |x: i32, r: i32| {
        let mut blob = Blob3::new(mm(200));
        blob.ball(Vec3Fx::new(mm(x), Fx::ZERO, Fx::ZERO), mm(r), 0)
            .unwrap();
        blob
    };
    let (before, now) = (at(0, 500), at(1000, 1000));
    let half = BlobShape3d::between(&before, &now, 0.5);
    let around = half.around().unwrap();
    assert!((around.middle[0] - 0.5).abs() < 1e-3 && (around.half[0] - 0.75).abs() < 1e-3);
    assert_eq!(
        BlobShape3d::between(&before, &before, 0.37),
        BlobShape3d::new(&before)
    );
    // Another number of parts cannot be told apart, so the later shape shows.
    let mut split = now.clone();
    split.ball(Vec3Fx::ZERO, mm(100), 0).unwrap();
    assert_eq!(
        BlobShape3d::between(&before, &split, 0.5),
        BlobShape3d::new(&split)
    );
}

#[test]
fn the_box_grows_with_what_melts_outward() {
    let around = |balls: u32| {
        let mut heap = Blob3::new(Fx::ONE);
        for _ in 0..balls {
            heap.ball(Vec3Fx::ZERO, Fx::ONE, 0).unwrap();
        }
        Some(BlobShape3d::new(&heap).around()?.half[0])
    };
    assert_eq!(
        [0, 1, 2, 3, 32].map(around),
        [None, Some(1.0), Some(1.25), Some(1.5), Some(2.0)]
    );
}
