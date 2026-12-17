//! BR-11, from the second adversarial review: a failed harness update removes everything the writer made and
//! leaves nothing that blocks the next call, and a session seeked back before an edit can still be reported.

use fixed::{Fx, WorldPos};
use game::regression::{FACADE_API, TestSpec, write};
use game::repro::BugBundle;
use game::session::Session;
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, JsonSchema)]
struct StepConfig {}

#[derive(Clone, Serialize)]
struct StepState {
    n: u32,
}

struct Steps;

impl Game for Steps {
    type Config = StepConfig;
    type State = StepState;
    const NAME: &'static str = "steps";
    const TICK_RATE: u32 = 60;

    fn init(_config: &StepConfig, _seed: u32) -> Result<StepState, ConfigError> {
        Ok(StepState { n: 0 })
    }

    fn tick(state: &mut StepState, _inputs: &Inputs, _ctx: &mut TickCtx) {
        state.n += 1;
    }

    fn hash(state: &StepState, h: &mut StateHasher) {
        h.write_u32(state.n);
    }

    fn draw(_state: &StepState, _out: &mut DrawList) {}

    fn view(_state: &StepState) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(9),
        }
    }
}

fn session(ticks: u32) -> Session<Steps> {
    let mut s = Session::<Steps>::from_json(serde_json::json!({}), 1, 60).unwrap();
    for _ in 0..ticks {
        s.step(&Inputs::default());
    }
    s
}

fn spec(bundle: &BugBundle) -> TestSpec<'_> {
    TestSpec {
        bundle,
        game_type: "steps::Steps",
        api: FACADE_API,
        expect: None,
    }
}

#[test]
fn a_failed_harness_update_removes_the_test_and_its_data() {
    let tests = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("repro_review_fixes_r2_harness");
    let _ = std::fs::remove_dir_all(&tests);
    std::fs::create_dir_all(tests.join("suite")).unwrap();
    std::fs::write(tests.join("suite/main.rs"), "").unwrap();
    // The harness's temporary file is in the way, as after a write that failed halfway.
    let temp = tests.join("suite/.main.rs.bug_steps_t1.tmp");
    std::os::unix::fs::symlink(tests.join("nowhere"), &temp).unwrap();
    let b = BugBundle::of(&session(1), None).unwrap();
    assert!(write(&tests, &spec(&b)).is_err());
    assert!(!tests.join("bug_steps_t1.rs").exists());
    assert!(!tests.join("data/bug_steps_t1.json").exists());
    assert_eq!(
        std::fs::read_to_string(tests.join("suite/main.rs")).unwrap(),
        ""
    );
    assert!(!tests.join("nowhere").exists());
    // The next call is not stuck behind it.
    std::fs::remove_file(&temp).unwrap();
    let written = write(&tests, &spec(&b)).unwrap();
    assert_eq!(written.test, tests.join("bug_steps_t1.rs"));
}

#[test]
fn a_session_seeked_back_before_an_edit_can_be_reported() {
    let mut s = session(5);
    s.with_state(|state| state.n = 40);
    s.seek(3).unwrap();
    let b = BugBundle::of(&s, None).unwrap();
    assert_eq!((b.tick, b.replay.inputs.len()), (3, 3));
    assert_eq!(b.hash, s.hash().to_hex());
}
