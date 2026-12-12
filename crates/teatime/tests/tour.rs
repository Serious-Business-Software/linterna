//! The scripted playthrough reaches the end card in 30 to 60 seconds, replays exactly, and is the replay the
//! repository keeps for clips.

use linterna::game::replay::{load_game_replay, verify};
use linterna::prelude::*;
use teatime::{Room, Teatime, tour};

#[test]
fn the_tour_finds_the_tin_and_reaches_the_end() {
    let s = tour::session();
    let state = s.state();
    assert!(state.ended && state.has_tin);
    assert_eq!(state.room, Room::Kitchen);
    let seconds = s.tick_index() / Teatime::TICK_RATE;
    assert!((30..=60).contains(&seconds), "the tour lasts {seconds} s");
    let record = s.record();
    let kinds: Vec<&str> = record
        .events
        .iter()
        .flatten()
        .map(|e| e.kind.as_str())
        .collect();
    for kind in ["kettle", "door", "clock", "tin", "step"] {
        assert!(kinds.contains(&kind), "the tour never plays {kind}");
    }
}

#[test]
fn the_tour_replays_exactly() {
    let replay = tour::replay();
    assert_eq!(verify::<Teatime>(&replay).unwrap(), None);
    assert_eq!(tour::inputs(), replay.inputs);
}

#[test]
fn the_kept_replay_is_the_tour() {
    let kept = load_game_replay(include_str!("../replays/tour.json")).unwrap();
    let fresh = tour::replay();
    assert_eq!(kept.game, "teatime");
    assert_eq!(kept.seed, tour::SEED);
    assert_eq!(kept.config, fresh.config);
    assert_eq!(kept.inputs, fresh.inputs);
    assert_eq!(kept.hashes, fresh.hashes);
    assert_eq!(verify::<Teatime>(&kept).unwrap(), None);
}
