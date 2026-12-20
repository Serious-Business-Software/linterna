//! Replay-queries contract test 9: a replay that does not match its recording answers nothing, and the error names
//! the state tick (one past `verify`'s input index) and what differed.

use agent::{Command, Engine, ErrorCode, NoProgress, Registry, Response, entry};
use game::replay::GameReplay;
use game::session::Session;
use game::{Inputs, PlayerInput};
use pong::Pong;
use serde_json::json;
use std::path::{Path, PathBuf};

/// Each call gets its own directory: tests in this file run in parallel in one process.
fn next_dir() -> u32 {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

const PONG: &str = include_str!("../../pong/pong.json");

fn engine() -> Engine {
    Engine::new(Registry {
        entries: vec![entry::<Pong>(PONG, "Pong")],
    })
}

fn recorded() -> GameReplay {
    let config: serde_json::Value = serde_json::from_str(PONG).unwrap();
    let mut s = Session::<Pong>::from_json(config, 1, 60).unwrap();
    let mut up = Inputs::default();
    up.players[0] = PlayerInput {
        axis: [0, 1],
        buttons: 0,
    };
    for _ in 0..600 {
        s.step(&up);
    }
    s.record()
}

fn write(name: &str, r: &GameReplay) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "linterna-rq-diverged-{}-{}",
        std::process::id(),
        next_dir()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, serde_json::to_string(r).unwrap()).unwrap();
    path
}

fn query(path: &Path) -> Result<Response, agent::AgentError> {
    let cmd = Command::Query {
        path: path.to_path_buf(),
        questions: vec![json!({"changed": "/scores"})],
        from: None,
        to: None,
    };
    engine().execute(cmd, &NoProgress)
}

#[test]
fn a_changed_hash_is_named_by_state_tick_and_answers_nothing() {
    let mut r = recorded();
    r.hashes[312] = "0123456789abcdef".into();
    let path = write("hash.json", &r);
    let err = query(&path).unwrap_err();
    assert_eq!(err.code, ErrorCode::Replay);
    assert_eq!(
        err.message,
        "the replay diverged at tick 313 (hash) while queried, which verify reports as tick 312; nothing was \
         answered"
    );
    let verify = Command::Verify { path };
    match engine().execute(verify, &NoProgress).unwrap() {
        Response::Verified { tick, .. } => assert_eq!(tick, Some(312)),
        other => panic!("expected Verified, got {other:?}"),
    }
}

#[test]
fn a_changed_event_is_named_too() {
    let mut r = recorded();
    let i = r.events.iter().position(|e| !e.is_empty()).unwrap();
    r.events[i][0].id += 1;
    let err = query(&write("events.json", &r)).unwrap_err();
    assert_eq!(err.code, ErrorCode::Replay);
    let expected = format!("the replay diverged at tick {} (events)", i + 1);
    assert!(err.message.starts_with(&expected), "{}", err.message);
}

#[test]
fn a_matching_replay_answers() {
    assert!(matches!(
        query(&write("ok.json", &recorded())),
        Ok(Response::Queried { .. })
    ));
}
