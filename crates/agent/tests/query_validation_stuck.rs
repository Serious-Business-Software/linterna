//! Replay-queries contract test 11, RQ-2c part: `stuck`'s fields are checked by path, two kinds at once are refused,
//! and an ordered comparison on a value that is not an integer fails naming its state tick.

use agent::query::{Ask, Duration, check_questions};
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

fn refused(question: Value) -> String {
    let err = check_questions(&[question]).unwrap_err();
    assert_eq!(err.code, ErrorCode::BadInputs, "{}", err.message);
    err.message
}

#[test]
fn a_good_stuck_question_is_read_whole() {
    let q = json!({"stuck": {"pointer": "/p", "seconds": 5, "within": 3, "while": "/@input/players/0/axis/0 == 1"}});
    let asked = check_questions(&[q]).unwrap();
    let Ask::Stuck {
        pointer,
        least,
        within,
        while_,
    } = &asked[0].ask
    else {
        panic!("not a stuck question");
    };
    assert_eq!(
        (pointer.as_str(), *least, *within),
        ("/p", Duration::Seconds(5), 3)
    );
    let c = while_.as_ref().unwrap();
    assert!(c.on_input);
    assert_eq!(c.condition.pointer, "/players/0/axis/0");
    assert_eq!(asked[0].ask.kind(), "stuck");
    assert!(asked[0].ask.reads_state() && asked[0].ask.reads_input());
    let only_inputs = json!({"stuck": {"pointer": "/@input/players/0/axis", "ticks": 9}});
    let asked = check_questions(&[only_inputs]).unwrap();
    assert!(!asked[0].ask.reads_state(), "only inputs: no state is read");
}

#[test]
fn stuck_fields_are_checked_by_path() {
    let m = refused(json!({"changed": "/x", "stuck": {"pointer": "/x", "ticks": 1}}));
    assert!(m.starts_with("questions[0]: give exactly one of"), "{m}");
    let m = refused(json!({"stuck": {"pointer": "/x"}}));
    assert!(
        m.starts_with("questions[0].stuck: give exactly one of seconds and ticks"),
        "{m}"
    );
    let m = refused(json!({"stuck": {"pointer": "/x", "seconds": 1, "ticks": 1}}));
    assert!(
        m.starts_with("questions[0].stuck: give exactly one of seconds and ticks"),
        "{m}"
    );
    let m = refused(json!({"stuck": {"pointer": "/x", "seconds": 0}}));
    assert!(m.starts_with("questions[0].stuck.seconds: "), "{m}");
    let m = refused(json!({"stuck": {"pointer": "/x", "seconds": 3601}}));
    assert!(m.starts_with("questions[0].stuck.seconds: "), "{m}");
    let m = refused(json!({"stuck": {"pointer": "/x", "ticks": 10_000_001}}));
    assert!(m.starts_with("questions[0].stuck.ticks: "), "{m}");
    let m = refused(json!({"stuck": {"pointer": "", "ticks": 1}}));
    assert!(m.starts_with("questions[0].stuck.pointer: "), "{m}");
    let m = refused(json!({"stuck": {"pointer": "/x", "ticks": 1, "while": "/alive"}}));
    assert!(m.starts_with("questions[0].stuck.while: "), "{m}");
    let m = refused(json!({"stuck": {"pointer": "/x", "ticks": 1, "within": -1}}));
    assert!(m.starts_with("questions[0]: "), "{m}");
    let m = refused(json!({"stuck": {"pointer": "/x", "ticks": 1, "for": 2}}));
    assert!(m.contains("unknown field `for`"), "{m}");
}

#[test]
fn an_ordered_comparison_on_an_array_fails_at_its_state_tick() {
    let config: Value = serde_json::from_str(PONG).unwrap();
    let mut s = Session::<Pong>::from_json(config, 1, 60).unwrap();
    for _ in 0..20 {
        s.step(&Inputs::default());
    }
    let dir = std::env::temp_dir().join(format!(
        "linterna-rq-valstuck-{}-{}",
        std::process::id(),
        next_dir()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("run.json");
    std::fs::write(&path, serde_json::to_string(&s.record()).unwrap()).unwrap();
    let mut engine = Engine::new(Registry {
        entries: vec![entry::<Pong>(PONG, "Pong")],
    });
    let q = json!({"name": "bad", "stuck": {"pointer": "/scores", "ticks": 1, "while": "/@input/players/0/axis >= 1"}});
    let cmd = Command::Query {
        path,
        questions: vec![q],
        from: None,
        to: None,
    };
    let err = engine.execute(cmd, &NoProgress).unwrap_err();
    assert_eq!(err.code, ErrorCode::BadInputs);
    assert!(
        err.message.starts_with("question \"bad\" at tick 1: "),
        "{}",
        err.message
    );
}
