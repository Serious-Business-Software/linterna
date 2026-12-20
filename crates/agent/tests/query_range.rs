//! Replay-queries contract test 12: `from` and `to` bound every kind's matches; spans start no earlier than `from`
//! and one still going ends at `to`; `changed` at `from` compares with the tick before.

use agent::query::QueryResult;
use agent::{Command, Engine, NoProgress, Registry, Response, entry};
use game::session::Session;
use game::{Inputs, PlayerInput};
use pong::Pong;
use serde_json::{Value, json};
use std::path::Path;

const PONG: &str = include_str!("../../pong/pong.json");

fn query(path: &Path, q: Value, from: u32, to: u32) -> Vec<QueryResult> {
    let mut engine = Engine::new(Registry {
        entries: vec![entry::<Pong>(PONG, "Pong")],
    });
    let cmd = Command::Query {
        path: path.to_path_buf(),
        questions: q.as_array().unwrap().clone(),
        from: Some(from),
        to: Some(to),
    };
    match engine.execute(cmd, &NoProgress).unwrap() {
        Response::Queried {
            results,
            from: f,
            to: t,
            ..
        } => {
            assert_eq!((f, t), (from, to));
            results
        }
        other => panic!("expected Queried, got {other:?}"),
    }
}

fn ticks(r: &QueryResult, key: &str) -> Vec<u64> {
    r.matches.iter().map(|m| m[key].as_u64().unwrap()).collect()
}

#[test]
fn every_kind_stays_within_from_and_to() {
    let mut held = Inputs::default();
    held.players[0] = PlayerInput {
        axis: [0, 1],
        buttons: 0,
    };
    let config: Value = serde_json::from_str(PONG).unwrap();
    let mut s = Session::<Pong>::from_json(config, 1, 60).unwrap();
    for _ in 0..900 {
        s.step(&held);
    }
    let r = s.record();
    let dir = std::env::temp_dir().join(format!("linterna-rq-range-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("run.json");
    std::fs::write(&path, serde_json::to_string(&r).unwrap()).unwrap();
    let q = json!([
        {"changed": "/scores"},
        {"stuck": {"pointer": "/paddle_y/0", "ticks": 10}},
        {"when": "/dir/0 > 0"},
        {"events": {"kind": "paddle_hit"}},
    ]);
    let whole = query(&path, q.clone(), 0, 900);
    let score = ticks(&whole[0], "tick")[0] as u32;
    let paddle_top = ticks(&whole[1], "from")[0] as u32;
    let right = (whole[2].matches.iter())
        .find(|m| {
            m["from"].as_u64().unwrap() as u32 >= score + 20 && m["ticks"].as_u64().unwrap() > 2
        })
        .expect("a when span after the first score, long enough to cut");
    let (r_from, r_to) = (
        right["from"].as_u64().unwrap() as u32,
        right["to"].as_u64().unwrap() as u32,
    );
    let (from, to) = (score, r_from + 1);
    assert!(to < r_to);
    assert!(
        paddle_top < from,
        "the paddle is at the top before the first score"
    );
    let cut = query(&path, q, from, to);
    assert_eq!(
        ticks(&cut[0], "tick")[0],
        u64::from(score),
        "changed at from compares with from - 1"
    );
    assert_eq!(
        cut[1].matches[0]["from"],
        json!(from),
        "a span starts no earlier than from"
    );
    assert_eq!(
        cut[1].matches[0]["to"],
        json!(to),
        "a span still going ends at to"
    );
    let last = cut[2].matches.last().unwrap();
    assert_eq!(
        (last["from"].clone(), last["to"].clone()),
        (json!(r_from), json!(to))
    );
    let hits: Vec<u64> = ticks(&whole[3], "tick")
        .into_iter()
        .filter(|t| (u64::from(from)..=u64::from(to)).contains(t))
        .collect();
    assert_eq!(ticks(&cut[3], "tick"), hits);
    for (i, res) in cut.iter().enumerate() {
        for m in &res.matches {
            for k in ["tick", "from", "to"] {
                if let Some(t) = m.get(k) {
                    let t = t.as_u64().unwrap() as u32;
                    assert!((from..=to).contains(&t), "question {i}: {m}");
                }
            }
        }
    }
}
