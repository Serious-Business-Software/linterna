//! Teatime's two rooms: Ivy walks to the kitchen door, an iris closes on it and the parlour opens on its swap tick;
//! the way back fades. Walls hold Ivy in, and the cover is drawn as a post pass only while it covers.

use linterna::game::session::Session;
use linterna::prelude::*;
use teatime::{DOOR_X, Room, Teatime, TeatimeConfig, WALL_X};

fn input(axis: i8, action: bool) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].axis = [axis, 0];
    inputs.players[0].buttons = if action { buttons::ACTION } else { 0 };
    inputs
}

/// A session past the opening conversation, free to walk.
fn walking() -> Session<Teatime> {
    let mut s = Session::<Teatime>::new(TeatimeConfig::default(), 1, 60).unwrap();
    while !s.state().talk.is_empty() {
        let tick = s.tick_index();
        s.step(&input(0, tick.is_multiple_of(2)));
    }
    s
}

fn post(state: &teatime::TeatimeState) -> Option<PostPass> {
    let mut plan = RenderPlan::default();
    <Teatime as Game>::render(state, &mut plan);
    plan.passes(PostStage::Final).last().cloned()
}

#[test]
fn walking_into_the_kitchen_door_irises_into_the_parlour() {
    let mut s = walking();
    let mut guard = 0;
    while s.state().transition.is_none() {
        s.step(&input(1, false));
        guard += 1;
        assert!(guard < 400, "Ivy never reached the door");
    }
    let state = s.state();
    assert!(state.x >= DOOR_X);
    let cover = state.transition.as_ref().unwrap();
    assert_eq!(cover.to, Room::Parlour);
    assert!(matches!(cover.cover.shape, TransitionShape::Iris));
    assert_eq!(
        cover.cover.center,
        [1192, 320],
        "the iris closes on the door, in virtual pixels"
    );
    let swap = cover.cover.swap_tick();
    while s.state().now < swap {
        assert_eq!(
            s.state().room,
            Room::Kitchen,
            "the room changes only on the swap tick"
        );
        s.step(&input(1, false));
    }
    s.step(&input(0, false));
    let state = s.state();
    assert_eq!(state.room, Room::Parlour);
    assert!(
        state.x < -WALL_X + Fx::from_int(20),
        "Ivy comes in at the parlour's left door"
    );
    assert!(!state.facing_left);
}

#[test]
fn the_cover_is_a_post_pass_only_while_it_covers() {
    let mut s = walking();
    assert!(post(s.state()).is_none());
    while s.state().transition.is_none() {
        s.step(&input(1, false));
    }
    let mut covered = 0;
    while s.state().transition.is_some() {
        s.step(&input(0, false));
        if post(s.state()).is_some() {
            covered += 1;
        }
    }
    let half = TeatimeConfig::default().transition_half;
    assert!(covered >= 2 * half - 1, "covered for {covered} ticks");
    assert!(
        post(s.state()).is_none(),
        "no cover once the transition is done"
    );
}

#[test]
fn walls_hold_ivy_inside_the_room() {
    let mut s = walking();
    for _ in 0..300 {
        s.step(&input(-1, false));
    }
    assert_eq!(
        s.state().room,
        Room::Kitchen,
        "the kitchen has no door on the left"
    );
    assert_eq!(s.state().x, -WALL_X);
}

#[test]
fn walking_back_out_of_the_parlour_fades_home() {
    let mut s = walking();
    while s.state().room != Room::Parlour || s.state().transition.is_some() {
        s.step(&input(1, false));
    }
    while s.state().transition.is_none() {
        s.step(&input(-1, false));
    }
    let cover = s.state().transition.as_ref().unwrap();
    assert_eq!(cover.to, Room::Kitchen);
    assert!(matches!(cover.cover.shape, TransitionShape::Fade));
    while s.state().transition.is_some() {
        s.step(&input(0, false));
    }
    let state = s.state();
    assert_eq!(state.room, Room::Kitchen);
    assert!(
        state.facing_left,
        "Ivy comes back in through the kitchen door"
    );
    assert!(!state.talk.is_empty(), "Bram asks about the tin");
}
