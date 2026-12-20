//! Replay-queries contract test 1: `changed` reports every tick a value changed, at state ticks, with the values
//! `state` reads before and after, including a change no event announces.

use agent::{Command, Engine, NoProgress, Registry, Response, entry};
use game::replay::GameReplay;
use game::session::Session;
use game::{Inputs, PlayerInput};
use pong::Pong;
use serde_json::{Value, json};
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

fn held(axis: [i8; 2], buttons: u16) -> Inputs {
    let mut i = Inputs::default();
    i.players[0] = PlayerInput { axis, buttons };
    i
}

/// Pong with `sets` applied to its default config, run on `inputs`, written to a scratch file.
fn replay_file(name: &str, sets: Value, inputs: &[Inputs]) -> (PathBuf, GameReplay) {
    let mut config: Value = serde_json::from_str(PONG).unwrap();
    for (k, v) in sets.as_object().unwrap() {
        config[k] = v.clone();
    }
    let mut s = Session::<Pong>::from_json(config, 1, 60).unwrap();
    for i in inputs {
        s.step(i);
    }
    let r = s.record();
    let dir = std::env::temp_dir().join(format!(
        "linterna-rq-changed-{}-{}",
        std::process::id(),
        next_dir()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, serde_json::to_string(&r).unwrap()).unwrap();
    (path, r)
}

fn query(path: &Path, questions: Value) -> Response {
    let cmd = Command::Query {
        path: path.to_path_buf(),
        questions: questions.as_array().unwrap().clone(),
        from: None,
        to: None,
    };
    engine().execute(cmd, &NoProgress).unwrap()
}

/// The state at `tick` read back through `load` and `state`.
fn state_at(path: &Path, tick: u32, pointer: &str) -> Value {
    let mut e = engine();
    let load = Command::Load {
        path: path.to_path_buf(),
        tick: Some(tick),
    };
    let Response::Opened { session, .. } = e.execute(load, &NoProgress).unwrap() else {
        panic!("load did not open a session");
    };
    let state = Command::State {
        session,
        pointer: Some(pointer.into()),
    };
    match e.execute(state, &NoProgress).unwrap() {
        Response::State { value, .. } => value,
        other => panic!("expected State, got {other:?}"),
    }
}

#[test]
fn score_changes_are_the_score_event_ticks_with_their_values() {
    let inputs = vec![held([0, 1], 0); 600];
    let (path, r) = replay_file("scores.json", json!({}), &inputs);
    let event_ticks: Vec<u64> = (r.events.iter().enumerate())
        .filter(|(_, e)| e.iter().any(|e| e.kind == "score"))
        .map(|(i, _)| i as u64 + 1)
        .collect();
    assert!(event_ticks.len() >= 2, "the run scores: {event_ticks:?}");
    let Response::Queried {
        game,
        ticks,
        tick_rate,
        from,
        to,
        results,
        summary,
    } = query(&path, json!([{"name": "score", "changed": "/scores"}]))
    else {
        panic!("expected Queried");
    };
    assert_eq!(
        (game.as_str(), ticks, tick_rate, from, to),
        ("pong", 600, 60, 0, 600)
    );
    let r0 = &results[0];
    assert_eq!((r0.name.as_str(), r0.kind.as_str()), ("score", "changed"));
    assert_eq!((r0.count, r0.truncated), (event_ticks.len() as u64, false));
    let ticks: Vec<u64> = r0
        .matches
        .iter()
        .map(|m| m["tick"].as_u64().unwrap())
        .collect();
    assert_eq!(ticks, event_ticks);
    for m in &r0.matches {
        let t = m["tick"].as_u64().unwrap() as u32;
        assert_eq!(
            m["before"],
            state_at(&path, t - 1, "/scores"),
            "before at {t}"
        );
        assert_eq!(m["after"], state_at(&path, t, "/scores"), "after at {t}");
    }
    let (first, last) = (event_ticks[0], event_ticks[event_ticks.len() - 1]);
    let n = event_ticks.len();
    assert_eq!(
        summary,
        format!("score: {n} changes, ticks {first}..{last}")
    );
}

#[test]
fn a_restart_resets_the_scores_without_an_event_and_is_still_a_change() {
    let mut inputs = vec![held([0, 1], 0); 400];
    let (_, scored) = replay_file("first.json", json!({"win_score": 1}), &inputs);
    let won = scored
        .events
        .iter()
        .position(|e| e.iter().any(|e| e.kind == "score"));
    let won = won.expect("one point wins") + 1;
    inputs.truncate(won + 10);
    inputs.push(held([0, 0], 2));
    inputs.extend(vec![held([0, 0], 0); 20]);
    let (path, r) = replay_file("restart.json", json!({"win_score": 1}), &inputs);
    let reset = won as u64 + 11;
    assert!(
        r.events[reset as usize - 1]
            .iter()
            .all(|e| e.kind != "score")
    );
    let Response::Queried { results, .. } = query(&path, json!([{"changed": "/scores"}])) else {
        panic!("expected Queried");
    };
    let ticks: Vec<u64> = (results[0].matches.iter())
        .map(|m| m["tick"].as_u64().unwrap())
        .collect();
    assert_eq!(ticks, vec![won as u64, reset]);
    assert_eq!(results[0].matches[1]["after"], json!([0, 0]));
    assert_eq!(results[0].name, "q0");
}

#[test]
fn a_missing_value_reads_as_null_and_tick_zero_is_never_a_change() {
    let (path, _) = replay_file("missing.json", json!({}), &vec![held([0, 1], 0); 30]);
    let questions = json!([{"changed": "/no_such_field"}, {"changed": "/paddle_y/0"}]);
    let Response::Queried {
        results, summary, ..
    } = query(&path, questions)
    else {
        panic!("expected Queried");
    };
    assert_eq!((results[0].count, results[0].matches.len()), (0, 0));
    let first = &results[1].matches[0];
    assert_eq!(
        first["tick"],
        json!(1),
        "the paddle moves on the first tick"
    );
    assert_eq!(summary.lines().next(), Some("q0: 0 changes"));
}
