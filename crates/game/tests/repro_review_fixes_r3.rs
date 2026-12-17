//! BR-12, from the third adversarial review: an expectation that can never hold at the report tick (a missing
//! pointer, or an `==` against a value of another JSON type) is refused instead of written as a test that fails
//! for ever; a report that diverges is not checked against its expectation; and a report folder marked as having
//! no bundle is refused with the reason instead of being read from its replay.

use fixed::{Fx, WorldPos};
use game::query::Condition;
use game::repro::{BugBundle, NO_BUNDLE_FILE, ReproError, check};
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

fn bundle(ticks: u32) -> BugBundle {
    BugBundle::of(&session(ticks), None).unwrap()
}

fn never(query: &str) -> String {
    match check::<Steps>(&bundle(3), Some(&Condition::parse(query).unwrap())) {
        Err(e @ ReproError::Never { .. }) => e.to_string(),
        other => panic!("{query}: expected a refusal, got {other:?}"),
    }
}

#[test]
fn an_expectation_that_can_never_hold_is_refused() {
    let missing = never("/m == 3");
    assert!(missing.contains("/m is missing"), "{missing}");
    assert!(missing.contains("can never hold at tick 3"), "{missing}");
    let missing_ne = never("/m != 3");
    assert!(missing_ne.contains("/m is missing"), "{missing_ne}");
    let kind = never("/n == true");
    assert!(kind.contains("/n is a number"), "{kind}");
    assert!(kind.contains("a boolean"), "{kind}");
    let fails = check::<Steps>(&bundle(3), Some(&Condition::parse("/n == 4").unwrap())).unwrap();
    assert!(matches!(fails.fails_now, Some(Ok(_))), "{fails:?}");
    let holds = check::<Steps>(&bundle(3), Some(&Condition::parse("/n == 3").unwrap())).unwrap();
    assert!(matches!(holds.fails_now, Some(Err(_))), "{holds:?}");
}

#[test]
fn a_report_that_diverges_is_not_checked_against_its_expectation() {
    let mut b = bundle(3);
    b.replay.hashes[0] = b.replay.hashes[2].clone();
    let found = check::<Steps>(&b, Some(&Condition::parse("/n == 4").unwrap())).unwrap();
    assert_eq!(found.diverged.map(|d| d.tick), Some(1));
    assert_eq!(found.fails_now, None);
    let found = check::<Steps>(&b, Some(&Condition::parse("/m == 4").unwrap())).unwrap();
    assert_eq!(found.fails_now, None);
}

#[test]
fn a_folder_marked_without_a_bundle_is_refused_with_the_reason() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("repro_review_fixes_r3_marker");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("replay.json"), "{}").unwrap();
    assert_eq!(
        BugBundle::file_in(&folder).unwrap(),
        folder.join("replay.json")
    );
    std::fs::write(
        folder.join(NO_BUNDLE_FILE),
        "the state was edited at tick 0\n",
    )
    .unwrap();
    let refused = BugBundle::file_in(&folder).unwrap_err().to_string();
    assert!(
        refused.contains("the state was edited at tick 0"),
        "{refused}"
    );
    assert!(refused.contains("no bundle"), "{refused}");
    std::fs::write(folder.join("bundle.json"), "{}").unwrap();
    assert_eq!(
        BugBundle::file_in(&folder).unwrap(),
        folder.join("bundle.json")
    );
    std::fs::remove_dir_all(&folder).unwrap();
}
