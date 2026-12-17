//! Review fix: `reproduce` refuses a report whose digest list does not name each evaluation (contract rule 20), so it
//! never reports success having checked less than the whole report.

use goals::conformance::{Corridor, CorridorBot};
use goals::evaluate::evaluate;
use goals::exec::LocalPool;
use goals::report::{Report, Source, Tree};
use goals::reproduce::reproduce;
use goals::runner::{GoalRunner, runner};
use goals::{Candidate, GoalsError, GoalsFile};
use serde_json::json;

const RUNNER: GoalRunner = runner::<Corridor, CorridorBot>("corridor-runner", "runs right");

#[test]
fn a_short_or_misnamed_digest_list_is_refused() {
    let f: GoalsFile = serde_json::from_value(json!({
        "version": 1, "game": "corridor", "seed": 9,
        "config": { "window": 26, "length": 200, "panic_seeds": [] },
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "novice": "novice" },
        "run": { "stops": [{ "event": { "kind": "died" } }], "max_seconds": 30 },
        "metrics": { "death": { "time_to": { "event": { "kind": "died" } } } },
        "goals": [{ "name": "a", "profile": "novice", "metric": "death", "stat": { "rate": "reached" }, "target": { "at_least": 1 }, "unit": "per_mille" }]
    }))
    .unwrap();
    let f = RUNNER.load(&f, &json!({})).unwrap();
    let e = evaluate(
        &f,
        &RUNNER,
        &mut LocalPool { jobs: 2 },
        &Candidate::base(0),
        0..16,
    )
    .unwrap();
    let source = Source {
        engine_commit: "c".into(),
        engine_tree: Tree::Clean,
        game_crate: "goals".into(),
        game_commit: "c".into(),
        game_tree: Tree::Clean,
        cargo_lock: "l".into(),
        rustc: "r".into(),
    };
    let report = Report::evaluation(&f, &RUNNER, source, &e, [0, 16], None).unwrap();
    assert_eq!(
        reproduce(&report, &RUNNER, &mut LocalPool { jobs: 2 })
            .unwrap()
            .mismatch,
        None
    );
    let mut short = report.clone();
    short.provenance.digests.clear();
    let mut renamed = report.clone();
    renamed.provenance.digests[0].name = "other".into();
    for bad in [short, renamed] {
        let error = reproduce(&bad, &RUNNER, &mut LocalPool { jobs: 2 }).unwrap_err();
        assert!(
            matches!(&error, GoalsError::Invalid { .. }) && error.to_string().contains("digests"),
            "{error}"
        );
    }
}
