//! Review fix: a goals file's `budget.jobs` sets the threads when `--jobs` is not given (contract rule 17).

use app::cli::EvaluateArgs;
use app::goals_tune::bench;
use app::registry::Catalog;
use goals::conformance::{Corridor, CorridorBot};
use goals::runner;
use serde_json::json;

const CONFIG: &str = r#"{ "window": 26, "length": 300, "panic_seeds": [] }"#;

#[test]
fn budget_jobs_is_used_unless_jobs_is_given() {
    let catalog = Catalog::new()
        .game::<Corridor>(CONFIG, "a corridor")
        .bot(runner::<Corridor, CorridorBot>(
            "corridor-runner",
            "runs right",
        ))
        .unwrap();
    let root = std::env::temp_dir().join(format!("linterna-goals-jobs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("corridor.goals.json");
    std::fs::write(&file, json!({
        "version": 1, "game": "corridor", "seed": 6,
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "novice": "novice" },
        "run": { "stops": [{ "event": { "kind": "died" } }], "max_seconds": 10 },
        "metrics": { "death": { "time_to": { "event": { "kind": "died" } } } },
        "goals": [{ "name": "a", "profile": "novice", "metric": "death", "stat": { "rate": "reached" }, "target": { "at_least": 1 }, "unit": "per_mille" }],
        "budget": { "runs_per_eval": 16, "jobs": 3 }
    }).to_string()).unwrap();
    for (jobs, want) in [(None, 3), (Some(2), 2)] {
        let args = EvaluateArgs {
            file: file.clone(),
            out: Some(root.join(format!("out-{want}"))),
            jobs,
            runs: None,
            set: vec![],
        };
        let mut err = Vec::new();
        bench(&catalog, &args, &root, &mut Vec::new(), &mut err).unwrap();
        let err = String::from_utf8(err).unwrap();
        assert!(
            err.contains(&format!("the same on {want} jobs")),
            "{jobs:?}: {err}"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}
