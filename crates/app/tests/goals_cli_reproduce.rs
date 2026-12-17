//! DG-10a2: provenance, heat maps and curves in the output folder, and `linterna goals reproduce` (contract rules 18,
//! 20 and 26; test 24's `reproduce` cases).

use app::cli::{EvaluateArgs, GoalsCommand, ReproduceArgs, Subcommands, Tool};
use app::goals_cmd::{evaluate, reproduce};
use app::registry::Catalog;
use clap::Parser;
use goals::conformance::{Corridor, CorridorBot};
use goals::report::{Report, Tree};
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

#[test]
fn the_folder_has_heat_maps_curves_and_provenance() {
    let (root, file) = setup("goals_cli_outputs");
    let path = run(&root, &args(&file, Some(root.join("out")), &[])).unwrap();
    let folder = path.parent().unwrap();
    for name in [
        "heat-deaths.json",
        "heat-deaths.png",
        "curve-reach.csv",
        "curve-reach-stops.csv",
        "curve-reach.svg",
    ] {
        assert!(folder.join(name).exists(), "{name}");
    }
    let csv = std::fs::read_to_string(folder.join("curve-reach.csv")).unwrap();
    assert!(
        csv.starts_with("profile,progress,per_mille\nexpert,"),
        "{csv}"
    );
    // This checkout is a git work tree, so the engine's commit and tree are known.
    let report = Report::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let source = &report.provenance.source;
    assert_eq!(source.engine_commit.len(), 40, "{source:?}");
    assert!(source.engine_commit.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_ne!(source.engine_tree, Tree::Unknown);
    assert_eq!(source.cargo_lock.len(), 16);
    assert!(source.rustc.starts_with("rustc "), "{}", source.rustc);
    // A folder outside any checkout has an unknown game commit and tree.
    let outside = std::env::temp_dir().join("linterna-goals-no-git");
    std::fs::create_dir_all(&outside).unwrap();
    if !outside.join(".git").exists()
        && std::process::Command::new("git")
            .arg("-C")
            .arg(&outside)
            .args(["rev-parse", "HEAD"])
            .output()
            .is_ok_and(|o| !o.status.success())
    {
        let path = run(&outside, &args(&file, Some(outside.join("out")), &[])).unwrap();
        let report = Report::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(
            (
                report.provenance.source.game_commit.as_str(),
                report.provenance.source.game_tree
            ),
            ("unknown", Tree::Unknown)
        );
    }
}

#[test]
fn reproduce_checks_a_report_and_names_a_changed_run() {
    let (root, file) = setup("goals_cli_reproduce");
    let path = run(&root, &args(&file, Some(root.join("out")), &[])).unwrap();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    reproduce(
        &catalog(),
        &ReproduceArgs {
            report: path.clone(),
            jobs: Some(2),
        },
        &mut out,
        &mut err,
    )
    .unwrap();
    assert!(String::from_utf8(out).unwrap().contains("reproduced"));
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let record = &mut v["evaluations"][0]["evaluation"]["records"][70];
    record["ticks"] = json!(record["ticks"].as_u64().unwrap() + 1);
    let run_index = record["run"].as_u64().unwrap();
    // Profiles are numbered in the file's `profiles` key order.
    let profile = ["expert", "novice"][record["profile"].as_u64().unwrap() as usize];
    std::fs::write(&path, v.to_string()).unwrap();
    let error = reproduce(
        &catalog(),
        &ReproduceArgs {
            report: path,
            jobs: Some(2),
        },
        &mut Vec::new(),
        &mut Vec::new(),
    )
    .unwrap_err()
    .to_string();
    assert!(
        error.contains(&format!("run {run_index}")) && error.contains(profile),
        "{error}"
    );
}

#[test]
fn the_command_line_parses_reproduce() {
    let tool = Tool::parse_from([
        "linterna",
        "goals",
        "reproduce",
        "r/report.json",
        "--jobs",
        "4",
    ]);
    let Subcommands::Goals(g) = tool.command else {
        panic!("goals")
    };
    let GoalsCommand::Reproduce(a) = g.command else {
        panic!("reproduce")
    };
    assert_eq!(
        (a.report, a.jobs),
        (PathBuf::from("r/report.json"), Some(4))
    );
}
