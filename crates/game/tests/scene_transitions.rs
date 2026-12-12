//! QW-5b: a scene transition's cover rises from its start, is whole from the swap tick through the hold, falls to
//! nothing, swaps once, saturates near the end of time, round-trips through JSON and the state hash, and yields the
//! Final-stage post pass only while something is covered.

use fixed::Fx;
use game::render::{PostPass, TransitionShape, WipeFrom};
use game::transition::{HOLD, SCREEN_CENTER, ScreenTransition};
use game::{HashState, Rgba, StateHasher};

const BLACK: Rgba = Rgba::new(0, 0, 0, 255);

fn hash(t: &ScreenTransition) -> fixed::StateHash {
    let mut h = StateHasher::new();
    t.hash(&mut h);
    h.finish()
}

#[test]
fn the_cover_rises_holds_and_falls() {
    let t = ScreenTransition::new(TransitionShape::Fade, BLACK, 100, 4);
    assert_eq!((t.half, t.hold, t.center), (4, HOLD, SCREEN_CENTER));
    let at = |now| t.coverage(now);
    assert_eq!(at(0), Fx::ZERO);
    assert_eq!(at(99), Fx::ZERO);
    assert_eq!(at(100), Fx::ZERO);
    assert_eq!(at(101), Fx::ratio(1, 4));
    assert_eq!(at(102), Fx::ratio(1, 2));
    assert_eq!(at(103), Fx::ratio(3, 4));
    for now in 104..=106 {
        assert_eq!(at(now), Fx::ONE, "covered at {now}");
    }
    assert_eq!(at(107), Fx::ratio(3, 4));
    assert_eq!(at(109), Fx::ratio(1, 4));
    assert_eq!(at(110), Fx::ZERO);
    assert_eq!(at(5000), Fx::ZERO);
    assert_eq!((t.swap_tick(), t.end_tick()), (104, 110));
}

#[test]
fn the_swap_is_due_on_exactly_one_tick_and_done_follows_the_end() {
    let t = ScreenTransition::new(TransitionShape::Iris, BLACK, 10, 3).hold(0);
    let swaps: Vec<u32> = (0..100).filter(|&now| t.swap_due(now)).collect();
    assert_eq!(swaps, vec![13]);
    assert_eq!(t.coverage(13), Fx::ONE);
    assert_eq!(t.coverage(14), Fx::ratio(2, 3));
    assert!(!t.done(15) && t.done(16) && t.done(17));
    let held = t.hold(5);
    assert!((13..=18).all(|now| held.coverage(now) == Fx::ONE));
    assert_eq!(held.end_tick(), 21);
}

#[test]
fn a_zero_half_is_one_tick() {
    let t = ScreenTransition::new(TransitionShape::Fade, BLACK, 0, 0);
    assert_eq!(t.half, 1);
    assert_eq!(t.coverage(1), Fx::ONE);
}

#[test]
fn ticks_near_the_end_of_time_saturate() {
    let t = ScreenTransition::new(TransitionShape::Fade, BLACK, u32::MAX - 3, 10);
    assert_eq!(t.swap_tick(), u32::MAX);
    assert_eq!(t.end_tick(), u32::MAX);
    assert_eq!(t.coverage(u32::MAX - 3), Fx::ZERO);
    assert_eq!(t.coverage(u32::MAX - 1), Fx::ratio(2, 10));
    assert!(t.done(u32::MAX));
    let long = ScreenTransition::new(TransitionShape::Fade, BLACK, 0, u32::MAX);
    assert_eq!(long.coverage(u32::MAX / 2), Fx(32767));
}

#[test]
fn the_post_pass_is_there_only_while_something_is_covered() {
    let t = ScreenTransition::new(
        TransitionShape::Wipe(WipeFrom::Top),
        Rgba::new(9, 8, 7, 200),
        0,
        2,
    )
    .center([-5, 900]);
    assert_eq!(t.post(0), None);
    assert_eq!(
        t.post(1),
        Some(PostPass::Transition {
            shape: TransitionShape::Wipe(WipeFrom::Top),
            coverage: Fx::ratio(1, 2),
            center: [-5, 900],
            color: Rgba::new(9, 8, 7, 200),
        })
    );
    assert_eq!(t.post(t.end_tick()), None);
}

#[test]
fn it_round_trips_and_every_field_reaches_the_hash() {
    let t =
        ScreenTransition::new(TransitionShape::Wipe(WipeFrom::Right), BLACK, 7, 12).center([1, 2]);
    let json = serde_json::to_string(&t).unwrap();
    assert!(json.contains("\"wipe\":\"right\""), "{json}");
    let back: ScreenTransition = serde_json::from_str(&json).unwrap();
    assert_eq!(back, t);
    assert_eq!(hash(&back), hash(&t));
    let changed = [
        ScreenTransition {
            shape: TransitionShape::Wipe(WipeFrom::Left),
            ..t
        },
        ScreenTransition {
            shape: TransitionShape::Iris,
            ..t
        },
        ScreenTransition {
            color: Rgba::new(0, 0, 0, 254),
            ..t
        },
        t.center([1, 3]),
        ScreenTransition { start: 8, ..t },
        ScreenTransition { half: 13, ..t },
        t.hold(3),
    ];
    for other in changed {
        assert_ne!(hash(&other), hash(&t), "{other:?}");
    }
}
