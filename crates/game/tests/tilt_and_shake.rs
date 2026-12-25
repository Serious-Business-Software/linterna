//! `game::motion::Tilt` and `Shake` (PH-2): a stick measured from the way the phone was held, and a shake told from a
//! jolt, both saved and hashed as state.

use game::motion::{Motion, Shake, Tilt};
use game::{Fx, HashState, StateHasher};

/// A phone whose way down is `down`.
fn held(down: [i8; 3]) -> Option<Motion> {
    Some(Motion {
        down,
        ..Motion::default()
    })
}

/// A phone being moved at `push` sixteenths of a g.
fn moved(push: u8) -> Option<Motion> {
    Some(Motion {
        down: [0, -64, 0],
        push,
        ..Motion::default()
    })
}

fn close(got: Fx, want: f64) {
    let got = f64::from(got.raw()) / 65536.0;
    assert!((got - want).abs() < 0.03, "{got} is not {want}");
}

fn hash_of<T: HashState>(value: &T) -> fixed::StateHash {
    let mut h = StateHasher::new();
    h.write(value);
    h.finish()
}

#[test]
fn the_stick_is_centred_the_way_the_phone_was_held() {
    // Upright, leaned back 45 degrees and flat on a table.
    for start in [[0, -64, 0], [0, -45, -45], [0, 0, -64]] {
        let mut tilt = Tilt::new(3, 25);
        assert_eq!(tilt.stick(held(start)), [Fx::ZERO; 2], "{start:?}");
        assert_eq!(tilt.stick(held(start)), [Fx::ZERO; 2], "{start:?}");
    }
}

#[test]
fn right_side_down_is_right_and_top_away_is_up() {
    // From leaned back 45 degrees: 14 degrees to each side, halfway between the dead zone and the range.
    let mut tilt = Tilt::new(3, 25);
    tilt.center(held([0, -45, -45]));
    for (down, want) in [
        ([15, -44, -44], [0.5, 0.0]),
        ([-15, -44, -44], [-0.5, 0.0]),
        ([0, -33, -55], [0.5; 2]),
        ([0, -55, -33], [-0.5; 2]),
    ] {
        let [x, y] = tilt.stick(held(down));
        if down[0] == 0 {
            assert_eq!(x, Fx::ZERO, "{down:?}");
            close(y, want[1]);
        } else {
            close(x, want[0]);
            assert_eq!(y, Fx::ZERO, "{down:?}");
        }
    }
    // The same way round when the phone starts flat or upright.
    for (start, right, away) in [
        ([0, 0, -64], [29, 0, -57], [0, 29, -57]),
        ([0, -64, 0], [29, -57, 0], [0, -57, -29]),
    ] {
        tilt.center(held(start));
        assert_eq!(tilt.stick(held(right)), [Fx::ONE, Fx::ZERO], "{start:?}");
        assert_eq!(tilt.stick(held(away)), [Fx::ZERO, Fx::ONE], "{start:?}");
    }
}

#[test]
fn the_stick_stops_at_the_range_and_rests_in_the_dead_zone() {
    let mut tilt = Tilt::new(3, 25);
    tilt.center(held([0, 0, -64]));
    for down in [[3, 0, -64], [-3, 3, -64]] {
        assert_eq!(tilt.stick(held(down)), [Fx::ZERO; 2], "{down:?}");
    }
    assert_eq!(tilt.stick(held([-60, 0, -22]))[0], -Fx::ONE);
    // A range no wider than the dead zone is a switch, not a division by zero.
    let mut switch = Tilt::new(10, 10);
    switch.center(held([0, 0, -64]));
    assert_eq!(switch.stick(held([5, 0, -64]))[0], Fx::ZERO);
    assert_eq!(switch.stick(held([20, 0, -61]))[0], Fx::ONE);
}

#[test]
fn no_reading_is_a_centred_stick_and_a_late_sensor_centres_itself() {
    let mut tilt = Tilt::default();
    tilt.center(None);
    assert_eq!(tilt.stick(None), [Fx::ZERO; 2]);
    // The player gives permission while holding the phone leaned right.
    assert_eq!(tilt.stick(held([30, 0, -56])), [Fx::ZERO; 2]);
    assert!(tilt.stick(held([0, 0, -64]))[0] < Fx::ZERO);
    // Asking to centre with no reading waits for the next one.
    tilt.center(None);
    assert_eq!(tilt.stick(held([0, 0, -64])), [Fx::ZERO; 2]);
    // Free fall has no down.
    assert_eq!(tilt.stick(held([0, 0, 0])), [Fx::ZERO; 2]);
}

#[test]
fn every_way_of_holding_the_phone_gives_a_stick_in_range() {
    let steps = [i8::MIN, -64, -9, 0, 1, 64, i8::MAX];
    let every = || {
        steps
            .into_iter()
            .flat_map(move |x| steps.into_iter().map(move |y| [x, y]))
            .flat_map(move |[x, y]| steps.into_iter().map(move |z| [x, y, z]))
    };
    for start in every() {
        let mut tilt = Tilt::default();
        tilt.center(held(start));
        for down in every() {
            for axis in tilt.stick(held(down)) {
                assert!(axis.abs() <= Fx::ONE, "{start:?} {down:?} {axis:?}");
            }
        }
        assert_eq!(tilt.stick(held(start)), [Fx::ZERO; 2], "{start:?}");
    }
}

/// The ticks at which `shake` reports a shake.
fn shaken(shake: &mut Shake, pushes: impl IntoIterator<Item = u8>) -> Vec<usize> {
    let told = pushes.into_iter().map(|push| shake.step(moved(push)));
    let ticks: Vec<bool> = told.collect();
    (0..ticks.len()).filter(|t| ticks[*t]).collect()
}

#[test]
fn a_shake_is_told_once_and_a_jolt_is_not_a_shake() {
    // Back and forth five times a second: six strong ticks in every twelve pass zero.
    let hard = |ticks: usize| (0..ticks).map(|t| if t % 6 < 4 { 40 } else { 4 });
    let first = shaken(&mut Shake::default(), hard(25));
    assert_eq!(first.len(), 1, "{first:?}");
    assert!((8..20).contains(&first[0]), "{first:?}");
    // Kept up for two seconds it is told again, but not on every tick.
    let long = shaken(&mut Shake::default(), hard(120));
    assert!((2..=4).contains(&long.len()), "{long:?}");
    assert!(long.windows(2).all(|w| w[1] - w[0] >= 30), "{long:?}");

    // Set down on a table, walked with, and knocked once a second.
    let knocked = (0..600).map(|t| if t % 60 < 3 { 255 } else { 2 });
    assert!(shaken(&mut Shake::default(), knocked).is_empty());
    assert!(shaken(&mut Shake::default(), (0..600).map(|_| 10)).is_empty());
    let mut none = Shake::default();
    assert!((0..100).all(|_| !none.step(None)));
}

#[test]
fn both_save_load_and_hash() {
    let (mut tilt, mut shake) = (Tilt::default(), Shake::default());
    let fresh = (hash_of(&tilt), hash_of(&shake));
    tilt.center(held([5, -40, -40]));
    shake.step(moved(90));
    assert_ne!(hash_of(&tilt), fresh.0);
    assert_ne!(hash_of(&shake), fresh.1);
    let tilt_back: Tilt = serde_json::from_str(&serde_json::to_string(&tilt).unwrap()).unwrap();
    let shake_back: Shake = serde_json::from_str(&serde_json::to_string(&shake).unwrap()).unwrap();
    assert_eq!((&tilt_back, &shake_back), (&tilt, &shake));
    assert_eq!(hash_of(&tilt_back), hash_of(&tilt));
    assert_eq!(hash_of(&shake_back), hash_of(&shake));
}
