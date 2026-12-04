//! Shared contact gesture rules for tap, drag, and pinch.

use runtime::input::{GestureSample, Gestures, TouchPhase};

const NONE: GestureSample = GestureSample {
    tap: false,
    drag: [0, 0],
    pinch: 0,
};

#[test]
fn tap_needs_a_short_contact_inside_the_letterbox() {
    let mut gestures = Gestures::new([1280, 800]);
    gestures.contact(1, TouchPhase::Start, [640., 20.]);
    gestures.contact(1, TouchPhase::End, [640., 20.]);
    assert_eq!(gestures.sample(), NONE);

    gestures.contact(2, TouchPhase::Start, [640., 400.]);
    gestures.contact(2, TouchPhase::End, [640., 400.]);
    assert!(gestures.sample().tap);
    assert!(!gestures.sample().tap);

    gestures.contact(3, TouchPhase::Start, [640., 400.]);
    for _ in 0..12 {
        gestures.sample();
    }
    gestures.contact(3, TouchPhase::End, [640., 400.]);
    assert!(gestures.sample().tap);

    gestures.contact(4, TouchPhase::Start, [640., 400.]);
    for _ in 0..13 {
        gestures.sample();
    }
    gestures.contact(4, TouchPhase::End, [640., 400.]);
    assert!(!gestures.sample().tap);
}

#[test]
fn drag_latches_past_eight_pixels_with_positive_y_up() {
    let mut gestures = Gestures::new([1280, 720]);
    gestures.contact(7, TouchPhase::Start, [100., 100.]);
    gestures.contact(7, TouchPhase::Move, [106., 106.]);
    assert_eq!(gestures.sample(), NONE);
    gestures.contact(7, TouchPhase::Move, [109., 91.]);
    assert_eq!(gestures.sample().drag, [1, 1]);
    gestures.contact(7, TouchPhase::Move, [91., 109.]);
    assert_eq!(gestures.sample().drag, [-1, -1]);
    gestures.contact(7, TouchPhase::Move, [100., 100.]);
    assert_eq!(gestures.sample().drag, [0, 0]);
    gestures.contact(7, TouchPhase::End, [100., 100.]);
    assert!(!gestures.sample().tap);

    gestures.contact(8, TouchPhase::Start, [100., 100.]);
    gestures.contact(8, TouchPhase::Move, [108., 100.]);
    gestures.contact(8, TouchPhase::End, [108., 100.]);
    assert!(gestures.sample().tap);
}

#[test]
fn second_contact_pinches_and_suppresses_tap_and_drag() {
    let mut gestures = Gestures::new([1280, 720]);
    gestures.contact(1, TouchPhase::Start, [100., 100.]);
    gestures.contact(1, TouchPhase::Move, [120., 100.]);
    gestures.contact(2, TouchPhase::Start, [200., 100.]);
    assert_eq!(gestures.sample(), NONE);
    gestures.contact(1, TouchPhase::Move, [127., 100.]);
    assert_eq!(gestures.sample(), NONE);
    gestures.contact(1, TouchPhase::Move, [128., 100.]);
    assert_eq!(gestures.sample().pinch, -1);
    gestures.contact(1, TouchPhase::Move, [120., 100.]);
    assert_eq!(gestures.sample().pinch, 1);
    gestures.contact(1, TouchPhase::End, [120., 100.]);
    assert_eq!(gestures.sample(), NONE);
    gestures.contact(2, TouchPhase::End, [120., 100.]);
    assert!(!gestures.sample().tap);
}

#[test]
fn extra_contacts_are_ignored() {
    let mut gestures = Gestures::new([1280, 720]);
    gestures.contact(1, TouchPhase::Start, [100., 100.]);
    gestures.contact(2, TouchPhase::Start, [200., 100.]);
    gestures.contact(3, TouchPhase::Start, [300., 100.]);
    gestures.contact(3, TouchPhase::Move, [400., 100.]);
    gestures.contact(3, TouchPhase::End, [400., 100.]);
    assert_eq!(gestures.sample(), NONE);
    gestures.contact(1, TouchPhase::Move, [108., 100.]);
    assert_eq!(gestures.sample().pinch, -1);
}

#[test]
fn cancel_and_reset_drop_pending_gestures() {
    let mut gestures = Gestures::new([1280, 720]);
    gestures.contact(1, TouchPhase::Start, [100., 100.]);
    gestures.contact(1, TouchPhase::End, [100., 100.]);
    gestures.contact(2, TouchPhase::Cancel, [100., 100.]);
    assert_eq!(gestures.sample(), NONE);

    gestures.contact(3, TouchPhase::Start, [100., 100.]);
    gestures.contact(3, TouchPhase::Move, [120., 100.]);
    gestures.reset([640, 480]);
    assert_eq!(gestures.sample(), NONE);
    gestures.contact(3, TouchPhase::End, [120., 100.]);
    assert_eq!(gestures.sample(), NONE);

    gestures.contact(4, TouchPhase::Start, [100., 100.]);
    gestures.contact(4, TouchPhase::End, [100., 100.]);
    gestures.reset([1280, 720]);
    assert_eq!(gestures.sample(), NONE);
}
