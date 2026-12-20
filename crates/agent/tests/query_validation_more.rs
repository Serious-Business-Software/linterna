//! Replay-queries contract test 11, RQ-3 part: `when`, `for_ticks`, `events` and `values` shapes are refused with
//! their field paths, and `values.at` is checked against `from` and `to`.

use agent::query::check_questions;
use agent::{Command, Engine, ErrorCode, NoProgress, Registry, entry};
use game::Inputs;
use game::session::Session;
use pong::Pong;
use serde_json::{Value, json};

/// Each call gets its own directory: tests in this file run in parallel in one process.
fn next_dir() -> u32 {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

const PONG: &str = include_str!("../../pong/pong.json");

fn refused(q: Value) -> String {
    let e = check_questions(q.as_array().unwrap()).unwrap_err();
    assert_eq!(e.code, ErrorCode::BadInputs, "{}", e.message);
    e.message
}

#[test]
fn when_and_for_ticks_are_checked() {
    assert!(refused(json!([{"when": "/a ~ 1"}])).starts_with("questions[0].when: "));
    let m = refused(json!([{"when": "/a == 1", "for_ticks": 0}]));
    assert_eq!(m, "questions[0].for_ticks: must be 1 to 10000000");
    let m = refused(json!([{"when": "/a == 1", "for_ticks": 10_000_001}]));
    assert_eq!(m, "questions[0].for_ticks: must be 1 to 10000000");
    let m = refused(json!([{"changed": "/a", "for_ticks": 5}]));
    assert_eq!(m, "questions[0].for_ticks: goes only with when");
    let m = refused(json!([{"when": "/a == 1", "events": {"kind": "x"}}]));
    let kinds = "questions[0]: give exactly one of: changed, stuck, when, events, values";
    assert!(m.starts_with(kinds), "{m}");
    assert!(
        check_questions(&[json!({"when": "/@input/players/0/buttons == 1", "for_ticks": 3})])
            .is_ok()
    );
}

#[test]
fn events_are_checked() {
    assert_eq!(
        refused(json!([{"events": {"kind": ""}}])),
        "questions[0].events.kind: must not be empty"
    );
    assert!(refused(json!([{"events": {"id": 1}}])).starts_with("questions[0]: "));
    assert!(refused(json!([{"events": {"kind": "a", "tick": 1}}])).contains("unknown field"));
    assert!(
        refused(json!([{"events": {"kind": "a", "value": "x"}}])).starts_with("questions[0]: ")
    );
}

#[test]
fn values_are_checked() {
    let at = json!([1]);
    let m = refused(json!([{"values": {"pointers": [], "at": at}}]));
    assert_eq!(
        m,
        "questions[0].values.pointers: 0 given; there must be 1 to 16"
    );
    let many: Vec<String> = (0..17).map(|i| format!("/p{i}")).collect();
    let m = refused(json!([{"values": {"pointers": many, "at": at}}]));
    assert_eq!(
        m,
        "questions[0].values.pointers: 17 given; there must be 1 to 16"
    );
    let m = refused(json!([{"values": {"pointers": ["/a", "b"], "at": at}}]));
    assert!(m.starts_with("questions[0].values.pointers[1]: "), "{m}");
    let m = refused(json!([{"values": {"pointers": ["/a"], "at": []}}]));
    assert_eq!(m, "questions[0].values.at: 0 given; there must be 1 to 64");
    let ticks: Vec<u32> = (0..65).collect();
    let m = refused(json!([{"values": {"pointers": ["/a"], "at": ticks}}]));
    assert_eq!(m, "questions[0].values.at: 65 given; there must be 1 to 64");
    for at in [json!([3, 2]), json!([2, 2])] {
        let m = refused(json!([{"values": {"pointers": ["/a"], "at": at}}]));
        assert_eq!(
            m,
            "questions[0].values.at: ticks must increase without repeats"
        );
    }
    assert!(check_questions(&[json!({"values": {"pointers": [""], "at": [0]}})]).is_ok());
}

#[test]
fn values_at_must_be_within_from_and_to() {
    let config: Value = serde_json::from_str(PONG).unwrap();
    let mut s = Session::<Pong>::from_json(config, 1, 60).unwrap();
    for _ in 0..50 {
        s.step(&Inputs::default());
    }
    let dir = std::env::temp_dir().join(format!(
        "linterna-rq-vmore-{}-{}",
        std::process::id(),
        next_dir()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("run.json");
    std::fs::write(&path, serde_json::to_string(&s.record()).unwrap()).unwrap();
    let mut engine = Engine::new(Registry {
        entries: vec![entry::<Pong>(PONG, "Pong")],
    });
    for (at, from, to, bad) in [(5, 10, 40, 5), (45, 10, 40, 45), (51, 0, 50, 51)] {
        let q = json!([{"changed": "/ball"}, {"values": {"pointers": ["/ball"], "at": [at]}}]);
        let cmd = Command::Query {
            path: path.clone(),
            questions: q.as_array().unwrap().clone(),
            from: Some(from),
            to: Some(to),
        };
        let e = engine.execute(cmd, &NoProgress).unwrap_err();
        assert_eq!(e.code, ErrorCode::BadInputs);
        let want =
            format!("questions[1].values.at: tick {bad} is outside from..=to, {from}..={to}");
        assert_eq!(e.message, want);
    }
}
