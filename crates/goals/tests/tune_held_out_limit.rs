//! Review fix: a tune's held-out evaluation runs `2 * runs_per_eval` runs per profile (rule 24), which must stay within
//! rule 2's limit, so a file with parameters takes `runs_per_eval` up to `MAX_RUNS / 2`, refused at load.

use goals::conformance::{Corridor, CorridorBot};
use goals::runner::{GoalRunner, runner};
use goals::{GoalsFile, MAX_RUNS};
use serde_json::json;

const RUNNER: GoalRunner = runner::<Corridor, CorridorBot>("corridor-runner", "runs right");

fn file(runs_per_eval: u32, params: bool) -> GoalsFile {
    let params = match params {
        true => {
            json!([{ "pointer": "/window", "kind": "int", "min": "20", "max": "52", "step": "1" }])
        }
        false => json!([]),
    };
    serde_json::from_value(json!({
        "version": 1, "game": "corridor", "seed": 9,
        "config": { "window": 26, "length": 200, "panic_seeds": [] },
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "novice": "novice" },
        "run": { "stops": [{ "event": { "kind": "died" } }], "max_seconds": 30 },
        "metrics": { "death": { "time_to": { "event": { "kind": "died" } } } },
        "goals": [{ "name": "a", "profile": "novice", "metric": "death", "stat": { "rate": "reached" }, "target": { "at_least": 1 }, "unit": "per_mille" }],
        "params": params,
        "budget": { "runs_per_eval": runs_per_eval, "max_runs": 10_000_000 }
    }))
    .unwrap()
}

#[test]
fn a_tune_whose_held_out_runs_would_pass_the_limit_is_refused_at_load() {
    let half = MAX_RUNS / 2;
    assert!(RUNNER.load(&file(half, true), &json!({})).is_ok());
    let errors = RUNNER.load(&file(half + 1, true), &json!({})).unwrap_err();
    let text: Vec<String> = errors.iter().map(ToString::to_string).collect();
    assert!(
        text.iter()
            .any(|e| e.contains("budget.runs_per_eval") && e.contains("500000")),
        "{text:?}"
    );
    // A file that is only evaluated keeps rule 2's whole range.
    assert!(RUNNER.load(&file(half + 1, false), &json!({})).is_ok());
}
