//! `SaveGame::prepare` (skeletal animation contract, rule 26): a game whose state only deserializes once something
//! is registered saves and loads, because `SaveFile::of` and `SaveFile::into_session` call `prepare` first. This
//! test's game and flag are its own: the flag is process-wide, so no other test may touch it.

use fixed::{Fx, WorldPos};
use game::save::{SaveFile, SaveGame};
use game::session::Session;
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

static READY: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Serialize)]
struct GatedState {
    n: u32,
}

#[derive(Deserialize)]
struct Raw {
    n: u32,
}

impl<'de> Deserialize<'de> for GatedState {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<GatedState, D::Error> {
        let raw = Raw::deserialize(d)?;
        if !READY.load(Ordering::SeqCst) {
            return Err(D::Error::custom("nothing is registered yet"));
        }
        Ok(GatedState { n: raw.n })
    }
}

struct Gated;

impl Game for Gated {
    type Config = ();
    type State = GatedState;
    const NAME: &'static str = "gated";
    const TICK_RATE: u32 = 60;

    fn init(_config: &(), _seed: u32) -> Result<GatedState, ConfigError> {
        Ok(GatedState { n: 0 })
    }

    fn tick(state: &mut GatedState, _inputs: &Inputs, _ctx: &mut TickCtx) {
        state.n += 1;
    }

    fn hash(state: &GatedState, h: &mut StateHasher) {
        h.write_u32(state.n);
    }

    fn draw(_state: &GatedState, _out: &mut DrawList) {}

    fn view(_state: &GatedState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
}

impl SaveGame for Gated {
    fn prepare() {
        READY.store(true, Ordering::SeqCst);
    }
}

#[test]
fn saves_load_through_prepare() {
    assert!(
        serde_json::from_str::<GatedState>(r#"{"n": 3}"#).is_err(),
        "refused before prepare"
    );
    let mut session = Session::<Gated>::new((), 1, 16).expect("a session");
    for _ in 0..5 {
        session.step(&Inputs::default());
    }
    let text = SaveFile::of(&session, 0)
        .expect("prepare runs before the read-back")
        .to_json();
    READY.store(false, Ordering::SeqCst);
    let file = SaveFile::from_json(&text).expect("a save file");
    let loaded: Session<Gated> = file.into_session(16).expect("prepare runs before the load");
    assert_eq!(loaded.state().n, 5);
    assert_eq!(loaded.hash(), session.hash());
}
