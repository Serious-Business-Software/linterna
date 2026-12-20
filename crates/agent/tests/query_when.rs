//! Replay-queries contract test 4: `when` spans equal `game::query::spans` for the same condition, kept when they
//! last at least `for_ticks` ticks.

use agent::{Command, Engine, NoProgress, Registry, Response, entry};
use game::query::{Condition, spans};
use game::session::Session;
use game::{Inputs, PlayerInput};
use pong::Pong;
use serde_json::{Value, json};
use std::path::PathBuf;

const PONG: &str = include_str!("../../pong/pong.json");

/// Pong with paddle 0 held down for 900 ticks: the ball crosses the arena many times.
fn replay_file() -> (PathBuf, game::replay::GameReplay) {
    let mut held = Inputs::default();
    held.players[0] = PlayerInput {
        axis: [0, -1],
        buttons: 0,
    };
    let config: Value = serde_json::from_str(PONG).unwrap();
    let mut s = Session::<Pong>::from_json(config, 1, 60).unwrap();
    for _ in 0..900 {
        s.step(&held);
    }
    let r = s.record();
    let dir = std::env::temp_dir().join(format!("linterna-rq-when-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("run.json");
    std::fs::write(&path, serde_json::to_string(&r).unwrap()).unwrap();
    (path, r)
}

fn spans_of(results: &[agent::query::QueryResult], i: usize) -> Vec<(u32, u32)> {
    (results[i].matches.iter())
        .map(|m| {
            let (a, b) = (m["from"].as_u64().unwrap(), m["to"].as_u64().unwrap());
            assert_eq!(m["ticks"].as_u64().unwrap(), b - a + 1);
            assert!(m.get("value").is_none(), "a when span has no value: {m}");
            (a as u32, b as u32)
        })
        .collect()
}

#[test]
fn when_spans_are_the_condition_spans_long_enough() {
    let (path, replay) = replay_file();
    let text = "/dir/0 > 0";
    let all: Vec<(u32, u32)> = spans::<Pong>(&replay, &Condition::parse(text).unwrap())
        .unwrap()
        .into_iter()
        .map(|r| (*r.start(), *r.end()))
        .collect();
    assert!(
        all.len() >= 2,
        "the ball goes right more than once: {all:?}"
    );
    let longest = all.iter().map(|(a, b)| b - a + 1).max().unwrap();
    let mut engine = Engine::new(Registry {
        entries: vec![entry::<Pong>(PONG, "Pong")],
    });
    let q = json!([
        {"when": text},
        {"when": text, "for_ticks": longest},
        {"when": text, "for_ticks": longest + 1},
    ]);
    let cmd = Command::Query {
        path,
        questions: q.as_array().unwrap().clone(),
        from: None,
        to: None,
    };
    let Response::Queried { results, .. } = engine.execute(cmd, &NoProgress).unwrap() else {
        panic!("expected Queried");
    };
    assert_eq!(results[0].kind, "when");
    assert_eq!(spans_of(&results, 0), all);
    let long: Vec<(u32, u32)> = all
        .iter()
        .copied()
        .filter(|(a, b)| b - a + 1 >= longest)
        .collect();
    assert_eq!(spans_of(&results, 1), long);
    assert_eq!(results[2].count, 0);
}
