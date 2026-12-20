//! Replay-queries contract test 3: ticks where `while` fails, or where the value is missing, belong to no span and
//! split spans; `/@input` pointers read the recorded inputs.

use agent::{Command, Engine, NoProgress, Registry, Response, entry};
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

fn held(y: i8) -> Inputs {
    let mut i = Inputs::default();
    i.players[0] = PlayerInput {
        axis: [0, y],
        buttons: 0,
    };
    i
}

/// Up for 200 ticks, idle for 100, up for 300: the paddle sits at the top through the idle ticks.
fn replay_file() -> (PathBuf, i64, usize) {
    let mut inputs = vec![held(1); 200];
    inputs.extend(vec![held(0); 100]);
    inputs.extend(vec![held(1); 300]);
    let config: Value = serde_json::from_str(PONG).unwrap();
    let mut s = Session::<Pong>::from_json(config, 1, 60).unwrap();
    let mut heights = Vec::new();
    for i in &inputs {
        s.step(i);
        heights.push(s.state_json().unwrap()["paddle_y"][0].as_i64().unwrap());
    }
    let top = heights[599];
    let reached = heights.iter().position(|h| *h == top).unwrap() + 1;
    assert!(reached < 200 && heights[199..].iter().all(|h| *h == top));
    let dir = std::env::temp_dir().join(format!(
        "linterna-rq-while-{}-{}",
        std::process::id(),
        next_dir()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("run.json");
    std::fs::write(&path, serde_json::to_string(&s.record()).unwrap()).unwrap();
    (path, top, reached)
}

fn query(path: &Path, questions: Value) -> Vec<agent::query::QueryResult> {
    let mut engine = Engine::new(Registry {
        entries: vec![entry::<Pong>(PONG, "Pong")],
    });
    let cmd = Command::Query {
        path: path.to_path_buf(),
        questions: questions.as_array().unwrap().clone(),
        from: None,
        to: None,
    };
    match engine.execute(cmd, &NoProgress).unwrap() {
        Response::Queried { results, .. } => results,
        other => panic!("expected Queried, got {other:?}"),
    }
}

#[test]
fn while_on_the_inputs_splits_spans_at_the_idle_ticks() {
    let (path, top, reached) = replay_file();
    let q = json!([
        {"stuck": {"pointer": "/paddle_y/0", "seconds": 1}},
        {"stuck": {"pointer": "/paddle_y/0", "seconds": 1, "while": "/@input/players/0/axis/1 == 1"}},
    ]);
    let results = query(&path, q);
    let plain = json!([{"from": reached, "to": 600, "ticks": 601 - reached, "value": top}]);
    assert_eq!(Value::Array(results[0].matches.clone()), plain);
    let pushing = json!([
        {"from": reached, "to": 200, "ticks": 201 - reached, "value": top},
        {"from": 301, "to": 600, "ticks": 300, "value": top},
    ]);
    assert_eq!(Value::Array(results[1].matches.clone()), pushing);
}

#[test]
fn a_missing_value_belongs_to_no_span() {
    let (path, ..) = replay_file();
    let results = query(
        &path,
        json!([{"stuck": {"pointer": "/no_such_field", "ticks": 1}}]),
    );
    assert_eq!(results[0].count, 0);
    let results = query(
        &path,
        json!([{"stuck": {"pointer": "/@input/mouse", "ticks": 1}}]),
    );
    assert_eq!(results[0].count, 0, "the recording has no mouse");
}

#[test]
fn input_pointers_read_the_inputs_that_led_to_each_tick() {
    let (path, ..) = replay_file();
    let q = json!([
        {"changed": "/@input/players/0/axis"},
        {"stuck": {"pointer": "/@input/players/0/axis/1", "ticks": 50}},
    ]);
    let results = query(&path, q);
    let changes: Vec<(u64, Value, Value)> = (results[0].matches.iter())
        .map(|m| {
            (
                m["tick"].as_u64().unwrap(),
                m["before"].clone(),
                m["after"].clone(),
            )
        })
        .collect();
    let expected = vec![
        (1, Value::Null, json!([0, 1])),
        (201, json!([0, 1]), json!([0, 0])),
        (301, json!([0, 0]), json!([0, 1])),
    ];
    assert_eq!(
        changes, expected,
        "tick 0 has no inputs, so tick 1 is a change"
    );
    let spans: Vec<(u64, u64)> = (results[1].matches.iter())
        .map(|m| (m["from"].as_u64().unwrap(), m["to"].as_u64().unwrap()))
        .collect();
    assert_eq!(spans, vec![(1, 200), (201, 300), (301, 600)]);
}
