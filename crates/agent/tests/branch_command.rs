//! RB contract tests 8, 9 (command part) and 11 (protocol part): the `branch` command through `agent::Engine`.

use agent::{
    AgentError, Command, Engine, ErrorCode, NoProgress, Registry, Response, entry, parse_command,
};
use serde_json::{Value, json};
use std::path::PathBuf;

/// A scratch directory that is removed with everything in it when dropped, even if the test panics.
struct ScratchDir(PathBuf);

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(name: &str) -> ScratchDir {
    let dir = std::env::temp_dir().join(format!("linterna-branch-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    ScratchDir(dir.canonicalize().unwrap())
}

/// An engine in `root` with `s1`: Pong, the left paddle held up for 600 ticks, saved as `up.json`.
fn engine(root: &ScratchDir) -> Engine {
    let registry = Registry {
        entries: vec![entry::<pong::Pong>(
            include_str!("../../pong/pong.json"),
            "Pong",
        )],
    };
    let mut e = Engine::with_root(registry, &root.0).unwrap();
    for line in [
        r#"{"command": "open", "game": "pong", "seed": 1}"#,
        r#"{"command": "step", "session": "s1", "ticks": 600, "inputs": {"players": [{"axis": [0, 1]}]}}"#,
        r#"{"command": "save", "session": "s1", "path": "up.json"}"#,
    ] {
        run(&mut e, line).unwrap();
    }
    e
}

fn run(e: &mut Engine, line: &str) -> Result<Response, AgentError> {
    e.execute(parse_command(line)?, &NoProgress)
}

fn json_of(r: Response) -> Value {
    serde_json::to_value(r).unwrap()
}

const CHANGE: &str = r#""at": 300, "inputs": {"players": [{}]}, "ticks": 60, "watch": ["/scores"], "diff_at": [450]"#;

#[test]
fn a_session_branches_as_its_saved_file_does_and_is_left_alone() {
    let root = scratch("source");
    let mut e = engine(&root);
    let by_file = json_of(
        run(
            &mut e,
            &format!(r#"{{"command": "branch", "path": "up.json", {CHANGE}}}"#),
        )
        .unwrap(),
    );
    let by_session = json_of(
        run(
            &mut e,
            &format!(r#"{{"command": "branch", "session": "s1", {CHANGE}}}"#),
        )
        .unwrap(),
    );
    assert_eq!(by_file, by_session);
    assert_eq!(by_file["response"], "branched");
    assert_eq!(
        (by_file["until"].clone(), by_file["session"].clone()),
        (json!(600), Value::Null)
    );
    let hash = json_of(run(&mut e, r#"{"command": "hash", "session": "s1"}"#).unwrap());
    run(
        &mut e,
        r#"{"command": "seek", "session": "s1", "tick": 100}"#,
    )
    .unwrap();
    let after_seek = json_of(
        run(
            &mut e,
            &format!(r#"{{"command": "branch", "session": "s1", {CHANGE}}}"#),
        )
        .unwrap(),
    );
    assert_eq!(
        after_seek, by_file,
        "a session's replay is its whole recorded run"
    );
    let at = json_of(run(&mut e, r#"{"command": "hash", "session": "s1"}"#).unwrap());
    assert_eq!(at["tick"], 100);
    run(
        &mut e,
        r#"{"command": "seek", "session": "s1", "tick": 600}"#,
    )
    .unwrap();
    assert_eq!(
        json_of(run(&mut e, r#"{"command": "hash", "session": "s1"}"#).unwrap()),
        hash
    );
}

#[test]
fn a_kept_branch_is_a_session_at_until() {
    let root = scratch("keep");
    let mut e = engine(&root);
    let line = format!(
        r#"{{"command": "branch", "path": "up.json", "until": 400, "keep": true, {CHANGE}}}"#
    );
    let line = line.replace(r#", "diff_at": [450]"#, "");
    let answer = json_of(run(&mut e, &line).unwrap());
    assert_eq!(answer["session"], "s2");
    let hash = json_of(run(&mut e, r#"{"command": "hash", "session": "s2"}"#).unwrap());
    assert_eq!(
        (hash["tick"].clone(), hash["hash"].clone()),
        (json!(400), answer["branch_hash"].clone())
    );
    run(
        &mut e,
        r#"{"command": "seek", "session": "s2", "tick": 350}"#,
    )
    .unwrap();
}

#[test]
fn the_answer_round_trips_through_json() {
    let root = scratch("json");
    let mut e = engine(&root);
    let answer = run(
        &mut e,
        &format!(r#"{{"command": "branch", "path": "up.json", {CHANGE}}}"#),
    )
    .unwrap();
    let text = serde_json::to_string(&answer).unwrap();
    let back: Response = serde_json::from_str(&text).unwrap();
    assert_eq!(serde_json::to_string(&back).unwrap(), text);
    let keys: Vec<String> = json_of(back).as_object().unwrap().keys().cloned().collect();
    for key in [
        "first_divergence",
        "base_diverged",
        "diffs",
        "base_hash",
        "branch_hash",
        "session",
        "until",
    ] {
        assert!(
            keys.contains(&key.to_string()),
            "{key} missing from {keys:?}"
        );
    }
}

#[test]
fn bad_branch_commands_are_refused() {
    let root = scratch("refuse");
    let mut e = engine(&root);
    let cases = [
        (r#"{"command": "branch"}"#, ErrorCode::BadInputs),
        (
            r#"{"command": "branch", "path": "up.json", "session": "s1"}"#,
            ErrorCode::BadInputs,
        ),
        (
            r#"{"command": "branch", "session": "s9"}"#,
            ErrorCode::UnknownSession,
        ),
        (
            r#"{"command": "branch", "path": "../up.json"}"#,
            ErrorCode::Path,
        ),
        (
            r#"{"command": "branch", "path": "up.json", "inputs": {"players": [{}], "ui": {"navigate": "down"}}, "ticks": 1}"#,
            ErrorCode::BadInputs,
        ),
        (
            r#"{"command": "branch", "path": "up.json", "inputs": {"players": [{}], "wings": 1}, "ticks": 1}"#,
            ErrorCode::BadInputs,
        ),
        (
            r#"{"command": "branch", "path": "up.json", "sets": ["/no_such=1"]}"#,
            ErrorCode::BadConfig,
        ),
        (
            r#"{"command": "branch", "path": "up.json", "watch": ["/nope"]}"#,
            ErrorCode::BadPointer,
        ),
    ];
    for (line, code) in cases {
        assert_eq!(
            run(&mut e, line).err().map(|x| x.code),
            Some(code),
            "{line}"
        );
    }
    let s2 = run(&mut e, r#"{"command": "hash", "session": "s2"}"#)
        .err()
        .map(|x| x.code);
    assert_eq!(
        s2,
        Some(ErrorCode::UnknownSession),
        "no refusal opened a session"
    );
}

#[test]
fn the_protocol_has_a_branch_command_and_answer() {
    let schema = |s: schemars::Schema| s.as_value()["oneOf"].as_array().map_or(0, Vec::len);
    assert_eq!(schema(schemars::schema_for!(Command)), 21);
    assert_eq!(schema(schemars::schema_for!(Response)), 18);
    assert!(agent::parse::COMMAND_NAMES.contains(&"branch"));
}
