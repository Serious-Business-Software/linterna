//! Review R4e: a goals file may have at most `resolve::MAX_LIST` (256) stops, metrics, profiles and heat maps, so the
//! numbers records store for them as `u16` (the stop that ended a run, a goal's metric and profile, a position's map)
//! cannot wrap.

use goals::conformance::{Corridor, CorridorBot};
use goals::resolve::MAX_LIST;
use goals::runner::{GoalRunner, runner};
use goals::{GoalsError, GoalsFile};
use serde_json::{Map, Value, json};

const RUNNER: GoalRunner = runner::<Corridor, CorridorBot>("corridor-runner", "runs right");

fn base() -> Value {
    json!({
        "version": 1, "game": "corridor", "seed": 5,
        "config": { "window": 26, "length": 300, "panic_seeds": [] },
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "novice": "novice" },
        "run": { "stops": [{ "event": { "kind": "died" } }], "max_seconds": 10 },
        "metrics": { "death": { "time_to": { "event": { "kind": "died" } } } },
        "goals": [{ "name": "a", "profile": "novice", "metric": "death", "stat": { "rate": "reached" }, "target": { "at_least": 1 }, "unit": "per_mille" }]
    })
}

fn errors(v: Value) -> Vec<GoalsError> {
    let f: GoalsFile = serde_json::from_value(v).unwrap();
    match RUNNER.load(&f, &json!({})) {
        Ok(_) => Vec::new(),
        Err(e) => e,
    }
}

fn names(n: usize, value: Value) -> Value {
    Value::Object(
        (0..n)
            .map(|i| (format!("m{i}"), value.clone()))
            .collect::<Map<_, _>>(),
    )
}

#[test]
fn lists_longer_than_the_cap_are_refused_naming_the_list() {
    assert_eq!(MAX_LIST, 256);
    let n = MAX_LIST + 1;
    let mut stops = base();
    stops["run"]["stops"] = Value::Array(vec![json!({ "event": { "kind": "died" } }); n]);
    let mut metrics = base();
    let mut all = names(n, json!({ "count": { "kind": "jumped" } }));
    all["death"] = json!({ "time_to": { "event": { "kind": "died" } } });
    metrics["metrics"] = all;
    let mut profiles = base();
    let mut all = names(n, json!("novice"));
    all["novice"] = json!("novice");
    profiles["profiles"] = all;
    let mut maps = base();
    let map = json!({ "name": "d", "event": { "kind": "died" }, "cell": "10" });
    maps["report"] = json!({ "heat_maps": vec![map; n] });
    for (v, field) in [
        (stops, "run.stops"),
        (metrics, "metrics"),
        (profiles, "profiles"),
        (maps, "report.heat_maps"),
    ] {
        let e = errors(v);
        let hit = e.iter().any(|e| matches!(e, GoalsError::Invalid { field: f, reason } if f == field && reason.contains("256")));
        assert!(hit, "{field}: {e:?}");
    }
    // At the cap is fine.
    let mut at = base();
    at["run"]["stops"] = Value::Array(vec![json!({ "event": { "kind": "died" } }); MAX_LIST]);
    assert!(errors(at).is_empty());
}
