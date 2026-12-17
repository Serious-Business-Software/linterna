//! Names that become file names (profiles in kept replays, metrics in curves, heat maps) are plain words, so no goals
//! file can write outside its report folder.

use goals::conformance::{Corridor, CorridorBot};
use goals::runner::{GoalRunner, runner};
use goals::{GoalsError, GoalsFile};
use serde_json::{Value, json};

const RUNNER: GoalRunner = runner::<Corridor, CorridorBot>("corridor-runner", "runs right");

fn doc(profile: &str, metric: &str, map: &str) -> Value {
    json!({
        "version": 1, "game": "corridor", "seed": 5,
        "config": { "window": 26, "length": 200, "panic_seeds": [] },
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { profile: "novice" },
        "run": { "stops": [{ "event": { "kind": "died" } }], "max_seconds": 10 },
        "metrics": { metric: { "time_to": { "event": { "kind": "died" } } } },
        "goals": [{ "name": "a goal may say anything / ..", "profile": profile, "metric": metric, "stat": { "rate": "reached" },
                    "target": { "at_least": 1 }, "unit": "per_mille" }],
        "report": { "heat_maps": [{ "name": map, "event": { "kind": "died" }, "cell": "8" }] }
    })
}

fn load(d: Value) -> Result<(), Vec<GoalsError>> {
    let f: GoalsFile = serde_json::from_value(d).unwrap();
    RUNNER.load(&f, &json!({})).map(drop)
}

fn refused_at(d: Value, field: &str) {
    let errors = load(d).expect_err("refused");
    assert!(
        errors
            .iter()
            .any(|e| matches!(e, GoalsError::Invalid { field: f, .. } if f == field)),
        "{field}: {errors:?}"
    );
}

#[test]
fn plain_names_load() {
    load(doc("novice_2", "reach-x", "Deaths")).unwrap();
}

#[test]
fn names_with_path_characters_are_refused() {
    refused_at(doc("../up", "reach", "deaths"), "profiles.../up");
    refused_at(doc("novice", "a/b", "deaths"), "metrics.a/b");
    refused_at(doc("novice", "reach", ".."), "report.heat_maps[0].name");
    refused_at(doc("novice", "reach", ""), "report.heat_maps[0].name");
    refused_at(
        doc("novice", "reach", &"x".repeat(65)),
        "report.heat_maps[0].name",
    );
}
