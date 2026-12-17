//! DG-10b: `linterna goals tune`, `query` and `evaluate --bench` (contract rules 26 and 30; test 24's `tune` and
//! `query` cases).

use app::cli::{EvaluateArgs, GoalsCommand, QueryArgs, Subcommands, Tool, TuneArgs};
use app::goals_tune::{bench, query, tune};
use app::registry::Catalog;
use clap::Parser;
use goals::conformance::{Corridor, CorridorBot};
use goals::report::Report;
use goals::runner;
use serde_json::{Value, json};
use std::path::PathBuf;

fn catalog() -> Catalog {
    Catalog::new()
        .game::<Corridor>(
            r#"{ "window": 26, "length": 200, "panic_seeds": [] }"#,
            "a corridor",
        )
        .bot(runner::<Corridor, CorridorBot>(
            "corridor-runner",
            "runs right",
        ))
        .unwrap()
}

fn setup(name: &str, max_runs: u64) -> (PathBuf, PathBuf) {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("corridor.goals.json");
    let doc = json!({
        "version": 1, "game": "corridor", "seed": 9,
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "novice": "novice" },
        "run": { "stops": [{ "event": { "kind": "died" } }, { "event": { "kind": "cleared" } }], "max_seconds": 30 },
        "metrics": { "death": { "time_to": { "event": { "kind": "died" } } } },
        "goals": [{ "name": "deaths", "profile": "novice", "metric": "death", "stat": { "rate": "reached" },
                    "target": { "between": [100, 200] }, "unit": "per_mille" }],
        "params": [{ "pointer": "/window", "kind": "int", "min": "20", "max": "52", "step": "4" }],
        "budget": { "runs_per_eval": 32, "max_runs": max_runs }
    });
    std::fs::write(&file, serde_json::to_string_pretty(&doc).unwrap()).unwrap();
    (root, file)
}

fn tune_args(file: &std::path::Path, out: Option<PathBuf>) -> TuneArgs {
    TuneArgs {
        file: file.to_path_buf(),
        out,
        jobs: Some(2),
    }
}

#[test]
fn tune_writes_a_report_with_its_search_log() {
    let (root, file) = setup("goals_cli_tune", 2000);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let path = tune(
        &catalog(),
        &tune_args(&file, None),
        &root,
        &mut out,
        &mut err,
    )
    .unwrap();
    let out = String::from_utf8(out).unwrap();
    assert_eq!(out.lines().last().unwrap(), path.display().to_string());
    let err = String::from_utf8(err).unwrap();
    assert!(
        err.lines().filter(|l| l.starts_with("step ")).count() >= 3,
        "progress per step: {err}"
    );
    let report = Report::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert!(report.stop.is_some() && report.spent.is_some());
    let names: Vec<&str> = report.evaluations.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["held_out_base", "held_out_chosen"]);
    let digest = report.evaluations[1].evaluation.digest.to_hex();
    assert_eq!(
        path,
        root.join(".linterna/goals")
            .join(format!("corridor-{digest}"))
            .join("report.json")
    );
    // The search log is in the report and, one JSON line per step, beside it.
    let lines = std::fs::read_to_string(path.with_file_name("search-log.jsonl")).unwrap();
    assert_eq!(lines.lines().count(), report.search_log.len());
    let first: Value = serde_json::from_str(lines.lines().next().unwrap()).unwrap();
    assert_eq!(first["phase"], "base");
    // The same tune again gives the same folder.
    let again = tune(
        &catalog(),
        &tune_args(&file, None),
        &root,
        &mut Vec::new(),
        &mut Vec::new(),
    )
    .unwrap();
    assert_eq!(again, path);

    // `query` answers over the kept replays, one JSON line per replay.
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let args = QueryArgs {
        report: path.clone(),
        condition: "/x >= 40".into(),
    };
    query(&catalog(), &args, &mut out, &mut err).unwrap();
    let out = String::from_utf8(out).unwrap();
    let kept: Vec<_> = report.kept.iter().filter(|k| k.path.is_some()).collect();
    assert_eq!(out.lines().count(), kept.len());
    for (line, k) in out.lines().zip(&kept) {
        let v: Value = serde_json::from_str(line).unwrap();
        assert_eq!(v["replay"], json!(k.path.as_ref().unwrap()));
        assert_eq!(v["run"], k.run);
        let first = v["first_tick"].as_u64();
        let count = v["count"].as_u64().unwrap();
        assert_eq!(first.is_some(), count > 0, "{v}");
    }
    let bad = QueryArgs {
        report: path,
        condition: "x is big".into(),
    };
    assert!(query(&catalog(), &bad, &mut Vec::new(), &mut Vec::new()).is_err());
}

#[test]
fn a_tune_without_max_runs_is_refused_and_a_failed_tune_keeps_its_log() {
    let (root, file) = setup("goals_cli_tune_bad", 2000);
    let mut doc: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    doc["budget"].as_object_mut().unwrap().remove("max_runs");
    std::fs::write(&file, doc.to_string()).unwrap();
    let error = tune(
        &catalog(),
        &tune_args(&file, None),
        &root,
        &mut Vec::new(),
        &mut Vec::new(),
    )
    .unwrap_err();
    assert!(error.to_string().contains("max_runs"), "{error}");
    // A run that panics in the held-out runs fails the tune after its search; the partial log is kept.
    let (root, file) = setup("goals_cli_tune_fail", 2000);
    let mut doc: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let held_out = goals::game_seed(9, 1_000_000);
    doc["config"] = json!({ "window": 26, "length": 200, "panic_seeds": [held_out] });
    std::fs::write(&file, doc.to_string()).unwrap();
    let error = tune(
        &catalog(),
        &tune_args(&file, None),
        &root,
        &mut Vec::new(),
        &mut Vec::new(),
    )
    .unwrap_err();
    let partial = root.join(".linterna/goals/corridor-partial/search-log.jsonl");
    assert!(
        error.to_string().contains(&partial.display().to_string()),
        "{error}"
    );
    assert!(
        std::fs::read_to_string(partial).unwrap().lines().count() >= 2,
        "the search's steps are kept"
    );
}

#[test]
fn bench_prints_throughput() {
    let (root, file) = setup("goals_cli_bench", 2000);
    let args = EvaluateArgs {
        file,
        out: Some(root.join("bench")),
        jobs: Some(2),
        runs: Some(16),
        set: vec![],
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let path = bench(&catalog(), &args, &root, &mut out, &mut err).unwrap();
    assert!(path.exists(), "the bench writes its report too");
    let out = String::from_utf8(out).unwrap();
    for key in ["runs per second", "ticks per second", "parallel efficiency"] {
        assert!(out.contains(key), "{key}: {out}");
    }
}

#[test]
fn the_command_line_parses_tune_and_query() {
    let tool = Tool::parse_from([
        "linterna",
        "goals",
        "tune",
        "x.goals.json",
        "--jobs",
        "2",
        "--out",
        "o",
    ]);
    let Subcommands::Goals(g) = tool.command else {
        panic!("goals")
    };
    let GoalsCommand::Tune(a) = g.command else {
        panic!("tune")
    };
    assert_eq!(
        (a.file, a.jobs, a.out),
        (
            PathBuf::from("x.goals.json"),
            Some(2),
            Some(PathBuf::from("o"))
        )
    );
    let tool = Tool::parse_from(["linterna", "goals", "query", "r.json", "/x >= 3"]);
    let Subcommands::Goals(g) = tool.command else {
        panic!("goals")
    };
    let GoalsCommand::Query(a) = g.command else {
        panic!("query")
    };
    assert_eq!(
        (a.report, a.condition),
        (PathBuf::from("r.json"), "/x >= 3".to_string())
    );
    let tool = Tool::parse_from(["linterna", "goals", "evaluate", "x.goals.json", "--bench"]);
    let Subcommands::Goals(g) = tool.command else {
        panic!("goals")
    };
    assert!(g.bench && matches!(g.command, GoalsCommand::Evaluate(_)));
}
