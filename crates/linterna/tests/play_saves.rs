//! `linterna::play(..).saves()` turns on a game's progress saves in the window: in the game's data folder by
//! default, or in any store.
#![cfg(feature = "window")]

use linterna::prelude::*;
use linterna::saves::{MemoryStore, SaveGame};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
struct Laps(u32);

struct Lapping;

impl Game for Lapping {
    type Config = ();
    type State = Laps;
    const NAME: &'static str = "lapping";
    const TICK_RATE: u32 = 60;

    fn init(_config: &(), _seed: u32) -> Result<Laps, ConfigError> {
        Ok(Laps(0))
    }

    fn tick(state: &mut Laps, _inputs: &Inputs, ctx: &mut TickCtx) {
        state.0 += 1;
        if state.0 == 30 {
            ctx.save_to(0);
        }
    }

    fn hash(state: &Laps, h: &mut StateHasher) {
        h.write_u32(state.0);
    }

    fn draw(_state: &Laps, _out: &mut DrawList) {}

    fn view(_state: &Laps) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(9),
        }
    }
}

impl SaveGame for Lapping {
    const SLOTS: &'static [&'static str] = &["auto"];
}

#[test]
fn saves_are_off_until_asked_for() {
    assert!(!linterna::play::<Lapping>(()).has_saves());
}

#[test]
fn saves_can_live_in_any_store() {
    assert!(
        linterna::play::<Lapping>(())
            .saves_in(MemoryStore::default())
            .has_saves()
    );
}

#[test]
fn saves_live_in_the_data_folder_when_there_is_one() {
    let on = linterna::play::<Lapping>(()).saves().has_saves();
    assert_eq!(on, linterna::data_dir("lapping").is_some());
}
