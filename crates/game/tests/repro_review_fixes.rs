//! BR-9, from the first adversarial review: a report hash in capitals still pins the hash the test computes,
//! Unicode direction marks in a note cannot reach the generated source, an edited session cannot be reported,
//! a bundle with no engine version says so, and a writer that fails leaves no stray data file.

use fixed::{Fx, WorldPos};
use game::regression::{FACADE_API, TestSpec, source, write};
use game::repro::BugBundle;
use game::session::{Session, SessionError};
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
fn a_hash_in_capitals_is_pinned_in_the_form_the_test_computes() {
    let mut b = BugBundle::of(&session(4), None).unwrap();
    let lower = b.hash.clone();
    b.hash = lower.to_uppercase();
    assert_ne!(b.hash, lower);
    let text = source(&spec(&b), "bug_steps_t4");
    assert!(
        text.contains(&format!("assert_eq!(hash, \"{lower}\");")),
        "{text}"
    );
}

#[test]
fn direction_marks_and_line_breaks_never_reach_the_source() {
    let note = "evil\u{202E}txt\u{2066}a\u{2069}\u{200F}\u{061C}\r\nnext";
    let mut b = BugBundle::of(&session(2), Some(note.into())).unwrap();
    b.game_version = "1\u{202E}0".into();
    let text = source(&spec(&b), "bug_steps_t2");
    for bad in [
        '\u{202E}', '\u{2066}', '\u{2069}', '\u{200F}', '\u{061C}', '\r',
    ] {
        assert!(!text.contains(bad), "{bad:?} in {text}");
    }
    assert!(text.contains("//! Note: evil txt a     next\n"), "{text}");
}

#[test]
fn a_bundle_with_no_engine_version_says_it_is_unknown() {
    let replay = session(3).record();
    let b = BugBundle::from_replay(replay, None).unwrap();
    let text = source(&spec(&b), "bug_steps_t3");
    assert!(
        text.starts_with(
            "//! Regression test for a bug report from steps at tick 3 (engine version unknown),"
        ),
        "{text}"
    );
}

#[test]
fn an_edited_session_cannot_be_reported() {
    let mut s = session(5);
    s.with_state(|state| state.n = 40);
    s.step(&Inputs::default());
    let err = BugBundle::of(&s, None).unwrap_err();
    assert!(
        matches!(&err, SessionError::Parse(m) if m.contains("edited at tick 5")),
        "{err}"
    );
}

#[test]
fn compact_json_reads_back() {
    let b = BugBundle::of(&session(6), None).unwrap();
    let compact = b.to_compact_json();
    assert_eq!(compact.lines().count(), 1);
    assert!(compact.len() < b.to_json().len());
    assert_eq!(BugBundle::from_json(&compact).unwrap(), b);
}

#[test]
fn a_failed_test_write_leaves_no_data_file() {
    let tests = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("repro_review_fixes_writer");
    let _ = std::fs::remove_dir_all(&tests);
    std::fs::create_dir_all(&tests).unwrap();
    // A dangling link does not exist as far as the name check goes, but creating the test file over it fails.
    std::os::unix::fs::symlink(tests.join("nowhere"), tests.join("bug_steps_t1.rs")).unwrap();
    let b = BugBundle::of(&session(1), None).unwrap();
    assert!(write(&tests, &spec(&b)).is_err());
    assert!(!tests.join("data/bug_steps_t1.json").exists());
    assert!(!tests.join("nowhere").exists());
}

#[test]
fn the_harness_is_replaced_whole_and_leaves_nothing_beside_it() {
    let tests = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("repro_review_fixes_harness");
    let _ = std::fs::remove_dir_all(&tests);
    std::fs::create_dir_all(tests.join("suite")).unwrap();
    std::fs::write(tests.join("suite/main.rs"), "").unwrap();
    let b = BugBundle::of(&session(1), None).unwrap();
    write(&tests, &spec(&b)).unwrap();
    assert_eq!(
        std::fs::read_to_string(tests.join("suite/main.rs")).unwrap(),
        "#[path = \"../bug_steps_t1.rs\"]\nmod bug_steps_t1;\n"
    );
    let names: Vec<_> = std::fs::read_dir(tests.join("suite"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["main.rs"]);
}
