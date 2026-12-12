//! Teatime's lines type out in a dialogue box at the config's rate, Action skips a typing line or moves to the next,
//! and nobody walks while a line is open.

use linterna::game::session::Session;
use linterna::prelude::*;
use teatime::script::{HOME, LINES, NUDGE, OPENING, Speaker};
use teatime::{Room, Teatime, TeatimeConfig};

fn input(axis: i8, action: bool) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].axis = [axis, 0];
    inputs.players[0].buttons = if action { buttons::ACTION } else { 0 };
    inputs
}

fn session() -> Session<Teatime> {
    Session::<Teatime>::new(TeatimeConfig::default(), 1, 60).unwrap()
}

#[test]
fn the_opening_line_types_at_thirty_characters_a_second() {
    let mut s = session();
    let state = s.state();
    assert_eq!(state.talk, OPENING.to_vec());
    assert_eq!(state.writer.visible(LINES[0].text, 60), "");
    for _ in 0..2 {
        s.step(&input(0, false));
    }
    assert_eq!(
        s.state().writer.shown(LINES[0].text, 60),
        1,
        "30 a second is one every 2 ticks at 60 Hz"
    );
    for _ in 2..20 {
        s.step(&input(0, false));
    }
    assert_eq!(s.state().writer.shown(LINES[0].text, 60), 10);
    assert_eq!(LINES[0].speaker, Speaker::Bram);
}

#[test]
fn action_skips_then_advances_and_walking_waits_for_the_box_to_close() {
    let mut s = session();
    s.step(&input(0, false));
    s.step(&input(1, true));
    assert!(
        s.state().writer.skipped,
        "a press while typing shows the whole line"
    );
    assert_eq!(s.state().talk, OPENING.to_vec());
    let x = s.state().x;
    s.step(&input(1, false));
    assert_eq!(s.state().x, x, "nobody walks while a line is open");
    s.step(&input(0, true));
    assert_eq!(
        s.state().talk,
        OPENING[1..].to_vec(),
        "a press on a finished line moves on"
    );
    assert_eq!(
        s.state().writer.elapsed,
        0,
        "the next line types from the start"
    );
    s.step(&input(0, true));
    assert_eq!(
        s.state().talk,
        OPENING[1..].to_vec(),
        "holding Action does not press again"
    );
    assert!(!s.state().writer.skipped);
}

#[test]
fn closing_the_opening_frees_ivy_to_walk() {
    let mut s = session();
    for i in 0..(OPENING.len() * 4) {
        s.step(&input(0, i % 2 == 0));
    }
    assert!(s.state().talk.is_empty());
    let x = s.state().x;
    s.step(&input(1, false));
    assert!(s.state().x > x);
    assert!(!s.state().facing_left);
    s.step(&input(-1, false));
    s.step(&input(-1, false));
    assert!(s.state().x < x);
    assert!(s.state().facing_left);
}

#[test]
fn the_box_shows_only_while_a_line_is_open() {
    let mut s = session();
    let tree = UiTree::of::<Teatime>(s.state());
    assert!(!tree.widgets().is_empty(), "the opening line is on screen");
    for i in 0..(OPENING.len() * 4) {
        s.step(&input(0, i % 2 == 0));
    }
    let tree = UiTree::of::<Teatime>(s.state());
    assert!(
        tree.widgets().is_empty(),
        "no box once the conversation ends"
    );
    assert!(tree.warnings().is_empty());
}

#[test]
fn the_conversations_are_well_formed() {
    for talk in [OPENING, HOME, NUDGE] {
        assert!(!talk.is_empty());
        assert!(talk.iter().all(|&i| usize::from(i) < LINES.len()));
    }
    assert!(
        LINES
            .iter()
            .all(|l| !l.text.is_empty() && !l.text.contains('\u{2014}'))
    );
    assert_eq!(Room::Kitchen, session().state().room);
}
