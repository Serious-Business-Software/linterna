//! From a bug report to a failing test, end to end on the samples (BR-5): an F9 report of Dodge or the platformer
//! reproduces bit for bit and becomes a test file and its bundle; a report that no longer reproduces names the
//! first tick that differs and writes nothing; and the committed example `bug_dodge_t120.rs` is exactly what the
//! writer writes, so a generated test compiles and runs in the normal suite.

use linterna::game::query::Condition;
use linterna::game::regression::source;
use linterna::prelude::*;
use linterna::repro::{BugBundle, FACADE_API, ReproRequest, TestSpec, read_bundle};
use samples::dodge::{Dodge, DodgeConfig};
use samples::platformer::{Platformer, PlatformerConfig};
use std::path::{Path, PathBuf};

fn hold(axis: [i8; 2]) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0] = PlayerInput { axis, buttons: 0 };
    inputs
}

fn temp(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn dodge(ticks: u32) -> Session<Dodge> {
    let mut s = Session::<Dodge>::new(DodgeConfig::default(), 2, 60).unwrap();
    for t in 0..ticks {
        s.step(&hold(if t < 60 { [1, 0] } else { [0, 1] }));
    }
    s
}

fn report<G: Game>(s: &Session<G>, dir: &Path) -> PathBuf {
    linterna::runtime::bug_report::write(s, &dir.join("reports"), None).unwrap()
}

fn generated(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir.join("tests"))
        .map(|entries| {
            entries
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|n| n.ends_with(".rs"))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

#[test]
fn a_dodge_report_becomes_a_regression_test() {
    let dir = temp("repro_dodge");
    let run = dodge(90);
    let folder = report(&run, &dir);
    let request = ReproRequest {
        bundle: folder.clone(),
        tests: dir.join("tests"),
        expect: None,
    };
    let outcome = request.run::<Dodge>().unwrap();
    assert_eq!((outcome.game.as_str(), outcome.tick), ("dodge", 90));
    assert_eq!(outcome.hash, run.hash().to_hex());
    assert_eq!(outcome.warnings, Vec::<String>::new());
    assert_eq!(outcome.fails_now, None);
    assert_eq!(outcome.written.test, dir.join("tests/bug_dodge_t90.rs"));
    let test = std::fs::read_to_string(&outcome.written.test).unwrap();
    assert!(
        test.contains("type Reported = samples::dodge::Dodge;"),
        "{test}"
    );
    assert!(test.contains(&format!("assert_eq!(hash, \"{}\");", outcome.hash)));
    assert!(test.contains("fn dodge_t90_expected_behavior()"));
    let data = std::fs::read_to_string(&outcome.written.data).unwrap();
    assert_eq!(data, read_bundle(&folder).unwrap().to_json());
    let said = outcome.to_string();
    assert!(said.contains("reproduces bit for bit"), "{said}");
}

#[test]
fn a_platformer_report_with_an_expectation_fails_now_and_passes_when_it_holds() {
    let dir = temp("repro_platformer");
    let mut run = Session::<Platformer>::new(PlatformerConfig::default(), 1, 60).unwrap();
    for _ in 0..75 {
        run.step(&hold([1, 0]));
    }
    let folder = report(&run, &dir);
    let failing = ReproRequest {
        bundle: folder.join("bundle.json"),
        tests: dir.join("tests"),
        expect: Some("/falls >= 1".into()),
    }
    .run::<Platformer>()
    .unwrap();
    assert_eq!(
        failing.fails_now,
        Some(Ok(
            "platformer bug report at tick 75: expected /falls >= 1, but /falls is 0".into()
        ))
    );
    let test = std::fs::read_to_string(&failing.written.test).unwrap();
    assert!(
        test.contains("fn platformer_t75_meets_expectation()"),
        "{test}"
    );
    assert!(test.contains("let query = \"/falls >= 1\";"), "{test}");

    let holding = ReproRequest {
        bundle: folder,
        tests: dir.join("tests"),
        expect: Some("/falls == 0".into()),
    }
    .run::<Platformer>()
    .unwrap();
    assert!(matches!(&holding.fails_now, Some(Err(w)) if w.contains("already holds")));
    assert_eq!(
        generated(&dir),
        ["bug_platformer_t75.rs", "bug_platformer_t75_2.rs"]
    );
}

#[test]
fn a_report_that_no_longer_reproduces_names_the_tick_and_writes_nothing() {
    let dir = temp("repro_diverged");
    let folder = report(&dodge(90), &dir);
    let mut bundle = read_bundle(&folder).unwrap();
    bundle.replay.hashes[29] = "0000000000000000".into();
    let file = dir.join("edited.json");
    std::fs::write(&file, bundle.to_json()).unwrap();
    let request = ReproRequest {
        bundle: file,
        tests: dir.join("tests"),
        expect: None,
    };
    let err = request.run::<Dodge>().unwrap_err().to_string();
    assert!(err.contains("does not reproduce"), "{err}");
    assert!(err.contains("the state at tick 30 has hash"), "{err}");
    assert_eq!(generated(&dir), Vec::<String>::new());

    let err = ReproRequest {
        bundle: folder.clone(),
        tests: dir.join("tests"),
        expect: Some("alive".into()),
    }
    .run::<Dodge>()
    .unwrap_err();
    assert!(err.to_string().contains("invalid condition"), "{err}");

    let mut old = read_bundle(&folder).unwrap();
    old.game_version = "0.0.1".into();
    std::fs::write(folder.join("bundle.json"), old.to_json()).unwrap();
    let outcome = ReproRequest {
        bundle: folder,
        tests: dir.join("tests"),
        expect: None,
    }
    .run::<Dodge>()
    .unwrap();
    assert_eq!(
        outcome.warnings,
        [format!(
            "the report was written by game version \"0.0.1\"; this build is \"{}\"",
            env!("CARGO_PKG_VERSION")
        )]
    );
}

#[test]
fn the_committed_example_is_what_the_writer_writes() {
    let text = include_str!("data/bug_dodge_t120.json");
    let bundle = BugBundle::from_json(text).unwrap();
    assert_eq!(bundle.to_json(), text);
    let cond = Condition::parse("/alive == true").unwrap();
    let spec = TestSpec {
        bundle: &bundle,
        game_type: std::any::type_name::<Dodge>(),
        api: FACADE_API,
        expect: Some(&cond),
    };
    let committed = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/bug_dodge_t120.rs");
    let committed = std::fs::read_to_string(committed).unwrap();
    assert_eq!(source(&spec, "bug_dodge_t120"), committed);
}
