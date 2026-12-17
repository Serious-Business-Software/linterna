//! Skeletal animation contract test 7 (rule 8): linear, stepped and Bezier curves at and between keys, before the
//! first and after the last; Bezier edge cases stay monotonic in time.

use skel::conformance::layered;
use skel::curve::{bake, sample};
use skel::{Bezier, Curve, Key, Timeline};

fn key(time_us: u32, value: i64, curve: Curve) -> Key {
    Key {
        time_us,
        value,
        curve,
    }
}

fn bezier(start: (u32, i64), control: [(u32, i64); 2], end: (u32, i64)) -> Curve {
    Curve::Bezier(Box::new(Bezier {
        control,
        baked: bake(start, control, end),
    }))
}

#[test]
fn linear_and_stepped() {
    let keys = [
        key(10, 0, Curve::Linear),
        key(110, 1000, Curve::Stepped),
        key(210, -1000, Curve::Linear),
    ];
    assert_eq!(sample(&keys, 0), Some(0), "before the first key");
    assert_eq!(sample(&keys, 10), Some(0));
    assert_eq!(sample(&keys, 60), Some(500));
    assert_eq!(sample(&keys, 61), Some(510));
    assert_eq!(sample(&keys, 109), Some(990));
    assert_eq!(sample(&keys, 110), Some(1000));
    assert_eq!(sample(&keys, 209), Some(1000), "stepped holds");
    assert_eq!(sample(&keys, 210), Some(-1000));
    assert_eq!(sample(&keys, u32::MAX), Some(-1000), "after the last key");
    assert_eq!(sample(&[], 5), None);
    let down = [key(0, 0, Curve::Linear), key(3, -10, Curve::Linear)];
    assert_eq!(sample(&down, 1), Some(-4), "floors");
}

#[test]
fn bezier_on_the_line_is_linear() {
    // Microsecond times, as files hold them; a third of the way and two thirds put the controls on the line.
    let curve = bezier(
        (0, 0),
        [(100_000, 3_000), (200_000, 6_000)],
        (300_000, 9_000),
    );
    let keys = [key(0, 0, curve), key(300_000, 9_000, Curve::Linear)];
    let line = [key(0, 0, Curve::Linear), key(300_000, 9_000, Curve::Linear)];
    for t in (0..=300_000).step_by(997) {
        let (b, l) = (sample(&keys, t).expect("b"), sample(&line, t).expect("l"));
        assert!((b - l).abs() <= 1, "t {t}: {b} vs {l}");
    }
}

#[test]
fn bezier_overshoots_and_equal_values() {
    let curve = bezier((0, 0), [(100, 6000), (200, 6000)], (300, 3000));
    let keys = [key(0, 0, curve), key(300, 3000, Curve::Linear)];
    assert_eq!(
        sample(&keys, 150),
        Some(4875),
        "(3*6000 + 3*6000 + 3000) / 8"
    );
    let max = (0..300)
        .filter_map(|t| sample(&keys, t))
        .max()
        .expect("values");
    assert!(max > 3000, "overshoots the next key");
    let s = bezier((0, 500), [(100, 900), (200, 100)], (300, 500));
    let keys = [key(0, 500, s), key(300, 500, Curve::Linear)];
    assert_eq!(sample(&keys, 150), Some(500));
    assert!(sample(&keys, 50).expect("v") > 500);
    assert!(sample(&keys, 250).expect("v") < 500);
}

#[test]
fn bezier_points_are_exact_and_monotonic() {
    let baked = bake((0, 0), [(0, 4096), (4096, 0)], (4096, 4096));
    // k = 8: (512*0 + 3*64*8*4096 + 3*8*64*0 + 512*4096) / 4096 in value; time the mirror image.
    assert_eq!(baked[7], (2048, 2048));
    let wild = bake((100, 0), [(500, 10), (-1i64 as u32 / 2, 20)], (200, 30));
    let wild_back = bake((100, 0), [(250, 10), (50, 20)], (200, 30));
    for points in [wild, wild_back] {
        assert!(points.windows(2).all(|w| w[0].0 <= w[1].0), "{points:?}");
        assert!(
            points.iter().all(|p| (100..=200).contains(&p.0)),
            "{points:?}"
        );
    }
    let keys = [
        key(
            100,
            0,
            Curve::Bezier(Box::new(Bezier {
                control: [(250, 10), (50, 20)],
                baked: wild_back,
            })),
        ),
        key(200, 30, Curve::Linear),
    ];
    for t in 90..=210 {
        let v = sample(&keys, t).expect("value");
        assert!((-100..=100).contains(&v), "t {t}: {v}");
    }
}

#[test]
fn loading_bakes_every_bezier() {
    let data = layered();
    let walk = &data.animations[data.animation("walk").expect("walk").index()];
    let Timeline::Bone { keys, .. } = &walk.timelines[2] else {
        panic!("hip y")
    };
    let Curve::Bezier(b) = &keys[0].curve else {
        panic!("bezier")
    };
    assert_eq!(b.baked, bake((0, 0), b.control, (500_000, 0)));
    assert!(b.baked.iter().any(|p| p.1 != 0));
}
