//! Replay-queries contract test 6: `values` gives the state at chosen ticks, the same values `load` at that tick and
//! then `state` read, `null` for a missing pointer, the whole state for `""` and the inputs for `/@input`.

use agent::{Command, Engine, NoProgress, Registry, Response, entry};
use game::session::Session;
use game::{Inputs, PlayerInput};
use pong::Pong;
use serde_json::{Value, json};
use std::path::Path;

const PONG: &str = include_str!("../../pong/pong.json");

fn engine() -> Engine {
    Engine::new(Registry {
        entries: vec![entry::<Pong>(PONG, "Pong")],
    })
}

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
fn values_at_ticks_equal_load_then_state() {
    let mut held = Inputs::default();
    held.players[0] = PlayerInput {
        axis: [0, 1],
        buttons: 0,
    };
    let config: Value = serde_json::from_str(PONG).unwrap();
    let mut s = Session::<Pong>::from_json(config, 1, 60).unwrap();
    for _ in 0..400 {
        s.step(&held);
    }
    let dir = std::env::temp_dir().join(format!("linterna-rq-values-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("run.json");
    std::fs::write(&path, serde_json::to_string(&s.record()).unwrap()).unwrap();
    let at = [0u32, 1, 150, 399, 400];
    let pointers = [
        "/ball",
        "/scores/1",
        "/missing",
        "",
        "/@input/players/0/axis",
    ];
    let q = json!([{"name": "look", "values": {"pointers": pointers, "at": at}}]);
    let cmd = Command::Query {
        path: path.clone(),
        questions: q.as_array().unwrap().clone(),
        from: None,
        to: None,
    };
    let Response::Queried {
        results, summary, ..
    } = engine().execute(cmd, &NoProgress).unwrap()
    else {
        panic!("expected Queried");
    };
    assert_eq!((results[0].kind.as_str(), results[0].count), ("values", 5));
    for (m, t) in results[0].matches.iter().zip(at) {
        assert_eq!(m["tick"], json!(t));
        let v = &m["values"];
        assert_eq!(v["/ball"], state_at(&path, t, "/ball"), "ball at {t}");
        assert_eq!(v["/scores/1"], state_at(&path, t, "/scores/1"));
        assert_eq!(v["/missing"], Value::Null);
        assert_eq!(v[""], state_at(&path, t, ""), "the whole state at {t}");
        let axis = if t == 0 { Value::Null } else { json!([0, 1]) };
        assert_eq!(v["/@input/players/0/axis"], axis, "inputs at {t}");
    }
    assert_eq!(summary, "look: 5 ticks, ticks 0..400");
}
