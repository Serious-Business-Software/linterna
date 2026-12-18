//! Review fix: `goals query` reads only replays inside the report's folder, whatever `report.json` says.

use app::cli::{EvaluateArgs, QueryArgs};
use app::goals_cmd::evaluate;
use app::goals_tune::query;
use app::registry::Catalog;
use goals::conformance::{Corridor, CorridorBot};
use goals::runner;
use serde_json::{Value, json};
use std::path::PathBuf;

#[test]
fn a_kept_path_leaving_the_report_folder_is_refused() {
    let catalog = Catalog::new()
        .game::<Corridor>(
            r#"{ "window": 26, "length": 200, "panic_seeds": [] }"#,
            "a corridor",
        )
        .bot(runner::<Corridor, CorridorBot>(
            "corridor-runner",
            "runs right",
        ))
        .unwrap();
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("goals_query_paths");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("corridor.goals.json");
    std::fs::write(&file, json!({
        "version": 1, "game": "corridor", "seed": 9,
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "novice": "novice" },
        "run": { "stops": [{ "event": { "kind": "died" } }], "max_seconds": 30 },
        "metrics": { "death": { "time_to": { "event": { "kind": "died" } } } },
        "goals": [{ "name": "a", "profile": "novice", "metric": "death", "stat": { "rate": "reached" }, "target": { "at_least": 1 }, "unit": "per_mille" }],
        "budget": { "runs_per_eval": 16 }
    }).to_string()).unwrap();
    let args = EvaluateArgs {
        file,
        out: Some(root.join("out")),
        jobs: Some(2),
        runs: None,
        set: vec![],
    };
    let report = evaluate(&catalog, &args, &root, &mut Vec::new(), &mut Vec::new()).unwrap();
    let ask = |report: &PathBuf| {
        let args = QueryArgs {
            report: report.clone(),
            condition: "/x >= 0".into(),
        };
        query(&catalog, &args, &mut Vec::new(), &mut Vec::new())
    };
    ask(&report).unwrap();
    // A replay outside the folder, which `query` would otherwise read.
    let outside = root.join("outside.json");
    let first: Value = serde_json::from_str(&std::fs::read_to_string(&report).unwrap()).unwrap();
    let kept = first["kept"][0]["path"].as_str().unwrap().to_string();
    std::fs::copy(root.join("out").join(&kept), &outside).unwrap();
    for bad in ["../outside.json".to_string(), outside.display().to_string()] {
        let mut v = first.clone();
        v["kept"][0]["path"] = json!(bad);
        std::fs::write(&report, v.to_string()).unwrap();
        let error = ask(&report).unwrap_err().to_string();
        assert!(
            error.contains(&bad) && error.contains("folder"),
            "{bad}: {error}"
        );
    }
}
