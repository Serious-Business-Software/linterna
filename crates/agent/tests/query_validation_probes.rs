//! Replay-queries contract test 11, RQ-4b part: `probes` fields are checked with their paths.

use agent::ErrorCode;
use agent::query::{Ask, check_questions};
use serde_json::{Value, json};

fn refused(q: Value) -> String {
    let e = check_questions(q.as_array().unwrap()).unwrap_err();
    assert_eq!(e.code, ErrorCode::BadInputs, "{}", e.message);
    e.message
}

#[test]
fn probes_fields_are_checked() {
    let m = refused(json!([{"probes": {"kind": ""}}]));
    assert_eq!(m, "questions[0].probes.kind: must not be empty");
    assert!(refused(json!([{"probes": {"kind": "a", "tick": 1}}])).contains("unknown field"));
    assert!(refused(json!([{"probes": {"id": -1}}])).starts_with("questions[0]: "));
    assert!(refused(json!([{"probes": {"kind": 3}}])).starts_with("questions[0]: "));
    let m = refused(json!([{"probes": {}, "changed": "/a"}]));
    assert_eq!(
        m,
        "questions[0]: give exactly one of: changed, stuck, when, events, values, probes"
    );
    let m = refused(json!([{"probes": {}, "for_ticks": 2}]));
    assert_eq!(m, "questions[0].for_ticks: goes only with when");
    let asked = check_questions(&[
        json!({"probes": {}}),
        json!({"probes": {"kind": "a.b", "id": 7}}),
    ])
    .unwrap();
    assert!(matches!(&asked[0].ask, Ask::Probes(p) if p.kind.is_none() && p.id.is_none()));
    assert!(
        matches!(&asked[1].ask, Ask::Probes(p) if p.kind.as_deref() == Some("a.b") && p.id == Some(7))
    );
    assert_eq!(asked[1].ask.kind(), "probes");
    assert!(!asked[0].ask.reads_state() && !asked[0].ask.reads_input());
}
