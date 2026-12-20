//! Replay-queries contract test 5: `events` lists every recorded event of a kind, filtered by id and value when given,
//! at the state tick the step that emitted it led to.

use agent::{Command, Engine, NoProgress, Registry, Response, entry};
use game::session::Session;
use game::{Inputs, PlayerInput};
use pong::Pong;
use serde_json::{Value, json};

const PONG: &str = include_str!("../../pong/pong.json");

#[test]
fn events_are_filtered_by_kind_id_and_value() {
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
    let dir = std::env::temp_dir().join(format!("linterna-rq-events-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("run.json");
    std::fs::write(&path, serde_json::to_string(&r).unwrap()).unwrap();
    let recorded = |keep: &dyn Fn(&game::replay::EventRecord) -> bool| -> Vec<Value> {
        let mut out = Vec::new();
        for (i, tick) in r.events.iter().enumerate() {
            for e in tick.iter().filter(|e| keep(e)) {
                out.push(json!({"tick": i + 1, "kind": e.kind, "id": e.id, "value": e.value}));
            }
        }
        out
    };
    let scores = recorded(&|e| e.kind == "score");
    assert!(scores.len() >= 2, "the run scores twice: {scores:?}");
    let first = &scores[0];
    let (id, value) = (
        first["id"].as_u64().unwrap() as u32,
        first["value"].as_i64().unwrap() as i32,
    );
    let mut engine = Engine::new(Registry {
        entries: vec![entry::<Pong>(PONG, "Pong")],
    });
    let q = json!([
        {"events": {"kind": "score"}},
        {"events": {"kind": "score", "id": id}},
        {"events": {"kind": "score", "id": id, "value": value}},
        {"events": {"kind": "no_such_kind"}},
        {"events": {"kind": "paddle_hit"}},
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
    assert_eq!(results[0].kind, "events");
    assert_eq!(results[0].matches, scores);
    assert_eq!(
        results[1].matches,
        recorded(&|e| e.kind == "score" && e.id == id)
    );
    let exact = recorded(&|e| e.kind == "score" && e.id == id && e.value == value);
    assert_eq!(results[2].matches, exact);
    assert_eq!(results[3].count, 0);
    assert_eq!(results[4].matches, recorded(&|e| e.kind == "paddle_hit"));
    assert!(results[4].count > 0, "the ball hits a paddle");
}
