//! DG-7a1: the report model and `report.json` (contract rule 20; test 21 without kept replays or `reproduce`).

use goals::conformance::{Corridor, CorridorBot};
use goals::evaluate::evaluate;
use goals::exec::LocalPool;
use goals::report::{Report, Source, Timing, Tree};
use goals::runner::{GoalRunner, runner};
use goals::search_log::SearchLog;
use goals::tune::tune;
use goals::{Candidate, GoalsFile, ResolvedFile};
use serde_json::{Value, json};

const RUNNER: GoalRunner = runner::<Corridor, CorridorBot>("corridor-runner", "runs right");

fn file() -> ResolvedFile {
    let f: GoalsFile = serde_json::from_value(json!({
        "version": 1, "game": "corridor", "seed": 9,
        "config": { "window": 26, "length": 200, "panic_seeds": [] },
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "novice": "novice" },
        "run": { "stops": [{ "event": { "kind": "died" } }, { "event": { "kind": "cleared" } }], "max_seconds": 30 },
        "metrics": { "death": { "time_to": { "event": { "kind": "died" } } } },
        "goals": [
            { "name": "deaths", "profile": "novice", "metric": "death", "stat": { "rate": "reached" },
              "target": { "between": [100, 200] }, "unit": "per_mille" },
            { "name": "late", "profile": "novice", "metric": "death", "stat": { "percentile": 50 },
              "target": { "at_least": 2 }, "unit": "seconds" }
        ],
        "params": [{ "pointer": "/window", "kind": "int", "min": "20", "max": "52", "step": "1" }],
        "budget": { "runs_per_eval": 64, "max_runs": 3000 }
    }))
    .unwrap();
    RUNNER.load(&f, &json!({})).unwrap()
}

fn source(tree: Tree) -> Source {
    Source {
        engine_commit: "0123abcd".into(),
        engine_tree: tree,
        game_crate: "goals".into(),
        game_commit: "0123abcd".into(),
        game_tree: Tree::Clean,
        cargo_lock: "feedface".into(),
        rustc: "rustc 1.95.0".into(),
    }
}

fn tuned(timing: Timing) -> Report {
    let f = file();
    let mut log = SearchLog::default();
    let result = tune(&f, &RUNNER, &mut LocalPool { jobs: 3 }, &mut |s| {
        log.push(s)
    })
    .unwrap();
    log.finish(&result);
    Report::tune(
        &f,
        &RUNNER,
        source(Tree::Clean),
        &result,
        &log,
        Some(timing),
    )
    .unwrap()
}

fn without_timing(report: &Report) -> Value {
    let mut v = serde_json::to_value(report).unwrap();
    v.as_object_mut().unwrap().remove("timing");
    v
}

#[test]
fn report_is_complete() {
    let report = tuned(Timing {
        started: "2026-12-17T10:00:00Z".into(),
        seconds: 3,
        runs_per_second: 900,
    });
    let v = serde_json::to_value(&report).unwrap();
    for key in ["provenance", "goals", "search_log", "evaluations", "timing"] {
        assert!(v.get(key).is_some(), "{key}");
    }
    assert_eq!(v["provenance"]["engine_commit"], "0123abcd");
    assert_eq!(v["provenance"]["engine_tree"], "clean");
    assert_eq!(v["provenance"]["file"]["file"]["seed"], 9);
    // The reported evaluations are the held-out ones, with their digests under provenance.
    assert_eq!(report.evaluations.len(), 2);
    let names: Vec<&str> = report.evaluations.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, vec!["held_out_base", "held_out_chosen"]);
    for (e, d) in report.evaluations.iter().zip(&report.provenance.digests) {
        assert_eq!(e.runs, [1_000_000, 1_000_128]);
        assert_eq!(
            (d.name.as_str(), d.runs, d.digest.as_str()),
            (
                e.name.as_str(),
                e.runs,
                e.evaluation.digest.to_hex().as_str()
            )
        );
    }
    // Goal rows: before is the base, after the chosen candidate, both on held-out runs.
    assert_eq!(report.goals.len(), 2);
    assert_eq!(report.goals[0].name, "deaths");
    assert_eq!(report.goals[0].profile, "novice");
    assert_eq!(
        report.goals[0].after,
        report.evaluations[1].evaluation.goals[0]
    );
    assert_eq!(
        report.goals[0].before.as_ref(),
        Some(&report.evaluations[0].evaluation.goals[0])
    );
    assert!(
        report.goals[0].search.is_some(),
        "the chosen candidate's search-range status is kept for comparison"
    );
    assert!(!report.search_log.is_empty());
    assert!(report.search_log.iter().any(|s| s.range[0] == 1_000_000));
    // Read back, it is the same report.
    let back = Report::from_json(&serde_json::to_string(&report).unwrap()).unwrap();
    assert_eq!(serde_json::to_value(&back).unwrap(), v);

    // Two reports of the same tune differ only under `timing`.
    let other = tuned(Timing {
        started: "2026-12-18T09:00:00Z".into(),
        seconds: 9,
        runs_per_second: 300,
    });
    assert_ne!(serde_json::to_value(&other).unwrap(), v);
    assert_eq!(without_timing(&other), without_timing(&report));
}

#[test]
fn evaluation_reports() {
    let f = file();
    let e = evaluate(
        &f,
        &RUNNER,
        &mut LocalPool { jobs: 2 },
        &Candidate::base(1),
        0..64,
    )
    .unwrap();
    let report = Report::evaluation(&f, &RUNNER, source(Tree::Dirty), &e, [0, 64], None).unwrap();
    assert_eq!(report.evaluations.len(), 1);
    assert_eq!(report.evaluations[0].name, "evaluation");
    assert!(
        report
            .goals
            .iter()
            .all(|g| g.before.is_none() && g.search.is_none())
    );
    assert!(report.search_log.is_empty());
    assert!(
        serde_json::to_value(&report)
            .unwrap()
            .get("timing")
            .is_none()
    );
    // The report writes report.json into a folder.
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("goals_report");
    std::fs::create_dir_all(&dir).unwrap();
    let path = report.write_json(&dir).unwrap();
    assert_eq!(path, dir.join("report.json"));
    let back = Report::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(
        serde_json::to_value(&back).unwrap(),
        serde_json::to_value(&report).unwrap()
    );
}
