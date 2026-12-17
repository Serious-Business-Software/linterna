//! A bug report bundle (BR-1): the replay, the report tick, the state hash there, the game's id and version and an
//! optional note, in a closed, versioned JSON shape that re-runs bit for bit or names the first state that differs.

use fixed::{Fx, WorldPos};
use game::repro::{BUNDLE_VERSION, BugBundle, ENGINE_VERSION, Reproduction, reproduce, session_at};
use game::session::{Session, SessionError};
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, JsonSchema)]
struct CountConfig {
    start: i32,
}

#[derive(Clone, Serialize)]
struct CountState {
    count: i32,
}

struct CountGame;

impl Game for CountGame {
    type Config = CountConfig;
    type State = CountState;
    const NAME: &'static str = "repro_count";
    const TICK_RATE: u32 = 60;
    const VERSION: &'static str = "1.2.3";

    fn init(config: &CountConfig, _seed: u32) -> Result<CountState, ConfigError> {
        Ok(CountState {
            count: config.start,
        })
    }

    fn tick(state: &mut CountState, inputs: &Inputs, _ctx: &mut TickCtx) {
        state.count += i32::from(inputs.players[0].axis[0]);
    }

    fn hash(state: &CountState, h: &mut StateHasher) {
        h.write_u32(state.count as u32);
    }

    fn draw(_state: &CountState, _out: &mut DrawList) {}

    fn view(_state: &CountState) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(9),
        }
    }
}

fn right() -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].axis = [1, 0];
    inputs
}

fn recorded(ticks: u32) -> Session<CountGame> {
    let mut s = Session::<CountGame>::from_json(serde_json::json!({"start": 5}), 9, 60).unwrap();
    for _ in 0..ticks {
        s.step(&right());
    }
    s
}

fn diverged(r: Reproduction<CountGame>) -> game::repro::Divergence {
    match r {
        Reproduction::Diverged(d) => d,
        Reproduction::Reproduced(s) => panic!("reproduced at tick {}", s.tick_index()),
    }
}

#[test]
fn a_bundle_holds_the_report_and_reproduces_bit_for_bit() {
    let run = recorded(12);
    let bundle = BugBundle::of(&run, Some("count went up".into())).unwrap();
    assert_eq!(bundle.version, BUNDLE_VERSION);
    assert_eq!(bundle.game, "repro_count");
    assert_eq!(bundle.game_version, "1.2.3");
    assert_eq!(bundle.engine_version, ENGINE_VERSION);
    assert!(!ENGINE_VERSION.is_empty());
    assert_eq!(bundle.tick, 12);
    assert_eq!(bundle.hash, run.hash().to_hex());
    assert_eq!(bundle.note.as_deref(), Some("count went up"));
    assert_eq!(bundle.replay.inputs.len(), 12);

    let text = bundle.to_json();
    let back = BugBundle::from_json(&text).unwrap();
    assert_eq!(back, bundle);
    let Reproduction::Reproduced(again) = reproduce::<CountGame>(&back).unwrap() else {
        panic!("did not reproduce");
    };
    assert_eq!(again.tick_index(), 12);
    assert_eq!(again.hash(), run.hash());
    assert_eq!(again.state().count, 17);
}

#[test]
fn a_report_at_tick_zero_reproduces() {
    let bundle = BugBundle::of(&recorded(0), None).unwrap();
    assert_eq!(bundle.note, None);
    assert!(matches!(
        reproduce::<CountGame>(&bundle).unwrap(),
        Reproduction::Reproduced(s) if s.tick_index() == 0
    ));
}

#[test]
fn a_changed_input_names_the_first_state_that_differs() {
    let mut bundle = BugBundle::of(&recorded(12), None).unwrap();
    bundle.replay.inputs[6] = Inputs::default();
    let d = diverged(reproduce::<CountGame>(&bundle).unwrap());
    assert_eq!(d.tick, 7);
    assert_eq!(d.expected, bundle.replay.hashes[6]);
    assert_ne!(d.found, d.expected);
}

#[test]
fn a_changed_report_hash_diverges_at_the_report_tick() {
    let mut bundle = BugBundle::of(&recorded(12), None).unwrap();
    bundle.hash = "0000000000000000".into();
    let d = diverged(reproduce::<CountGame>(&bundle).unwrap());
    assert_eq!(d.tick, 12);
    assert_eq!(d.expected, "0000000000000000");
    assert_eq!(d.found, recorded(12).hash().to_hex());
}

#[test]
fn session_at_ignores_recorded_hashes_so_a_fixed_game_still_loads() {
    let mut bundle = BugBundle::of(&recorded(12), None).unwrap();
    bundle.tick = 4;
    for h in &mut bundle.replay.hashes {
        *h = "0000000000000000".into();
    }
    let s = session_at::<CountGame>(&bundle).unwrap();
    assert_eq!(s.tick_index(), 4);
    assert_eq!(s.state().count, 9);
}

#[test]
fn unknown_fields_other_versions_and_bad_ticks_are_refused() {
    let bundle = BugBundle::of(&recorded(3), None).unwrap();
    let mut value = serde_json::to_value(&bundle).unwrap();
    value["extra"] = serde_json::json!(1);
    let err = BugBundle::from_json(&value.to_string()).unwrap_err();
    assert!(err.to_string().contains("extra"), "{err}");

    let mut v2 = bundle.clone();
    v2.version = 2;
    assert!(matches!(
        BugBundle::from_json(&serde_json::to_string(&v2).unwrap()),
        Err(SessionError::Version(2))
    ));

    let mut far = bundle.clone();
    far.tick = 4;
    let err = BugBundle::from_json(&serde_json::to_string(&far).unwrap()).unwrap_err();
    assert!(err.to_string().contains("tick 4"), "{err}");

    let mut other = bundle.clone();
    other.game = "pong".into();
    let err = BugBundle::from_json(&serde_json::to_string(&other).unwrap()).unwrap_err();
    assert!(err.to_string().contains("pong"), "{err}");

    let mut bad = bundle.clone();
    bad.hash = "xyz".into();
    let err = BugBundle::from_json(&serde_json::to_string(&bad).unwrap()).unwrap_err();
    assert!(err.to_string().contains("hash"), "{err}");

    let mut short = bundle;
    short.replay.hashes.pop();
    let err = BugBundle::from_json(&serde_json::to_string(&short).unwrap()).unwrap_err();
    assert!(err.to_string().contains("lengths"), "{err}");
}
