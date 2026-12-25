//! `game::touches::Touches` (PH-7): which fingers landed, stayed and lifted this tick, and how far each moved.

use game::touches::{Touch, Touches};
use game::{Finger, HashState, StateHasher};

type Fingers = [Option<Finger>; 5];

const NONE: [usize; 0] = [];

fn fingers<const N: usize>(at: [(usize, [i16; 2]); N]) -> Fingers {
    let mut fingers = Fingers::default();
    for (place, pos) in at {
        fingers[place] = Some(Finger { pos });
    }
    fingers
}

fn places(touches: impl Iterator<Item = Touch>) -> Vec<usize> {
    touches.map(|t| t.place).collect()
}

fn hash_of(value: &Touches) -> fixed::StateHash {
    let mut h = StateHasher::new();
    value.hash(&mut h);
    h.finish()
}

#[test]
fn a_finger_lands_is_held_and_lifts_once_each() {
    let mut touches = Touches::default();
    touches.tick(&fingers([(0, [10, 20])]));
    assert_eq!(places(touches.landed()), [0]);
    assert_eq!(places(touches.held()), [0]);
    assert_eq!(places(touches.lifted()), NONE);
    touches.tick(&fingers([(0, [10, 20])]));
    assert_eq!(places(touches.landed()), NONE);
    assert_eq!(places(touches.held()), [0]);
    touches.tick(&fingers([]));
    assert_eq!(places(touches.held()), NONE);
    assert_eq!(places(touches.lifted()), [0]);
    touches.tick(&fingers([]));
    assert_eq!(places(touches.lifted()), NONE);
    assert_eq!(touches, Touches::default());
}

#[test]
fn a_finger_knows_how_far_it_moved_and_where_it_landed() {
    let mut touches = Touches::default();
    touches.tick(&fingers([(2, [100, 50])]));
    touches.tick(&fingers([(2, [110, 45])]));
    touches.tick(&fingers([(2, [115, 45])]));
    let touch = touches.held().next().unwrap();
    assert_eq!((touch.place, touch.pos), (2, [115, 45]));
    assert_eq!((touch.start, touch.moved), ([100, 50], [5, 0]));
    assert_eq!(touch.travel(), [15, -5]);
    touches.tick(&fingers([]));
    let touch = touches.lifted().next().unwrap();
    assert_eq!((touch.pos, touch.moved), ([115, 45], [0, 0]));
    assert_eq!(touch.travel(), [15, -5]);
}

#[test]
fn fingers_do_not_disturb_each_other() {
    let mut touches = Touches::default();
    touches.tick(&fingers([(0, [0, 0]), (1, [5, 5])]));
    touches.tick(&fingers([(1, [6, 5]), (3, [9, 9])]));
    assert_eq!(places(touches.landed()), [3]);
    assert_eq!(places(touches.held()), [1, 3]);
    assert_eq!(places(touches.lifted()), [0]);
}

#[test]
fn a_landing_inside_a_rectangle_presses_a_button_there() {
    let mut touches = Touches::default();
    touches.tick(&fingers([(0, [100, 100])]));
    let touch = touches.landed().next().unwrap();
    assert!(touch.is_in([100, 100], [50, 20]));
    assert!(!touch.is_in([101, 100], [50, 20]));
    assert!(!touch.is_in([50, 100], [50, 20]), "the far edge is outside");
    assert!(!touch.is_in([100, 100], [0, 0]));
}

#[test]
fn a_leap_across_the_whole_range_does_not_overflow() {
    let mut touches = Touches::default();
    touches.tick(&fingers([(0, [i16::MIN, 0])]));
    touches.tick(&fingers([(0, [i16::MAX, 0])]));
    let touch = touches.held().next().unwrap();
    assert_eq!(touch.moved, [i16::MAX, 0]);
    assert_eq!(touch.travel(), [i16::MAX, 0]);
    assert!(!touch.is_in([i16::MIN, 0], [i16::MAX, 1]));
}

#[test]
fn it_saves_and_hashes_as_state() {
    let mut touches = Touches::default();
    let empty = hash_of(&touches);
    touches.tick(&fingers([(1, [3, 4])]));
    let landed = hash_of(&touches);
    assert_ne!(landed, empty);
    let json = serde_json::to_string(&touches).unwrap();
    let mut loaded: Touches = serde_json::from_str(&json).unwrap();
    assert_eq!(loaded, touches);
    // One finger in two places, and one held rather than landed, are different states.
    touches.tick(&fingers([(1, [3, 4])]));
    assert_ne!(hash_of(&touches), landed);
    loaded.tick(&fingers([(1, [3, 4])]));
    assert_eq!(hash_of(&loaded), hash_of(&touches));
    let mut other = Touches::default();
    other.tick(&fingers([(2, [3, 4])]));
    assert_ne!(hash_of(&other), landed);
}
