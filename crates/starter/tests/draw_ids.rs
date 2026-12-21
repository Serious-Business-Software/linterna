//! The starter gives each drawn item its own id so the renderer can pair it between frames.

use linterna::prelude::*;
use starter::{Config, Starter};

fn assert_valid_draw_ids(state: &starter::State) {
    let mut out = DrawList::default();
    <Starter as Game>::draw(state, &mut out);

    let duplicates = out.duplicate_ids();
    assert!(duplicates.is_empty(), "duplicate draw ids: {duplicates:?}");

    let number_ids: Vec<u32> = out
        .items()
        .iter()
        .filter_map(|(id, _, item)| matches!(item, DrawItem::Number { .. }).then_some(*id))
        .collect();
    assert_eq!(
        number_ids,
        vec![3, 4],
        "expected score (id 3) and clock (id 4) number items, got {number_ids:?}"
    );
}

#[test]
fn the_score_and_clock_have_distinct_draw_ids() {
    // Tick 0 (initial state).
    let session = Session::<Starter>::new(Config::default(), 7, 60).unwrap();
    assert_valid_draw_ids(session.state());

    // Active play after collecting a coin (same deterministic path as starter.rs).
    let config = Config {
        speed: 4,
        ..Config::default()
    };
    let mut active = Session::<Starter>::new(config, 7, 60).unwrap();
    let mut up = Inputs::default();
    up.players[0].axis = [0, 1];
    let mut right = Inputs::default();
    right.players[0].axis = [1, 0];
    for _ in 0..3 {
        active.step(&up);
    }
    for _ in 0..6 {
        active.step(&right);
    }
    assert_eq!(active.state().coins, 1);
    assert_valid_draw_ids(active.state());

    // Round over (ticks_left == 0) and restarted via ACTION.
    let short = Config {
        speed: 2,
        round_ticks: 10,
    };
    let mut ended = Session::<Starter>::new(short, 7, 60).unwrap();
    for _ in 0..12 {
        ended.step(&right);
    }
    assert_eq!(ended.state().ticks_left, 0);
    assert_valid_draw_ids(ended.state());

    let mut restart = Inputs::default();
    restart.players[0].buttons = buttons::ACTION;
    ended.step(&restart);
    assert_eq!(ended.state().ticks_left, 10);
    assert_valid_draw_ids(ended.state());
}
