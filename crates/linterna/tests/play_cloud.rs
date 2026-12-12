//! `linterna::play(..).cloud(backend)` syncs a game's saves; it turns saves on when none were chosen.
#![cfg(all(feature = "window", feature = "cloud"))]

use linterna::prelude::*;
use linterna::saves::cloud::MemoryBackend;
use linterna::saves::{MemoryStore, SaveGame};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
struct Steps(u32);

struct Strider;

impl Game for Strider {
    type Config = ();
    type State = Steps;
    const NAME: &'static str = "strider";
    const TICK_RATE: u32 = 60;

    fn init(_config: &(), _seed: u32) -> Result<Steps, ConfigError> {
        Ok(Steps(0))
    }

    fn tick(state: &mut Steps, _inputs: &Inputs, _ctx: &mut TickCtx) {
        state.0 += 1;
    }

    fn hash(state: &Steps, h: &mut StateHasher) {
        h.write_u32(state.0);
    }

    fn draw(_state: &Steps, _out: &mut DrawList) {}

    fn view(_state: &Steps) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(9),
        }
    }
}

impl SaveGame for Strider {}

#[test]
fn cloud_saves_are_off_until_asked_for() {
    assert!(!linterna::play::<Strider>(()).has_cloud());
    assert!(
        !linterna::play::<Strider>(())
            .saves_in(MemoryStore::default())
            .has_cloud()
    );
}

#[test]
fn cloud_saves_sync_the_chosen_store() {
    let play = linterna::play::<Strider>(())
        .saves_in(MemoryStore::default())
        .cloud(MemoryBackend::new());
    assert!(play.has_cloud() && play.has_saves());
}

#[test]
fn cloud_saves_turn_saves_on_where_there_is_a_data_folder() {
    let play = linterna::play::<Strider>(()).cloud(MemoryBackend::new());
    assert_eq!(play.has_cloud(), linterna::data_dir("strider").is_some());
}
