//! What Android's sensors report becomes a motion reading: gravity turned over, the gyroscope added up by its own
//! clock, and the accelerometer alone where a phone has no gravity sensor.

use runtime::input::{AndroidMotion, AndroidSample, AndroidSensor, MotionSampler, ScreenTurn};

const G: f32 = 9.80665;
/// Sixty samples a second, in nanoseconds.
const STEP: i64 = 16_666_667;

fn sample(sensor: AndroidSensor, values: [f32; 3], nanos: i64) -> AndroidSample {
    AndroidSample {
        sensor,
        values,
        nanos,
    }
}

fn near(got: [f32; 3], want: [f32; 3]) {
    for (got, want) in got.into_iter().zip(want) {
        assert!((got - want).abs() < 0.02, "{got} is not {want}");
    }
}

#[test]
fn gravity_is_turned_over_because_android_reports_the_push_of_the_table() {
    let mut motion = AndroidMotion::default();
    assert_eq!(motion.reading(), None);
    motion.sample(sample(AndroidSensor::Gravity, [0.0, 0.0, G], 0));
    near(motion.reading().unwrap().down, [0.0, 0.0, -1.0]);
    assert_eq!(motion.reading(), None, "nothing new was reported");
    motion.sample(sample(AndroidSensor::Gravity, [0.0, G, 0.0], STEP));
    near(motion.reading().unwrap().down, [0.0, -1.0, 0.0]);
}

#[test]
fn turning_is_added_up_by_the_sensors_own_clock() {
    let mut motion = AndroidMotion::default();
    motion.sample(sample(AndroidSensor::Gravity, [0.0, 0.0, G], 0));
    // A quarter turn a second about y, reported late and all at once.
    let rate = [0.0, std::f32::consts::FRAC_PI_2, 0.0];
    for n in 0..=30 {
        motion.sample(sample(AndroidSensor::Gyroscope, rate, n * STEP));
    }
    let reading = motion.reading().unwrap();
    near(reading.turned, [0.0, 45.0, 0.0]);
    assert!((reading.seconds - 0.5).abs() < 1e-3);
    motion.sample(sample(AndroidSensor::Gravity, [0.0, 0.0, G], 31 * STEP));
    near(motion.reading().unwrap().turned, [0.0; 3]);
}

#[test]
fn a_gap_in_the_gyroscope_is_not_a_turn() {
    let mut motion = AndroidMotion::default();
    motion.sample(sample(AndroidSensor::Gravity, [0.0, 0.0, G], 0));
    motion.sample(sample(AndroidSensor::Gyroscope, [1.0; 3], 0));
    motion.sample(sample(AndroidSensor::Gyroscope, [1.0; 3], 5_000_000_000));
    motion.sample(sample(AndroidSensor::Gyroscope, [1.0; 3], 4_000_000_000));
    near(motion.reading().unwrap().turned, [0.0; 3]);
}

#[test]
fn the_hardest_push_since_the_last_reading_counts() {
    let mut motion = AndroidMotion::default();
    motion.sample(sample(AndroidSensor::Gravity, [0.0, 0.0, G], 0));
    motion.sample(sample(
        AndroidSensor::LinearAcceleration,
        [0.0, 2.0 * G, 0.0],
        1,
    ));
    motion.sample(sample(
        AndroidSensor::LinearAcceleration,
        [0.0, 0.0, 0.0],
        2,
    ));
    assert!((motion.reading().unwrap().push - 2.0).abs() < 1e-3);
    motion.sample(sample(AndroidSensor::LinearAcceleration, [0.0, 0.0, G], 3));
    assert!((motion.reading().unwrap().push - 1.0).abs() < 1e-3);
}

#[test]
fn a_phone_with_only_an_accelerometer_still_has_a_way_down_and_a_push() {
    let mut motion = AndroidMotion::default();
    let accelerometer = AndroidSensor::Accelerometer;
    motion.sample(sample(accelerometer, [0.0, 0.0, G], 0));
    near(motion.reading().unwrap().down, [0.0, 0.0, -1.0]);
    // One jolt is a push and hardly moves the way down.
    motion.sample(sample(accelerometer, [2.0 * G, 0.0, G], STEP));
    let jolt = motion.reading().unwrap();
    assert!(jolt.push > 1.5 && jolt.down[0].abs() < 0.2, "{jolt:?}");
    near(jolt.turned, [0.0; 3]);
    // Held another way for a second, the way down has followed.
    for n in 2..62 {
        motion.sample(sample(accelerometer, [0.0, G, 0.0], n * STEP));
    }
    let held = motion.reading().unwrap();
    assert!(
        held.down[1] < -0.95 && held.down[2].abs() < 0.05,
        "{held:?}"
    );
}

#[test]
fn every_display_rotation_has_its_turn_and_a_half_turn_needs_no_new_window_size() {
    let turns = [-1, 0, 1, 2, 3, 4].map(ScreenTurn::from_display_rotation);
    assert_eq!(
        turns,
        [
            None,
            Some(ScreenTurn::None),
            Some(ScreenTurn::Left),
            Some(ScreenTurn::Half),
            Some(ScreenTurn::Right),
            None,
        ]
    );
    let mut sampler = MotionSampler::default();
    // Turned to the left, the phone's right side is up; turned to the right, its left side is.
    for (rotation, up) in [(1, G), (3, -G)] {
        let mut motion = AndroidMotion::default();
        motion.sample(sample(AndroidSensor::Gravity, [up, 0.0, 0.0], 0));
        sampler.set_turn(ScreenTurn::from_display_rotation(rotation).unwrap());
        sampler.read(motion.reading().unwrap());
        assert_eq!(sampler.take().unwrap().down, [0, -64, 0]);
    }
}

#[test]
fn a_frame_with_no_new_push_repeats_the_latest() {
    let mut motion = AndroidMotion::default();
    motion.sample(sample(
        AndroidSensor::LinearAcceleration,
        [3.0 * G, 0.0, 0.0],
        0,
    ));
    motion.sample(sample(AndroidSensor::LinearAcceleration, [G, 0.0, 0.0], 1));
    motion.sample(sample(AndroidSensor::Gravity, [0.0, 0.0, G], 1));
    assert!((motion.reading().unwrap().push - 3.0).abs() < 1e-3);
    motion.sample(sample(AndroidSensor::Gravity, [0.0, 0.0, G], 2));
    assert!((motion.reading().unwrap().push - 1.0).abs() < 1e-3);
}
