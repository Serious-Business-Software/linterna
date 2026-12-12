//! The starter saves its round to a slot, names it by its coins, and a loaded save plays on like the original.

use linterna::prelude::*;
use linterna::saves::{MemoryStore, Saves};
use starter::{Config, Starter};

fn wander(tick: u32) -> Inputs {
    let mut inputs = Inputs::default();
    let directions = [[1, 0], [0, 1], [-1, 0], [0, -1], [1, 1]];
    inputs.players[0].axis = directions[(tick / 25) as usize % directions.len()];
    inputs
}

#[test]
fn a_saved_round_loads_and_plays_on() {
    let mut full = Session::<Starter>::new(Config::default(), 3, 60).unwrap();
    for tick in 0..400 {
        full.step(&wander(tick));
    }
    let mut saves = Saves::<Starter, _>::new(MemoryStore::default());
    saves.save("quick", &full, 1_700_000_000_000).unwrap();
    let info = saves.info("quick").unwrap();
    assert_eq!(info.tick, 400);
    assert_eq!(info.label, format!("{} coins", full.state().coins));
    assert_eq!(info.game_version, env!("CARGO_PKG_VERSION"));

    let mut loaded = saves.load("quick", 60).unwrap();
    for tick in 400..900 {
        assert_eq!(loaded.step(&wander(tick)), full.step(&wander(tick)));
    }
}
