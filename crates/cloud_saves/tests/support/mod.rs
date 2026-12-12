//! A small saveable game for the sync tests, and helpers to save it at a tick.
#![allow(dead_code)]

use game::save::{SaveFile, SaveGame};
use game::session::Session;
use game::{ConfigError, DrawList, Fx, Game, Inputs, StateHasher, TickCtx, View, WorldPos};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub struct Miles(pub u32);

pub struct Hiker;

impl Game for Hiker {
    type Config = ();
    type State = Miles;
    const NAME: &'static str = "hiker";
    const TICK_RATE: u32 = 60;

    fn init(_config: &(), _seed: u32) -> Result<Miles, ConfigError> {
        Ok(Miles(0))
    }

    fn tick(state: &mut Miles, _inputs: &Inputs, ctx: &mut TickCtx) {
        state.0 += 1 + ctx.rand(0, 0) % 5;
    }

    fn hash(state: &Miles, h: &mut StateHasher) {
        h.write_u32(state.0);
    }

    fn draw(_state: &Miles, _out: &mut DrawList) {}

    fn view(_state: &Miles) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(9),
        }
    }
}

impl SaveGame for Hiker {}

/// The save text of a run of `ticks` ticks, made at `saved_at_ms`.
pub fn save_at(ticks: u32, saved_at_ms: u64) -> String {
    let mut session = Session::<Hiker>::from_json(serde_json::json!(null), 9, 60).unwrap();
    for _ in 0..ticks {
        session.step(&Inputs::default());
    }
    SaveFile::of(&session, saved_at_ms).unwrap().to_json()
}
