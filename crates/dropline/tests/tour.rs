//! The recorded game plays the same in every build: with the standard library and, by
//! `cargo test -p dropline --no-default-features`, without it.

use dropline::{DropLine, Phase, tour};
use handheld::game::replay::{GameReplay, verify};

fn kept() -> GameReplay {
    serde_json::from_str(include_str!("../replays/tour.json")).unwrap()
}

#[test]
fn the_kept_replay_has_the_same_hash_on_every_tick() {
    let replay = kept();
    assert_eq!((replay.inputs.len(), replay.hashes.len()), (1_290, 1_290));
    assert_eq!(verify::<DropLine>(&replay).unwrap(), None);
}

#[test]
fn the_script_still_plays_it_so() {
    let session = tour::session();
    let state = session.state();
    assert_eq!((state.phase, state.best), (Phase::Over, 15));
    assert_eq!(session.record().hashes, kept().hashes);
}
