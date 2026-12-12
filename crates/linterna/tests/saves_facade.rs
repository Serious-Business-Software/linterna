//! The facade's saves: one game's named slots, in memory or in the game's data folder.

use linterna::prelude::*;
use linterna::saves::{MemoryStore, SaveGame, Saves};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
struct Tally(u32);

struct Tallying;

impl Game for Tallying {
    type Config = ();
    type State = Tally;
    const NAME: &'static str = "tallying";
    const TICK_RATE: u32 = 60;

    fn init(_config: &(), _seed: u32) -> Result<Tally, ConfigError> {
        Ok(Tally(0))
    }

    fn tick(state: &mut Tally, _inputs: &Inputs, ctx: &mut TickCtx) {
        state.0 += ctx.rand(0, 0) % 3;
    }

    fn hash(state: &Tally, h: &mut StateHasher) {
        h.write_u32(state.0);
    }

    fn draw(_state: &Tally, _out: &mut DrawList) {}

    fn view(_state: &Tally) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(9),
        }
    }
}

impl SaveGame for Tallying {}

#[test]
fn a_game_saves_and_loads_through_the_facade() {
    let mut saves = Saves::<Tallying, _>::new(MemoryStore::default());
    let mut session = Session::<Tallying>::new((), 2, 30).unwrap();
    for _ in 0..50 {
        session.step(&Inputs::default());
    }
    saves.save("quick", &session, 5).unwrap();
    let mut loaded = saves.load("quick", 30).unwrap();
    for _ in 0..50 {
        assert_eq!(
            loaded.step(&Inputs::default()),
            session.step(&Inputs::default())
        );
    }
}

#[test]
fn on_device_saves_use_the_data_folder() {
    let expected = linterna::data_dir("tallying").map(|d| d.join("saves").join("slots"));
    let found = linterna::saves::on_device::<Tallying>().map(|s| s.store().dir().to_path_buf());
    assert_eq!(found, expected);
}
