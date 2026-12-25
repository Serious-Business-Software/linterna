//! What a phone's browser reports becomes a motion reading: the way down from the angles of `deviceorientation`, the
//! turning from the rates of `devicemotion` and the time between its events.

use runtime::input::{MotionSampler, ScreenTurn};
use web::motion::{WebMotion, screen_turn};

const STILL: [Option<f64>; 3] = [Some(0.0); 3];

fn near(got: [f32; 3], want: [f32; 3]) {
    for (got, want) in got.into_iter().zip(want) {
        assert!((got - want).abs() < 0.01, "{got} is not {want}");
    }
}

fn down(beta: f64, gamma: f64) -> [f32; 3] {
    let mut motion = WebMotion::default();
    motion.orientation(Some(beta), Some(gamma));
    motion.reading().unwrap().down
}

#[test]
fn the_angles_give_the_way_down() {
    near(down(0.0, 0.0), [0.0, 0.0, -1.0]);
    // The W3C page's upright phone is beta 90, whatever gamma is.
    near(down(90.0, 0.0), [0.0, -1.0, 0.0]);
    near(down(90.0, 60.0), [0.0, -1.0, 0.0]);
    near(down(-90.0, 0.0), [0.0, 1.0, 0.0]);
    // Its screen standing upright with the top of the phone to one side is gamma 90: the right side is down.
    near(down(0.0, 90.0), [1.0, 0.0, 0.0]);
    near(down(0.0, -90.0), [-1.0, 0.0, 0.0]);
    near(down(-180.0, 0.0), [0.0, 0.0, 1.0]);
    let half = std::f32::consts::FRAC_1_SQRT_2;
    near(down(45.0, 0.0), [0.0, -half, -half]);
    near(down(0.0, 30.0), [0.5, 0.0, -0.866]);
}

#[test]
fn a_browser_with_no_sensor_gives_nothing() {
    let mut motion = WebMotion::default();
    assert_eq!(motion.reading(), None);
    // A desktop browser reports one event with no angles in it.
    motion.orientation(None, None);
    motion.motion([None; 3], [None; 3], 0.0);
    motion.motion([None; 3], [None; 3], 16.0);
    assert_eq!(motion.reading(), None);
    motion.orientation(Some(f64::NAN), Some(0.0));
    assert_eq!(motion.reading(), None);
}

#[test]
fn turning_is_the_rate_times_the_time_between_events() {
    let mut motion = WebMotion::default();
    motion.orientation(Some(0.0), Some(0.0));
    for n in 0..=50 {
        let rate = [Some(90.0), Some(-20.0), Some(10.0)];
        motion.motion(rate, STILL, f64::from(n) * 10.0);
    }
    let reading = motion.reading().unwrap();
    near(reading.turned, [45.0, -10.0, 5.0]);
    assert!((reading.seconds - 0.5).abs() < 1e-3);
    assert_eq!(motion.reading(), None, "nothing new was reported");
}

#[test]
fn a_gap_a_clock_going_back_and_a_missing_rate_are_not_turns() {
    let mut motion = WebMotion::default();
    motion.orientation(Some(0.0), Some(0.0));
    let rate = [Some(90.0); 3];
    motion.motion(rate, STILL, 0.0);
    motion.motion(rate, STILL, 5000.0);
    motion.motion(rate, STILL, 4000.0);
    motion.motion([None, Some(f64::INFINITY), None], STILL, 4100.0);
    near(motion.reading().unwrap().turned, [0.0; 3]);
}

#[test]
fn the_hardest_push_since_the_last_reading_is_kept_in_g() {
    let mut motion = WebMotion::default();
    motion.orientation(Some(0.0), Some(0.0));
    motion.motion(STILL, [Some(0.0), Some(-19.6133), Some(0.0)], 0.0);
    motion.motion(STILL, [Some(9.80665), None, None], 16.0);
    assert!((motion.reading().unwrap().push - 2.0).abs() < 1e-3);
    motion.orientation(Some(1.0), Some(0.0));
    assert!((motion.reading().unwrap().push - 1.0).abs() < 1e-3);
}

#[test]
fn a_page_that_comes_back_knows_the_way_down_but_has_not_turned() {
    let mut motion = WebMotion::default();
    motion.orientation(Some(90.0), Some(0.0));
    motion.motion([Some(90.0); 3], [Some(50.0); 3], 0.0);
    motion.motion([Some(90.0); 3], [Some(50.0); 3], 100.0);
    motion.rest();
    // A browser reports the angles only when they change, so a phone lying still says nothing new.
    let reading = motion.reading().unwrap();
    near(reading.down, [0.0, -1.0, 0.0]);
    near(reading.turned, [0.0; 3]);
    assert_eq!((reading.push, reading.seconds), (0.0, 0.0));
    motion.motion([Some(90.0); 3], STILL, 200.0);
    near(motion.reading().unwrap().turned, [0.0; 3]);
}

#[test]
fn every_screen_angle_has_its_turn() {
    // `screen.orientation.angle` runs from 0 to 270; the older `window.orientation` says -90 for 270.
    assert_eq!(screen_turn(0), Some(ScreenTurn::None));
    assert_eq!(screen_turn(90), Some(ScreenTurn::Left));
    assert_eq!(screen_turn(180), Some(ScreenTurn::Half));
    assert_eq!(screen_turn(270), Some(ScreenTurn::Right));
    assert_eq!(screen_turn(-90), Some(ScreenTurn::Right));
    assert_eq!(screen_turn(45), None);
}

#[test]
fn a_half_turn_of_the_screen_turns_the_way_down_with_it() {
    let mut sampler = MotionSampler::default();
    let mut motion = WebMotion::default();
    // On its left side with the picture upright, then on its right side.
    for (angle, gamma) in [(90, -90.0), (270, 90.0)] {
        sampler.set_turn(screen_turn(angle).unwrap());
        motion.orientation(Some(0.0), Some(gamma));
        sampler.read(motion.reading().unwrap());
        assert_eq!(sampler.take().unwrap().down, [0, -64, 0], "{angle}");
    }
}
