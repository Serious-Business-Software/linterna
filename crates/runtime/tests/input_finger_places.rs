//! The places fingers take in `Inputs::fingers` (PH-7): a finger keeps its place, the next takes the first free one,
//! a quick tap is present for a tick, and a place is empty for a tick between two fingers.

use game::Finger;
use runtime::input::{FingerPlaces, TouchPhase};

/// What each place holds for the next tick, by the finger's x.
fn tick(places: &mut FingerPlaces) -> [Option<i16>; 5] {
    let fingers = places.take(|[x, y]| [x as i16, y as i16]);
    fingers.map(|finger| finger.map(|finger| finger.pos[0]))
}

fn down(places: &mut FingerPlaces, id: u64, x: f32) {
    places.contact(id, TouchPhase::Start, [x, 0.0]);
}

fn up(places: &mut FingerPlaces, id: u64, x: f32) {
    places.contact(id, TouchPhase::End, [x, 0.0]);
}

const EMPTY: [Option<i16>; 5] = [None; 5];

#[test]
fn a_finger_keeps_its_place_and_the_next_takes_the_first_free_one() {
    let mut places = FingerPlaces::default();
    down(&mut places, 7, 70.0);
    down(&mut places, 8, 80.0);
    down(&mut places, 9, 90.0);
    let all = [Some(70), Some(80), Some(90), None, None];
    assert_eq!(tick(&mut places), all);
    up(&mut places, 8, 80.0);
    let gone = [Some(70), None, Some(90), None, None];
    assert_eq!(tick(&mut places), gone);
    down(&mut places, 4, 40.0);
    places.contact(9, TouchPhase::Move, [95.0, 0.0]);
    let back = [Some(70), Some(40), Some(95), None, None];
    assert_eq!(tick(&mut places), back);
    assert_eq!(tick(&mut places), back, "a second tick in the same frame");
}

#[test]
fn a_position_is_mapped_when_the_tick_takes_it() {
    let mut places = FingerPlaces::default();
    places.contact(1, TouchPhase::Start, [200.0, 100.0]);
    let fingers = places.take(|[x, y]| [(x / 2.0) as i16, (y / 2.0) as i16]);
    assert_eq!(fingers[0], Some(Finger { pos: [100, 50] }));
}

#[test]
fn a_tap_between_two_ticks_is_present_for_one() {
    let mut places = FingerPlaces::default();
    down(&mut places, 1, 10.0);
    up(&mut places, 1, 11.0);
    assert_eq!(tick(&mut places)[0], Some(11));
    assert_eq!(tick(&mut places), EMPTY);
}

#[test]
fn a_place_is_empty_for_a_tick_before_another_finger_takes_it() {
    let mut places = FingerPlaces::default();
    down(&mut places, 1, 10.0);
    assert_eq!(tick(&mut places)[0], Some(10));
    // It lifts and lands again between two ticks, and a browser gives it the same number.
    up(&mut places, 1, 10.0);
    down(&mut places, 1, 20.0);
    assert_eq!(tick(&mut places), [None, Some(20), None, None, None]);
}

#[test]
fn two_taps_between_two_ticks_are_both_seen() {
    let mut places = FingerPlaces::default();
    for x in [10.0, 20.0] {
        down(&mut places, 0, x);
        up(&mut places, 0, x);
    }
    assert_eq!(tick(&mut places)[..2], [Some(10), Some(20)]);
    assert_eq!(tick(&mut places), EMPTY);
}

#[test]
fn a_finger_that_finds_only_a_place_just_left_waits_a_tick_for_it() {
    let mut places = FingerPlaces::default();
    for id in 0..5 {
        down(&mut places, id, id as f32);
    }
    let all = [Some(0), Some(1), Some(2), Some(3), Some(4)];
    assert_eq!(tick(&mut places), all);
    up(&mut places, 3, 3.0);
    down(&mut places, 3, 33.0);
    up(&mut places, 3, 33.0);
    let gone = [Some(0), Some(1), Some(2), None, Some(4)];
    assert_eq!(tick(&mut places), gone);
    let tapped = [Some(0), Some(1), Some(2), Some(33), Some(4)];
    assert_eq!(tick(&mut places), tapped, "even a tap is not lost");
    assert_eq!(tick(&mut places), gone);
}

#[test]
fn a_sixth_finger_is_ignored_until_it_lands_again() {
    let mut places = FingerPlaces::default();
    for id in 0..6 {
        down(&mut places, id, id as f32);
    }
    let _ = tick(&mut places);
    up(&mut places, 0, 0.0);
    let _ = tick(&mut places);
    places.contact(5, TouchPhase::Move, [50.0, 0.0]);
    assert_eq!(tick(&mut places)[0], None);
    down(&mut places, 5, 51.0);
    assert_eq!(tick(&mut places)[0], Some(51));
}

#[test]
fn a_canceled_touch_is_gone_at_once() {
    let mut places = FingerPlaces::default();
    down(&mut places, 1, 10.0);
    places.contact(1, TouchPhase::Cancel, [10.0, 0.0]);
    assert_eq!(tick(&mut places), EMPTY, "no tick saw it, so none does");
    down(&mut places, 2, 20.0);
    assert_eq!(tick(&mut places)[0], Some(20));
    places.contact(2, TouchPhase::Cancel, [20.0, 0.0]);
    down(&mut places, 3, 30.0);
    assert_eq!(tick(&mut places), [None, Some(30), None, None, None]);
}

#[test]
fn a_finger_down_when_every_place_is_emptied_stays_out_until_it_lifts() {
    let mut places = FingerPlaces::default();
    down(&mut places, 1, 10.0);
    down(&mut places, 2, 20.0);
    let _ = tick(&mut places);
    places.clear();
    places.contact(1, TouchPhase::Move, [15.0, 0.0]);
    assert_eq!(tick(&mut places), EMPTY);
    up(&mut places, 1, 15.0);
    assert_eq!(tick(&mut places), EMPTY);
    down(&mut places, 1, 16.0);
    assert_eq!(tick(&mut places)[0], Some(16));
}

#[test]
fn a_landing_with_no_lift_before_it_is_a_new_finger() {
    let mut places = FingerPlaces::default();
    down(&mut places, 1, 10.0);
    let _ = tick(&mut places);
    // The host missed the lift.
    down(&mut places, 1, 20.0);
    assert_eq!(tick(&mut places), [None, Some(20), None, None, None]);
}

#[test]
fn a_position_that_is_not_a_number_is_ignored() {
    let mut places = FingerPlaces::default();
    down(&mut places, 1, f32::NAN);
    assert_eq!(tick(&mut places), EMPTY);
    down(&mut places, 1, 10.0);
    places.contact(1, TouchPhase::Move, [f32::INFINITY, 0.0]);
    assert_eq!(tick(&mut places)[0], Some(10));
    up(&mut places, 1, f32::NAN);
    assert_eq!(tick(&mut places), EMPTY, "it still lifts");
}
