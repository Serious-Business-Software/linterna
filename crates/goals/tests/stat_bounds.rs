//! Review R4a: a percentile outside 1..=99 (a hand-edited report or shard can carry one) gives no data instead of
//! overflowing or reading outside the values, and a goal naming a metric a record lacks is an error, not a panic.

use goals::conformance::{Corridor, CorridorBot};
use goals::evaluate::evaluate;
use goals::exec::LocalPool;
use goals::runner::{GoalRunner, runner};
use goals::stats::{Estimate, percentile};
use goals::status::{Status, goal_result, try_goal_result};
use goals::{Candidate, GoalsError, GoalsFile, ResolvedFile};
use serde_json::json;

const RUNNER: GoalRunner = runner::<Corridor, CorridorBot>("corridor-runner", "runs right");

#[test]
fn a_percentile_outside_1_to_99_has_no_data() {
    let values: Vec<Option<i64>> = (0..50).map(Some).collect();
    for p in [0, 100, 101, 1000, u32::MAX] {
        for censoring in [false, true] {
            assert_eq!(
                percentile(&values, p, censoring).estimate,
                Estimate::NoData,
                "p {p}"
            );
        }
    }
    assert!(matches!(
        percentile(&values, 50, false).estimate,
        Estimate::At(_)
    ));
}

fn file() -> ResolvedFile {
    let f: GoalsFile = serde_json::from_value(json!({
        "version": 1, "game": "corridor", "seed": 5,
        "config": { "window": 26, "length": 300, "panic_seeds": [] },
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "novice": "novice" },
        "run": { "stops": [{ "event": { "kind": "died" } }, { "event": { "kind": "cleared" } }], "max_seconds": 10 },
        "metrics": { "death": { "time_to": { "event": { "kind": "died" } } } },
        "goals": [{ "name": "a", "profile": "novice", "metric": "death", "stat": { "rate": "reached" }, "target": { "at_least": 1 }, "unit": "per_mille" }]
    }))
    .unwrap();
    RUNNER.load(&f, &json!({})).unwrap()
}

#[test]
fn a_metric_a_record_lacks_is_an_error() {
    let file = file();
    let e = evaluate(
        &file,
        &RUNNER,
        &mut LocalPool::new(Some(1)),
        &Candidate::base(0),
        0..16,
    )
    .unwrap();
    assert!(try_goal_result(&file, &file.goals[0], &e.records).is_ok());
    let mut goal = file.goals[0].clone();
    goal.metric = 7;
    let error = try_goal_result(&file, &goal, &e.records);
    assert!(
        matches!(error, Err(GoalsError::Invalid { .. })),
        "{error:?}"
    );
    let lenient = goal_result(&file, &goal, &e.records);
    assert_eq!(
        (lenient.estimate, lenient.status),
        (Estimate::NoData, Status::Uncertain)
    );
    assert!(lenient.warning.unwrap().contains("metric 7"));
    let mut short = e.records.clone();
    short[3].metrics.clear();
    let error = try_goal_result(&file, &file.goals[0], &short);
    assert!(
        matches!(error, Err(GoalsError::Invalid { .. })),
        "{error:?}"
    );
}
