//! Replay-queries contract test 11, RQ-2b part: the range checks against the replay, the state range limit, and the
//! order of checks (rule 3).

use agent::{AgentError, Command, Engine, ErrorCode, NoProgress, Registry, entry};
use game::Inputs;
use game::session::Session;
use pong::Pong;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Each call gets its own directory: tests in this file run in parallel in one process.
fn next_dir() -> u32 {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

const PONG: &str = include_str!("../../pong/pong.json");

fn dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "linterna-rq-valrun-{}-{}",
        std::process::id(),
        next_dir()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn short_replay() -> PathBuf {
    let config: Value = serde_json::from_str(PONG).unwrap();
    let mut s = Session::<Pong>::from_json(config, 1, 60).unwrap();
    for _ in 0..100 {
        s.step(&Inputs::default());
    }
    let path = dir().join("short.json");
    std::fs::write(&path, serde_json::to_string(&s.record()).unwrap()).unwrap();
    path
}

fn query(path: &Path, questions: Value, from: Option<u32>, to: Option<u32>) -> AgentError {
    let mut engine = Engine::new(Registry {
        entries: vec![entry::<Pong>(PONG, "Pong")],
    });
    let cmd = Command::Query {
        path: path.to_path_buf(),
        questions: questions.as_array().unwrap().clone(),
        from,
        to,
    };
    engine.execute(cmd, &NoProgress).unwrap_err()
}

fn changed() -> Value {
    json!([{"changed": "/scores"}])
}

#[test]
fn from_and_to_must_lie_in_the_replay_in_order() {
    let path = short_replay();
    let err = query(&path, changed(), None, Some(101));
    assert_eq!(err.code, ErrorCode::BadInputs);
    assert!(
        err.message.starts_with("to: tick 101 is past the end"),
        "{}",
        err.message
    );
    let err = query(&path, changed(), Some(60), Some(50));
    assert_eq!(err.code, ErrorCode::BadInputs);
    assert!(
        err.message.starts_with("from: tick 60 is after to"),
        "{}",
        err.message
    );
    let err = query(&path, changed(), Some(101), None);
    assert_eq!(err.code, ErrorCode::BadInputs, "{}", err.message);
}

#[test]
fn a_state_range_over_a_million_ticks_is_a_limit() {
    // A replay of 1,000,001 idle ticks whose hashes are never read: the limit is checked before the walk.
    let n = 1_000_001;
    let mut text = String::from("{\"version\":1,\"game\":\"pong\",\"config\":");
    text.push_str(&serde_json::to_string(&serde_json::from_str::<Value>(PONG).unwrap()).unwrap());
    text.push_str(",\"seed\":1,\"inputs\":[");
    text.push_str(&vec!["{\"players\":[{}]}"; n].join(","));
    text.push_str("],\"hashes\":[");
    text.push_str(&vec!["\"\""; n].join(","));
    text.push_str("],\"events\":[");
    text.push_str(&vec!["[]"; n].join(","));
    text.push_str("]}");
    let path = dir().join("long.json");
    std::fs::write(&path, text).unwrap();
    let err = query(&path, changed(), None, None);
    assert_eq!(err.code, ErrorCode::Limit, "{}", err.message);
    let err = query(&path, changed(), Some(1), None);
    assert_eq!(
        err.code,
        ErrorCode::Replay,
        "exactly a million is allowed: {}",
        err.message
    );
    assert!(err.message.contains("hashes[0]"), "{}", err.message);
}

#[test]
fn checks_run_in_the_contract_order() {
    let missing = dir().join("no-such-replay.json");
    let err = query(&missing, json!([]), None, Some(5));
    assert_eq!(
        err.code,
        ErrorCode::BadInputs,
        "questions first: {}",
        err.message
    );
    let err = query(&missing, changed(), None, Some(5));
    assert_eq!(err.code, ErrorCode::Io, "then the file: {}", err.message);
    let mut other: Value =
        serde_json::from_str(&std::fs::read_to_string(short_replay()).unwrap()).unwrap();
    other["game"] = json!("tetris");
    let path = dir().join("other.json");
    std::fs::write(&path, other.to_string()).unwrap();
    let err = query(&path, changed(), None, Some(500));
    assert_eq!(
        err.code,
        ErrorCode::Replay,
        "then the game, before the range: {}",
        err.message
    );
    other["game"] = json!("pong");
    other["version"] = json!(7);
    std::fs::write(&path, other.to_string()).unwrap();
    let err = query(&path, changed(), None, Some(500));
    assert_eq!(
        err.code,
        ErrorCode::BadInputs,
        "the range before the version: {}",
        err.message
    );
    let err = query(&path, changed(), None, None);
    assert_eq!(
        err.code,
        ErrorCode::Replay,
        "then the version: {}",
        err.message
    );
}
