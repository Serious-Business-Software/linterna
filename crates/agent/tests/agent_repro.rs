//! BR-7: an agent goes from a bug report to a failing test in one call. `repro` checks the report reproduces bit
//! for bit and writes the test and its bundle into a tests folder inside the file root, or says where it diverges
//! and writes nothing.

use agent::{AgentError, Engine, ErrorCode, NoProgress, Registry, Response, entry, parse_command};
use game::Inputs;
use game::repro::BugBundle;
use game::session::Session;
use pong::Pong;
use std::path::{Path, PathBuf};

fn root(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("reports/pong-t50")).unwrap();
    dir.canonicalize().unwrap()
}

fn engine(root: &Path) -> Engine {
    let registry = Registry {
        entries: vec![entry::<Pong>(include_str!("../../pong/pong.json"), "Pong")],
    };
    Engine::with_root(registry, root).unwrap()
}

/// A Pong report at tick 50 in `root/reports/pong-t50/bundle.json`, and the left paddle's height there.
fn report(root: &Path) -> (BugBundle, i64) {
    let config = serde_json::from_str(include_str!("../../pong/pong.json")).unwrap();
    let mut s = Session::<Pong>::from_json(config, 7, 60).unwrap();
    let mut up = Inputs::default();
    up.players[0].axis = [0, 1];
    for _ in 0..50 {
        s.step(&up);
    }
    let bundle = BugBundle::of(&s, Some("the paddle sticks".into())).unwrap();
    std::fs::write(root.join("reports/pong-t50/bundle.json"), bundle.to_json()).unwrap();
    let y = s.state_json().unwrap()["paddle_y"][0].as_i64().unwrap();
    (bundle, y)
}

fn run(e: &mut Engine, json: serde_json::Value) -> Result<Response, AgentError> {
    e.execute(parse_command(&json.to_string())?, &NoProgress)
}

#[test]
fn a_report_becomes_a_failing_test_in_one_call() {
    let root = root("agent_repro_one_call");
    let (bundle, y) = report(&root);
    let mut e = engine(&root);
    let query = format!("/paddle_y/0 == {}", y + 1);
    let cmd = serde_json::json!({"command": "repro", "path": "reports/pong-t50", "tests": "crates/pong/tests",
        "expect": query});
    let Response::Reproduced {
        game,
        tick,
        hash,
        reproduced,
        diverged_at,
        test,
        data,
        fails_now,
        message,
        warnings,
    } = run(&mut e, cmd).unwrap()
    else {
        panic!("expected Reproduced");
    };
    assert_eq!(
        (game.as_str(), tick, hash.as_str()),
        ("pong", 50, bundle.hash.as_str())
    );
    assert!(reproduced);
    assert_eq!(diverged_at, None);
    assert_eq!(warnings, Vec::<String>::new());
    let tests = root.join("crates/pong/tests");
    assert_eq!(test, Some(tests.join("bug_pong_t50.rs")));
    assert_eq!(data, Some(tests.join("data/bug_pong_t50.json")));
    assert_eq!(fails_now, Some(true));
    let why = format!("pong bug report at tick 50: expected {query}, but /paddle_y/0 is {y}");
    assert!(message.contains(&why), "{message}");
    let text = std::fs::read_to_string(tests.join("bug_pong_t50.rs")).unwrap();
    assert!(text.contains("type Reported = pong::Pong;"), "{text}");
    assert!(text.contains(&format!("let query = {query:?};")), "{text}");
    assert_eq!(
        std::fs::read_to_string(tests.join("data/bug_pong_t50.json")).unwrap(),
        bundle.to_json()
    );

    // Without an expectation it pins the hash; one that already holds is a warning.
    let cmd = serde_json::json!({"command": "repro", "path": "reports/pong-t50/bundle.json"});
    let Response::Reproduced {
        test, fails_now, ..
    } = run(&mut e, cmd).unwrap()
    else {
        panic!("expected Reproduced");
    };
    assert_eq!(test, Some(root.join("tests/bug_pong_t50.rs")));
    assert_eq!(fails_now, None);
    let held = format!("/paddle_y/0 == {y}");
    let cmd = serde_json::json!({"command": "repro", "path": "reports/pong-t50", "expect": held});
    let Response::Reproduced {
        fails_now, message, ..
    } = run(&mut e, cmd).unwrap()
    else {
        panic!("expected Reproduced");
    };
    assert_eq!(fails_now, Some(false));
    assert!(message.contains("already holds"), "{message}");
}

#[test]
fn a_report_that_diverges_says_where_and_writes_nothing() {
    let root = root("agent_repro_diverged");
    let (mut bundle, _) = report(&root);
    bundle.replay.hashes[19] = "0000000000000000".into();
    std::fs::write(root.join("reports/pong-t50/bundle.json"), bundle.to_json()).unwrap();
    let mut e = engine(&root);
    let cmd = serde_json::json!({"command": "repro", "path": "reports/pong-t50"});
    let Response::Reproduced {
        reproduced,
        diverged_at,
        test,
        message,
        ..
    } = run(&mut e, cmd).unwrap()
    else {
        panic!("expected Reproduced");
    };
    assert!(!reproduced);
    assert_eq!(diverged_at, Some(20));
    assert_eq!(test, None);
    assert!(message.contains("does not reproduce"), "{message}");
    assert!(!root.join("tests").exists());
}

#[test]
fn paths_outside_the_root_unknown_games_and_bad_queries_are_refused() {
    let root = root("agent_repro_refused");
    report(&root);
    let mut e = engine(&root);
    let err = run(
        &mut e,
        serde_json::json!({"command": "repro", "path": "../x.json"}),
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::Path);
    let err = run(
        &mut e,
        serde_json::json!({"command": "repro", "path": "reports/pong-t50", "tests": "../out"}),
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::Path);
    let err = run(
        &mut e,
        serde_json::json!({"command": "repro", "path": "reports/pong-t50", "expect": "paddle"}),
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::BadInputs);
    assert!(err.message.contains("invalid condition"), "{err}");

    let mut other = BugBundle::from_json(
        &std::fs::read_to_string(root.join("reports/pong-t50/bundle.json")).unwrap(),
    )
    .unwrap();
    other.game = "tetris".into();
    other.replay.game = "tetris".into();
    std::fs::write(root.join("other.json"), other.to_json()).unwrap();
    let err = run(
        &mut e,
        serde_json::json!({"command": "repro", "path": "other.json"}),
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::Replay);
    assert!(err.valid.contains(&"pong".to_string()), "{err:?}");
}

#[test]
fn a_saved_replay_is_a_report_at_its_last_tick() {
    let root = root("agent_repro_replay");
    let mut e = engine(&root);
    run(
        &mut e,
        serde_json::json!({"command": "open", "game": "pong", "seed": 3}),
    )
    .unwrap();
    run(
        &mut e,
        serde_json::json!({"command": "step", "session": "s1", "ticks": 25}),
    )
    .unwrap();
    run(
        &mut e,
        serde_json::json!({"command": "save", "session": "s1", "path": "run.json"}),
    )
    .unwrap();
    let Response::Reproduced {
        tick,
        reproduced,
        test,
        warnings,
        message,
        ..
    } = run(
        &mut e,
        serde_json::json!({"command": "repro", "path": "run.json"}),
    )
    .unwrap()
    else {
        panic!("expected Reproduced");
    };
    assert_eq!((tick, reproduced), (25, true));
    assert_eq!(test, Some(root.join("tests/bug_pong_t25.rs")));
    assert_eq!(warnings, Vec::<String>::new());
    assert!(
        message.contains("wrote bug_pong_t25.rs and data/bug_pong_t25.json"),
        "{message}"
    );

    // An old report folder holds only replay.json.
    std::fs::create_dir_all(root.join("old")).unwrap();
    std::fs::copy(root.join("run.json"), root.join("old/replay.json")).unwrap();
    let answer = run(
        &mut e,
        serde_json::json!({"command": "repro", "path": "old"}),
    )
    .unwrap();
    assert!(matches!(answer, Response::Reproduced { tick: 25, .. }));

    // A replay with no ticks has no hash to check.
    run(
        &mut e,
        serde_json::json!({"command": "open", "game": "pong", "seed": 3}),
    )
    .unwrap();
    run(
        &mut e,
        serde_json::json!({"command": "save", "session": "s2", "path": "empty.json"}),
    )
    .unwrap();
    let err = run(
        &mut e,
        serde_json::json!({"command": "repro", "path": "empty.json"}),
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::Replay);
    assert!(err.message.contains("no ticks"), "{err}");
}
