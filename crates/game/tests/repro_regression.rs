//! The regression test written from a bug report (BR-3): its exact source in both forms, and the writer that puts
//! it and its bundle into a `tests/` folder without overwriting anything.

use fixed::{Fx, WorldPos};
use game::query::Condition;
use game::regression::{FACADE_API, TestSpec, Written, ident, query_text, source, write};
use game::repro::{BugBundle, ENGINE_VERSION};
use game::session::Session;
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, JsonSchema)]
struct TallyConfig {}

#[derive(Clone, Serialize)]
struct TallyState {
    tally: u32,
}

struct Tally;

impl Game for Tally {
    type Config = TallyConfig;
    type State = TallyState;
    const NAME: &'static str = "Tally-Ho";
    const TICK_RATE: u32 = 60;
    const VERSION: &'static str = "2.0.1";

    fn init(_config: &TallyConfig, _seed: u32) -> Result<TallyState, ConfigError> {
        Ok(TallyState { tally: 0 })
    }

    fn tick(state: &mut TallyState, _inputs: &Inputs, _ctx: &mut TickCtx) {
        state.tally += 1;
    }

    fn hash(state: &TallyState, h: &mut StateHasher) {
        h.write_u32(state.tally);
    }

    fn draw(_state: &TallyState, _out: &mut DrawList) {}

    fn view(_state: &TallyState) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(9),
        }
    }
}

fn bundle(note: Option<&str>) -> BugBundle {
    let mut s = Session::<Tally>::from_json(serde_json::json!({}), 4, 60).unwrap();
    for _ in 0..9 {
        s.step(&Inputs::default());
    }
    BugBundle::of(&s, note.map(str::to_string)).unwrap()
}

fn spec<'a>(bundle: &'a BugBundle, expect: Option<&'a Condition>) -> TestSpec<'a> {
    TestSpec {
        bundle,
        game_type: "tally::Tally",
        api: FACADE_API,
        expect,
    }
}

#[test]
fn the_default_test_pins_the_hash_and_asks_for_the_expected_behavior() {
    let b = bundle(Some("tally skipped\na number @NAME@"));
    let expected = format!(
        r#"//! Regression test for a bug report from Tally-Ho 2.0.1 at tick 9 (engine {ENGINE_VERSION}), written by `cargo xtask repro`.
//! Note: tally skipped a number @NAME@
//!
//! `tally_ho_t9_reproduces` pins the state hash the report recorded, so it shows the replay still reaches the same
//! state. It changes when the game's behavior does: delete or re-pin it with the fix.
//! `tally_ho_t9_expected_behavior` fails until its failure is replaced with what should be true at tick 9.

type Reported = tally::Tally;

const BUNDLE: &str = include_str!("data/bug_tally_ho_t9.json");

#[test]
fn tally_ho_t9_reproduces() {{
    let hash = linterna::repro::hash_at::<Reported>(BUNDLE).unwrap();
    assert_eq!(hash, "{hash}");
}}

#[test]
fn tally_ho_t9_expected_behavior() {{
    let state = linterna::repro::state_at::<Reported>(BUNDLE).unwrap();
    // Replace this failure with the expected behavior, for example:
    // linterna::repro::expect::<Reported>(BUNDLE, "/pointer == value").unwrap_or_else(|e| panic!("{{e}}"));
    panic!("edit this test: assert what should be true at tick 9; the state there is {{state}}");
}}
"#,
        hash = b.hash
    );
    assert_eq!(source(&spec(&b, None), "bug_tally_ho_t9"), expected);
}

#[test]
fn an_expectation_becomes_the_assertion() {
    let b = bundle(None);
    let cond = Condition::parse(r#"/name == "a \"b\"""#).unwrap();
    assert_eq!(query_text(&cond), r#"/name == "a \"b\"""#);
    let expected = format!(
        r#"//! Regression test for a bug report from Tally-Ho 2.0.1 at tick 9 (engine {ENGINE_VERSION}), written by `cargo xtask repro`.
//!
//! `tally_ho_t9_meets_expectation` checks `/name == "a \"b\""` at the report tick: it fails while the bug is there and passes
//! once it is fixed.

type Reported = tally::Tally;

const BUNDLE: &str = include_str!("data/bug_tally_ho_t9_2.json");

#[test]
fn tally_ho_t9_meets_expectation() {{
    let query = "/name == \"a \\\"b\\\"\"";
    if let Err(e) = linterna::repro::expect::<Reported>(BUNDLE, query) {{
        panic!("{{e}}");
    }}
}}
"#
    );
    assert_eq!(
        source(&spec(&b, Some(&cond)), "bug_tally_ho_t9_2"),
        expected
    );
}

#[test]
fn names_become_identifiers() {
    assert_eq!(ident("dodge"), "dodge");
    assert_eq!(ident("My Game-2"), "my_game_2");
    assert_eq!(ident("3d"), "g3d");
    assert_eq!(ident("_x"), "_x");
}

fn temp(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn the_writer_never_overwrites_and_numbers_taken_names() {
    let tests = temp("repro_regression_writer");
    let b = bundle(None);
    let first = write(&tests, &spec(&b, None)).unwrap();
    assert_eq!(
        first,
        Written {
            test: tests.join("bug_tally_ho_t9.rs"),
            data: tests.join("data/bug_tally_ho_t9.json"),
            harness: None,
        }
    );
    let data = std::fs::read_to_string(&first.data).unwrap();
    assert_eq!(data, b.to_json());
    assert_eq!(BugBundle::from_json(&data).unwrap(), b);
    let text = std::fs::read_to_string(&first.test).unwrap();
    assert_eq!(text, source(&spec(&b, None), "bug_tally_ho_t9"));

    // A data file alone also takes the name.
    std::fs::write(tests.join("data/bug_tally_ho_t9_2.json"), "{}").unwrap();
    let third = write(&tests, &spec(&b, None)).unwrap();
    assert_eq!(third.test, tests.join("bug_tally_ho_t9_3.rs"));
    assert_eq!(std::fs::read_to_string(&first.test).unwrap(), text);
    assert_eq!(
        std::fs::read_to_string(tests.join("data/bug_tally_ho_t9_2.json")).unwrap(),
        "{}"
    );
}

#[test]
fn a_merged_harness_gets_the_new_module() {
    let tests = temp("repro_regression_harness");
    std::fs::create_dir_all(tests.join("suite")).unwrap();
    std::fs::write(
        tests.join("suite/main.rs"),
        "#[path = \"../old.rs\"]\nmod old;",
    )
    .unwrap();
    let b = bundle(None);
    let written = write(&tests, &spec(&b, None)).unwrap();
    assert_eq!(written.harness, Some(tests.join("suite/main.rs")));
    assert_eq!(
        std::fs::read_to_string(tests.join("suite/main.rs")).unwrap(),
        "#[path = \"../old.rs\"]\nmod old;\n#[path = \"../bug_tally_ho_t9.rs\"]\nmod bug_tally_ho_t9;\n"
    );
}
