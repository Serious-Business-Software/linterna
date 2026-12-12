//! The middle and end of Teatime: Ivy takes the tin in the parlour, comes home, and after the last line the scene
//! ends; Action on the end starts it again from the top.

use linterna::game::session::Session;
use linterna::prelude::*;
use teatime::script::{HOME, TIN};
use teatime::{Room, Teatime, TeatimeConfig};

fn input(axis: i8, action: bool) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].axis = [axis, 0];
    inputs.players[0].buttons = if action { buttons::ACTION } else { 0 };
    inputs
}

/// Taps Action every other tick until no box is open.
fn read(s: &mut Session<Teatime>) {
    while !s.state().talk.is_empty() || s.state().transition.is_some() {
        let tick = s.tick_index();
        s.step(&input(0, tick.is_multiple_of(2)));
    }
}

/// Walks one way until a transition starts and finishes.
fn through_door(s: &mut Session<Teatime>, axis: i8) {
    while s.state().transition.is_none() {
        s.step(&input(axis, false));
    }
    while s.state().transition.is_some() {
        s.step(&input(0, false));
    }
}

#[test]
fn ivy_takes_the_tin_home_and_the_scene_ends_then_restarts() {
    let mut s = Session::<Teatime>::new(TeatimeConfig::default(), 1, 60).unwrap();
    let start = s.hash();
    read(&mut s);
    through_door(&mut s, 1);
    assert_eq!(s.state().room, Room::Parlour);
    s.step(&input(0, true));
    assert!(!s.state().has_tin, "the tin is out of reach from the door");
    s.step(&input(0, false));
    while s.state().x < teatime::TIN_X - teatime::TIN_REACH {
        s.step(&input(1, false));
    }
    s.step(&input(0, true));
    assert!(s.state().has_tin);
    assert_eq!(s.state().talk, TIN.to_vec());
    read(&mut s);
    through_door(&mut s, -1);
    assert_eq!(s.state().room, Room::Kitchen);
    assert_eq!(s.state().talk, HOME.to_vec());
    read(&mut s);
    assert!(s.state().ended);
    let tree = UiTree::of::<Teatime>(s.state());
    assert!(!tree.widgets().is_empty(), "the end card shows");
    s.step(&input(1, false));
    assert!(s.state().ended, "walking does nothing at the end");
    s.step(&input(0, true));
    assert!(!s.state().ended);
    assert_eq!(s.state().talk, teatime::script::OPENING.to_vec());
    assert_eq!(s.state().now, 0, "Action on the end starts over");
    assert_ne!(s.hash(), start, "the button edge is part of the state");
    s.step(&input(0, true));
    assert!(
        !s.state().writer.skipped,
        "holding Action on does not skip the first line"
    );
}
