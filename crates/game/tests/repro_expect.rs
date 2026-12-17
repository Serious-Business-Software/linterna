//! What a generated regression test calls (BR-2), proved on a seeded bug: two builds of one game, one with a bug.
//! A report recorded on the buggy build fails `expect` for the stated reason there and passes on the fixed build.

use fixed::{Fx, WorldPos};
use game::query::Condition;
use game::repro::{BugBundle, Reproduction, expect, expect_in, hash_at, reproduce, state_at};
use game::session::Session;
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Serialize, Deserialize, JsonSchema)]
struct LiftConfig {
    top: i32,
}

#[derive(Clone, Serialize)]
struct LiftState {
    floor: i32,
    top: i32,
}

fn hash(state: &LiftState, h: &mut StateHasher) {
    h.write_u32(state.floor as u32);
}

fn view() -> View {
    View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::from_int(9),
    }
}

/// The seeded bug: going up past the top floor wraps to the basement.
struct BuggyLift;

impl Game for BuggyLift {
    type Config = LiftConfig;
    type State = LiftState;
    const NAME: &'static str = "lift";
    const TICK_RATE: u32 = 60;

    fn init(config: &LiftConfig, _seed: u32) -> Result<LiftState, ConfigError> {
        Ok(LiftState {
            floor: 0,
            top: config.top,
        })
    }

    fn tick(state: &mut LiftState, inputs: &Inputs, _ctx: &mut TickCtx) {
        state.floor += i32::from(inputs.players[0].axis[1]);
        if state.floor > state.top {
            state.floor = -2;
        }
    }

    fn hash(state: &LiftState, h: &mut StateHasher) {
        hash(state, h);
    }

    fn draw(_state: &LiftState, _out: &mut DrawList) {}

    fn view(_state: &LiftState) -> View {
        view()
    }
}

/// The same game with the bug fixed: the lift stops at the top floor.
struct FixedLift;

impl Game for FixedLift {
    type Config = LiftConfig;
    type State = LiftState;
    const NAME: &'static str = "lift";
    const TICK_RATE: u32 = 60;

    fn init(config: &LiftConfig, seed: u32) -> Result<LiftState, ConfigError> {
        BuggyLift::init(config, seed)
    }

    fn tick(state: &mut LiftState, inputs: &Inputs, _ctx: &mut TickCtx) {
        state.floor = (state.floor + i32::from(inputs.players[0].axis[1])).min(state.top);
    }

    fn hash(state: &LiftState, h: &mut StateHasher) {
        hash(state, h);
    }

    fn draw(_state: &LiftState, _out: &mut DrawList) {}

    fn view(_state: &LiftState) -> View {
        view()
    }
}

/// A report a player took on the buggy build after riding up 6 times with 5 floors.
fn report() -> String {
    let mut s = Session::<BuggyLift>::from_json(json!({"top": 5}), 1, 60).unwrap();
    let mut up = Inputs::default();
    up.players[0].axis = [0, 1];
    for _ in 0..6 {
        s.step(&up);
    }
    BugBundle::of(&s, Some("the lift went to the basement".into()))
        .unwrap()
        .to_json()
}

#[test]
fn the_expectation_fails_on_the_buggy_build_for_the_stated_reason() {
    let err = expect::<BuggyLift>(&report(), "/floor >= 0").unwrap_err();
    assert_eq!(
        err.to_string(),
        "lift bug report at tick 6: expected /floor >= 0, but /floor is -2"
    );
}

#[test]
fn the_expectation_passes_once_the_bug_is_fixed() {
    expect::<FixedLift>(&report(), "/floor >= 0").unwrap();
    expect::<FixedLift>(&report(), "/floor == 5").unwrap();
    // The report itself no longer reproduces on the fixed build: its recorded hashes show the bug.
    let bundle = BugBundle::from_json(&report()).unwrap();
    assert!(matches!(
        reproduce::<FixedLift>(&bundle).unwrap(),
        Reproduction::Diverged(d) if d.tick == 6
    ));
}

#[test]
fn a_missing_pointer_and_a_bad_query_say_so() {
    let err = expect::<BuggyLift>(&report(), "/lift/0 == 1").unwrap_err();
    assert_eq!(
        err.to_string(),
        "lift bug report at tick 6: expected /lift/0 == 1, but /lift/0 is missing"
    );
    let err = expect::<FixedLift>(&report(), "floor >= 0").unwrap_err();
    assert!(err.to_string().contains("invalid condition"), "{err}");
    let err = expect::<FixedLift>(&report(), "/floor >= 1.5").unwrap_err();
    assert!(err.to_string().contains("integer"), "{err}");
    let err = expect::<FixedLift>("{}", "/floor >= 0").unwrap_err();
    assert!(err.to_string().starts_with("bug report: "), "{err}");
}

#[test]
fn hash_and_state_at_the_report_tick() {
    let text = report();
    let bundle = BugBundle::from_json(&text).unwrap();
    assert_eq!(hash_at::<BuggyLift>(&text).unwrap(), bundle.hash);
    assert_ne!(hash_at::<FixedLift>(&text).unwrap(), bundle.hash);
    assert_eq!(
        state_at::<BuggyLift>(&text).unwrap(),
        json!({"floor": -2, "top": 5})
    );
    assert_eq!(
        state_at::<FixedLift>(&text).unwrap(),
        json!({"floor": 5, "top": 5})
    );
    let cond = Condition::parse("/floor >= 0").unwrap();
    assert!(cond.holds(&json!({"floor": 0})).unwrap());
    assert!(!cond.holds(&json!({"floor": -1})).unwrap());
    assert!(expect_in::<BuggyLift>(&bundle, &cond).is_err());
    assert!(expect_in::<FixedLift>(&bundle, &cond).is_ok());
}
