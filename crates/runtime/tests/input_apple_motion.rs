//! What Core Motion reports becomes a motion reading: the change of attitude between two samples is the turning, and
//! the interface orientation says how the screen is turned. The attitudes and the gravity that goes with each were
//! taken from Core Motion itself on a Mac.

use runtime::input::{AppleMotion, AppleSample, MotionReading, MotionSampler, ScreenTurn};

/// A rotation of `degrees` about a unit axis, as Core Motion gives it: x, y, z, w.
fn about(axis: [f64; 3], degrees: f64) -> [f64; 4] {
    let (sin, cos) = (degrees.to_radians() / 2.0).sin_cos();
    [axis[0] * sin, axis[1] * sin, axis[2] * sin, cos]
}

fn times(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

fn sample(attitude: [f64; 4], timestamp: f64) -> AppleSample {
    AppleSample {
        gravity: [0.0, 0.0, -1.0],
        push: [0.0; 3],
        attitude,
        timestamp,
    }
}

fn near(got: [f32; 3], want: [f32; 3]) {
    for (got, want) in got.into_iter().zip(want) {
        assert!((got - want).abs() < 0.01, "{got} is not {want}");
    }
}

const X: [f64; 3] = [1.0, 0.0, 0.0];
const Y: [f64; 3] = [0.0, 1.0, 0.0];
const Z: [f64; 3] = [0.0, 0.0, 1.0];

#[test]
fn turning_is_about_the_phones_own_axes_however_it_is_held() {
    for held in [about(Z, 90.0), about(X, 90.0), about(Y, -120.0)] {
        for (axis, want) in [
            (X, [10.0, 0.0, 0.0]),
            (Y, [0.0, 10.0, 0.0]),
            (Z, [0.0, 0.0, 10.0]),
        ] {
            let mut motion = AppleMotion::default();
            motion.reading(sample(held, 1.0)).unwrap();
            let next = times(held, about(axis, 10.0));
            let got = motion.reading(sample(next, 1.02)).unwrap();
            near(got.turned, want);
            assert!((got.seconds - 0.02).abs() < 1e-4);
        }
    }
}

#[test]
fn the_same_attitude_with_its_signs_flipped_is_no_turn() {
    let mut motion = AppleMotion::default();
    let held = about(X, 30.0);
    motion.reading(sample(held, 1.0)).unwrap();
    let flipped = held.map(|v| -v);
    near(
        motion.reading(sample(flipped, 1.02)).unwrap().turned,
        [0.0; 3],
    );
}

#[test]
fn the_first_sample_has_a_way_down_and_a_push_and_no_turning() {
    let mut motion = AppleMotion::default();
    let first = AppleSample {
        gravity: [0.0, -1.0, 0.0],
        push: [0.6, 0.0, -0.8],
        attitude: about(X, 90.0),
        timestamp: 5.0,
    };
    let want = MotionReading {
        down: [0.0, -1.0, 0.0],
        turned: [0.0; 3],
        push: 1.0,
        seconds: 0.0,
    };
    assert_eq!(motion.reading(first), Some(want));
}

#[test]
fn a_sample_already_read_is_not_read_again() {
    let mut motion = AppleMotion::default();
    motion.reading(sample(about(X, 0.0), 1.0)).unwrap();
    assert_eq!(motion.reading(sample(about(X, 0.0), 1.0)), None);
    // The last sample before a stop can still be there after the start.
    motion.restart();
    assert_eq!(motion.reading(sample(about(X, 0.0), 1.0)), None);
}

#[test]
fn turning_while_the_sensor_was_off_is_not_reported() {
    let mut motion = AppleMotion::default();
    motion.reading(sample(about(Z, 0.0), 1.0)).unwrap();
    motion.restart();
    near(
        motion.reading(sample(about(Z, 80.0), 1.5)).unwrap().turned,
        [0.0; 3],
    );
    // Nor across a gap no slow frame explains, since the attitude may be measured from a new start.
    near(
        motion.reading(sample(about(Z, 10.0), 9.0)).unwrap().turned,
        [0.0; 3],
    );
    near(
        motion.reading(sample(about(Z, 15.0), 9.1)).unwrap().turned,
        [0.0, 0.0, 5.0],
    );
}

#[test]
fn a_half_turn_of_the_screen_turns_the_way_down_with_no_change_of_window_size() {
    // Lying on its left side the phone's own x axis points up, and the player sees it upright.
    let on_its_side = |x: f32| MotionReading {
        down: [x, 0.0, 0.0],
        seconds: 0.02,
        ..MotionReading::default()
    };
    let mut sampler = MotionSampler::default();
    sampler.set_turn(ScreenTurn::from_interface_orientation(3).unwrap());
    sampler.read(on_its_side(-1.0));
    assert_eq!(sampler.take().unwrap().down, [0, -64, 0]);
    sampler.set_turn(ScreenTurn::from_interface_orientation(4).unwrap());
    sampler.read(on_its_side(1.0));
    assert_eq!(sampler.take().unwrap().down, [0, -64, 0]);
}

#[test]
fn every_interface_orientation_has_its_turn() {
    let turns = [0, 1, 2, 3, 4, 5].map(ScreenTurn::from_interface_orientation);
    assert_eq!(
        turns,
        [
            None,
            Some(ScreenTurn::None),
            Some(ScreenTurn::Half),
            Some(ScreenTurn::Left),
            Some(ScreenTurn::Right),
            None,
        ]
    );
}
