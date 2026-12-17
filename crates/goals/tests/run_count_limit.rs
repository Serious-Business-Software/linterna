//! Review fix: an evaluation runs at most `MAX_RUNS` runs per profile (contract rule 2), whoever calls it.

use goals::conformance::{Corridor, CorridorBot};
use goals::evaluate::evaluate;
use goals::exec::LocalPool;
use goals::runner::{GoalRunner, runner};
use goals::{Candidate, GoalsError, GoalsFile, MAX_RUNS};
use serde_json::json;

const RUNNER: GoalRunner = runner::<Corridor, CorridorBot>("corridor-runner", "runs right");

#[test]
fn more_than_max_runs_is_refused_before_any_run() {
    let f: GoalsFile = serde_json::from_value(json!({
        "version": 1, "game": "corridor", "seed": 5,
        "config": { "window": 30, "length": 440, "panic_seeds": [] },
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "a": "novice" },
        "run": { "stops": [{ "event": { "kind": "died" } }], "max_seconds": 20 },
        "metrics": { "death": { "time_to": { "event": { "kind": "died" } } } },
        "goals": [{ "name": "a", "profile": "a", "metric": "death", "stat": { "percentile": 50 }, "target": { "at_least": 1 }, "unit": "seconds" }]
    }))
    .unwrap();
    let file = RUNNER.load(&f, &json!({})).unwrap();
    let error = evaluate(
        &file,
        &RUNNER,
        &mut LocalPool::new(Some(1)),
        &Candidate::base(0),
        7..7 + MAX_RUNS + 1,
    )
    .unwrap_err();
    assert!(
        matches!(&error, GoalsError::Invalid { .. }) && error.to_string().contains("1000000"),
        "{error}"
    );
}
