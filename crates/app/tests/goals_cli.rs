//! DG-10a1: `linterna goals evaluate` (contract rule 26; test 24's `evaluate` cases).

use app::cli::{EvaluateArgs, GoalsCommand, Subcommands, Tool};
use app::goals_cmd::evaluate;
use app::registry::Catalog;
use clap::Parser;
use goals::conformance::{Corridor, CorridorBot};
use goals::report::Report;
use goals::runner;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

fn catalog() -> Catalog {
    Catalog::new()
        .game::<Corridor>(
            r#"{ "window": 30, "length": 400, "panic_seeds": [] }"#,
            "a corridor",
        )
        .bot(runner::<Corridor, CorridorBot>(
            "corridor-runner",
            "runs right",
        ))
        .unwrap()
}

/// A fresh folder with `corridor.goals.json` in it.
fn setup(name: &str) -> (PathBuf, PathBuf) {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("corridor.goals.json");
    let doc = json!({
        "version": 1, "game": "corridor", "seed": 4,
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "novice": "novice", "expert": "expert" },
        "run": { "stops": [{ "event": { "kind": "died" } }, { "event": { "kind": "cleared" } }], "max_seconds": 30 },
        "metrics": {
            "death": { "time_to": { "event": { "kind": "died" } } },
            "reach": { "progress": "/x" }
        },
        "goals": [
            { "name": "novices die", "profile": "novice", "metric": "death", "stat": { "rate": "reached" },
              "target": { "between": [100, 600] }, "unit": "per_mille" },
            { "name": "experts clear", "profile": "expert", "metric": "death", "stat": { "rate": "reached" },
              "target": { "at_most": 300 }, "unit": "per_mille" }
        ],
        "report": { "heat_maps": [{ "name": "deaths", "event": { "kind": "died" }, "cell": "8" }] },
        "budget": { "runs_per_eval": 64 }
    });
    std::fs::write(&file, serde_json::to_string_pretty(&doc).unwrap()).unwrap();
    (root, file)
}

fn args(file: &Path, out: Option<PathBuf>, set: &[&str]) -> EvaluateArgs {
    EvaluateArgs {
        file: file.to_path_buf(),
        out,
        jobs: Some(2),
        runs: None,
        set: set.iter().map(|s| s.to_string()).collect(),
    }
}

/// Runs `evaluate` and returns stdout's last line (the report path), checking that stderr had progress.
fn run(root: &Path, a: &EvaluateArgs) -> anyhow::Result<PathBuf> {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let path = evaluate(&catalog(), a, root, &mut out, &mut err)?;
    let out = String::from_utf8(out).unwrap();
    assert_eq!(
        out.lines().last().unwrap(),
        path.display().to_string(),
        "the report path is stdout's last line"
    );
    assert!(!err.is_empty(), "progress goes to stderr");
    Ok(path)
}

fn without(v: &Value, keys: &[&str]) -> Value {
    let mut v = v.clone();
    for k in keys {
        v.as_object_mut().unwrap().remove(*k);
    }
    v
}

#[test]
fn evaluate_writes_a_complete_report() {
    let (root, file) = setup("goals_cli_evaluate");
    let path = run(&root, &args(&file, None, &[])).unwrap();
    let report = Report::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let digest = report.evaluations[0].evaluation.digest.to_hex();
    let folder = root
        .join(".linterna/goals")
        .join(format!("corridor-{digest}"));
    assert_eq!(
        path,
        folder.join("report.json"),
        "the default folder is <stem>-<digest>"
    );
    assert_eq!(report.evaluations[0].runs, [0, 64]);
    assert_eq!(report.evaluations[0].evaluation.records.len(), 128);
    assert_eq!(report.provenance.source.game_crate, "goals");
    assert!(report.timing.is_some());
    assert!(!report.kept.is_empty());
    for k in &report.kept {
        if let Some(p) = &k.path {
            assert!(folder.join(p).exists(), "{p}");
        }
    }
    assert!(folder.join("report.md").exists());
    // The same command gives the same folder, and overwrites it: only timing and provenance may differ.
    let again = run(&root, &args(&file, None, &[])).unwrap();
    assert_eq!(again, path);
    let second = Report::from_json(&std::fs::read_to_string(&again).unwrap()).unwrap();
    let strip = |r: &Report| without(&serde_json::to_value(r).unwrap(), &["timing", "provenance"]);
    assert_eq!(strip(&second), strip(&report));
    // A folder holding a different report is refused, unless `--out` names it.
    let foreign = folder.join("report.json");
    let mut changed = serde_json::to_value(&report).unwrap();
    changed["game"] = json!("someone else");
    std::fs::write(&foreign, changed.to_string()).unwrap();
    let error = run(&root, &args(&file, None, &[])).unwrap_err();
    assert!(error.to_string().contains("--out"), "{error}");
    let forced = run(&root, &args(&file, Some(folder.clone()), &[])).unwrap();
    assert_eq!(forced, foreign);
    // `--set` changes the config, and so the digest and the folder.
    let set = run(&root, &args(&file, None, &["/window=12"])).unwrap();
    assert_ne!(set.parent(), path.parent());
    let set = Report::from_json(&std::fs::read_to_string(&set).unwrap()).unwrap();
    assert_eq!(
        set.provenance.file.file.config.as_ref().unwrap()["window"],
        12
    );
    // `--runs` changes how many runs.
    let mut few = args(&file, Some(root.join("few")), &[]);
    few.runs = Some(16);
    let few =
        Report::from_json(&std::fs::read_to_string(run(&root, &few).unwrap()).unwrap()).unwrap();
    assert_eq!(few.evaluations[0].runs, [0, 16]);
}

#[test]
fn evaluate_names_every_problem_in_a_bad_file() {
    let (root, file) = setup("goals_cli_bad");
    let mut doc: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    doc["players"][0]["bot"] = json!("nobody");
    std::fs::write(&file, doc.to_string()).unwrap();
    let error = run(&root, &args(&file, None, &[])).unwrap_err().to_string();
    assert!(
        error.contains("nobody") && error.contains("corridor-runner"),
        "{error}"
    );
    std::fs::write(&file, "{ not json").unwrap();
    let error = run(&root, &args(&file, None, &[])).unwrap_err().to_string();
    assert!(error.contains("corridor.goals.json"), "{error}");
}

#[test]
#[allow(irrefutable_let_patterns)] // `goals` gains more commands in later steps.
fn the_command_line_parses_goals_commands() {
    let tool = Tool::parse_from([
        "linterna",
        "goals",
        "evaluate",
        "x.goals.json",
        "--jobs",
        "3",
        "--set",
        "/a=1",
        "--runs",
        "32",
    ]);
    let Subcommands::Goals(g) = tool.command else {
        panic!("goals")
    };
    let GoalsCommand::Evaluate(a) = g.command else {
        panic!("evaluate")
    };
    assert_eq!(
        (a.jobs, a.runs, a.set.clone(), a.file.clone()),
        (
            Some(3),
            Some(32),
            vec!["/a=1".to_string()],
            PathBuf::from("x.goals.json")
        )
    );
}
