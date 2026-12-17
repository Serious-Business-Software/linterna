//! Review fix: kept-replay selection when profiles saw different category values (contract rule 19).

use goals::conformance::{Corridor, CorridorBot};
use goals::evaluate::evaluate;
use goals::exec::LocalPool;
use goals::keep::select;
use goals::runner::{GoalRunner, runner};
use goals::{Candidate, GoalsFile};
use serde_json::json;

const RUNNER: GoalRunner = runner::<Corridor, CorridorBot>("corridor-runner", "runs right");

/// Two profiles; the records of profile `spikes` all die to spikes (`cause` 2), the other's all to pits (`cause` 1).
fn kept_with_spikes_in(spikes: u16) -> Vec<(String, Vec<String>)> {
    let f: GoalsFile = serde_json::from_value(json!({
        "version": 1, "game": "corridor", "seed": 5,
        "config": { "window": 30, "length": 440, "panic_seeds": [] },
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "a": "novice", "b": "novice" },
        "run": { "stops": [{ "event": { "kind": "died" } }, { "event": { "kind": "cleared" } }], "max_seconds": 20 },
        "metrics": {
            "cause": { "category": { "event": "died", "field": "value", "names": { "pit": 1, "spike": 2 } } },
            "death": { "time_to": { "event": { "kind": "died" } } }
        },
        "goals": [
            { "name": "a", "profile": "a", "metric": "death", "stat": { "percentile": 50 }, "target": { "at_least": 1 }, "unit": "seconds" },
            { "name": "b", "profile": "b", "metric": "death", "stat": { "percentile": 50 }, "target": { "at_least": 1 }, "unit": "seconds" }
        ]
    }))
    .unwrap();
    let file = RUNNER.load(&f, &json!({})).unwrap();
    let mut e = evaluate(
        &file,
        &RUNNER,
        &mut LocalPool::new(Some(2)),
        &Candidate::base(0),
        0..16,
    )
    .unwrap();
    for r in &mut e.records {
        r.metrics[0] = Some(if r.profile == spikes { 2 } else { 1 });
    }
    // Profile `spikes` also has one pit death, so it has one more category value than the other.
    let first = e.records.iter_mut().find(|r| r.profile == spikes).unwrap();
    first.metrics[0] = Some(1);
    select(&file, &e)
        .into_iter()
        .map(|k| (k.profile, k.reasons))
        .collect()
}

#[test]
fn a_profile_with_more_category_values_keeps_them_and_does_not_panic() {
    for spikes in [0, 1] {
        let kept = kept_with_spikes_in(spikes);
        let name = ["a", "b"][usize::from(spikes)];
        let spike = kept
            .iter()
            .filter(|(p, reasons)| p == name && reasons.iter().any(|r| r == "cause is spike"));
        assert_eq!(spike.count(), 3, "profile {name}: {kept:?}");
        // Every profile keeps its stop groups whatever its category values.
        for p in ["a", "b"] {
            let stops = kept.iter().filter(|(q, reasons)| {
                q == p && reasons.iter().any(|r| r.starts_with("stopped by"))
            });
            assert!(stops.count() > 0, "profile {p}: {kept:?}");
        }
    }
}
