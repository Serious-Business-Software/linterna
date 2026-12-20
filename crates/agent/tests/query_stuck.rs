//! Replay-queries contract test 2: `stuck` finds where a value stayed put, with its anchor value, honours `within`,
//! and reports a span only when it is longer than the duration.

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

/// Pong on `inputs`, written to a scratch file, with the left paddle's height at every tick from 0.
fn replay_file(name: &str, inputs: &[Inputs]) -> (PathBuf, Vec<i64>) {
    let config: Value = serde_json::from_str(PONG).unwrap();
    let mut s = Session::<Pong>::from_json(config, 1, 60).unwrap();
    let y = |s: &Session<Pong>| s.state_json().unwrap()["paddle_y"][0].as_i64().unwrap();
    let mut heights = vec![y(&s)];
    for i in inputs {
        s.step(i);
        heights.push(y(&s));
    }
    let dir = std::env::temp_dir().join(format!(
        "linterna-rq-stuck-{}-{}",
        std::process::id(),
        next_dir()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, serde_json::to_string(&s.record()).unwrap()).unwrap();
    (path, heights)
}

fn stuck(path: &Path, question: Value) -> (Vec<Value>, String) {
    let mut engine = Engine::new(Registry {
        entries: vec![entry::<Pong>(PONG, "Pong")],
    });
    let cmd = Command::Query {
        path: path.to_path_buf(),
        questions: vec![json!({"name": "top", "stuck": question})],
        from: None,
        to: None,
    };
    match engine.execute(cmd, &NoProgress).unwrap() {
        Response::Queried {
            results, summary, ..
        } => {
            assert_eq!(results[0].kind, "stuck");
            assert_eq!(results[0].count, results[0].matches.len() as u64);
            (results[0].matches.clone(), summary)
        }
        other => panic!("expected Queried, got {other:?}"),
    }
}

/// The first tick from which the heights stay equal to the last one.
fn settled(heights: &[i64]) -> usize {
    let last = heights[heights.len() - 1];
    heights.iter().rposition(|h| *h != last).unwrap() + 1
}

#[test]
fn a_paddle_held_up_is_stuck_at_the_top_to_the_end() {
    let (path, heights) = replay_file("up.json", &vec![held(1); 600]);
    let top = settled(&heights);
    assert!(top > 1 && top < 400, "the paddle reaches the top: {top}");
    let (spans, summary) = stuck(&path, json!({"pointer": "/paddle_y/0", "seconds": 1}));
    let ticks = 601 - top;
    let expected = json!([{"from": top, "to": 600, "ticks": ticks, "value": heights[600]}]);
    assert_eq!(Value::Array(spans), expected);
    let tenths = (ticks * 10 + 30) / 60;
    let secs = format!("{}.{}", tenths / 10, tenths % 10);
    let expected = format!("top: 1 span, longest {ticks} ticks ({secs} s) at {top}..600");
    assert_eq!(summary, expected);
}

#[test]
fn a_span_must_be_longer_than_the_duration() {
    let (path, heights) = replay_file("edge.json", &vec![held(1); 600]);
    let len = (601 - settled(&heights)) as u32;
    let (spans, _) = stuck(&path, json!({"pointer": "/paddle_y/0", "ticks": len - 1}));
    assert_eq!(
        spans.len(),
        1,
        "a span of {len} ticks is longer than {}",
        len - 1
    );
    let (spans, summary) = stuck(&path, json!({"pointer": "/paddle_y/0", "ticks": len}));
    assert_eq!((spans.len(), summary.as_str()), (0, "top: 0 spans"));
}

#[test]
fn a_one_tick_wiggle_splits_a_span_unless_within_covers_it() {
    let mut inputs = vec![held(1); 300];
    inputs.push(held(-1));
    inputs.extend(vec![held(1); 299]);
    let (path, heights) = replay_file("wiggle.json", &inputs);
    let dip = (heights[300] - heights[301]).unsigned_abs();
    assert!(dip > 0, "the paddle moved down for a tick");
    let (spans, _) = stuck(&path, json!({"pointer": "/paddle_y/0", "seconds": 1}));
    assert_eq!(spans.len(), 2, "split at the wiggle: {spans:?}");
    assert_eq!(spans[0]["to"], json!(300));
    let wide = json!({"pointer": "/paddle_y/0", "seconds": 1, "within": dip});
    let (spans, _) = stuck(&path, wide);
    assert_eq!(
        spans.len(),
        1,
        "one span when within covers the dip: {spans:?}"
    );
    // The span starts at the first height within reach of the top, and its value is that anchor's height.
    let from = spans[0]["from"].as_u64().unwrap() as usize;
    assert_eq!(spans[0]["to"], json!(600));
    assert_eq!(spans[0]["value"], json!(heights[from]));
    assert!(
        heights[from..]
            .iter()
            .all(|h| h.abs_diff(heights[from]) <= dip)
    );
}

#[test]
fn within_compares_each_integer_of_a_compound_value() {
    let mut inputs = vec![held(1); 300];
    inputs.push(held(-1));
    inputs.extend(vec![held(1); 299]);
    let (path, heights) = replay_file("both.json", &inputs);
    let dip = (heights[300] - heights[301]).unsigned_abs();
    let q = json!({"pointer": "/paddle_y", "seconds": 1, "within": dip});
    let (spans, _) = stuck(&path, q);
    assert!(
        spans
            .iter()
            .all(|s| s["value"].as_array().map(Vec::len) == Some(2))
    );
    let q = json!({"pointer": "/paddle_y", "seconds": 1});
    assert!(stuck(&path, q).0.len() >= spans.len());
}
