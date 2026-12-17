//! DG-13b3: `linterna goals worker` and `--remote hosts.json` on the command line (contract rule 21). No test here
//! reaches a host: the remote evaluation runs in a folder outside any checkout, where no host may be used.

use app::cli::{EvaluateArgs, GoalsCommand, Subcommands, Tool, WorkerArgs};
use app::goals_cmd::evaluate_on;
use app::goals_remote_cmd::worker;
use app::registry::Catalog;
use clap::Parser;
use goals::conformance::{Corridor, CorridorBot};
use goals::runner;
use goals::{Candidate, GoalsFile};
use goals_remote::frame::read_records;
use goals_remote::worker::Shard;
use serde_json::{Value, json};
use std::path::PathBuf;

const CONFIG: &str = r#"{ "window": 26, "length": 300, "panic_seeds": [] }"#;

fn catalog() -> Catalog {
    Catalog::new()
        .game::<Corridor>(CONFIG, "a corridor")
        .bot(runner::<Corridor, CorridorBot>(
            "corridor-runner",
            "runs right",
        ))
        .unwrap()
}

fn doc() -> Value {
    json!({
        "version": 1, "game": "corridor", "seed": 6,
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "novice": "novice" },
        "run": { "stops": [{ "event": { "kind": "died" } }, { "event": { "kind": "cleared" } }], "max_seconds": 10 },
        "metrics": { "death": { "time_to": { "event": { "kind": "died" } } } },
        "goals": [{ "name": "a", "profile": "novice", "metric": "death", "stat": { "rate": "reached" }, "target": { "at_least": 1 }, "unit": "per_mille" }],
        "budget": { "runs_per_eval": 16 }
    })
}

#[test]
fn the_worker_serves_a_shard_for_the_bot_it_names() {
    let f: GoalsFile = serde_json::from_value(doc()).unwrap();
    let file = catalog()
        .goal_runner("corridor", "corridor-runner")
        .unwrap()
        .load(&f, &serde_json::from_str(CONFIG).unwrap())
        .unwrap();
    let shard = Shard {
        file: file.clone(),
        items: (0..8).map(|r| (0, 0, r)).collect(),
        candidates: vec![Candidate::base(0)],
    };
    let input = serde_json::to_vec(&shard).unwrap();
    let mut output = Vec::new();
    assert_eq!(
        worker(
            &catalog(),
            &WorkerArgs { jobs: Some(1) },
            &input[..],
            &mut output
        )
        .unwrap(),
        8
    );
    assert_eq!(read_records(&output[..], 8).unwrap().len(), 8);
    // A shard for a bot this build does not have names the bots it has.
    let mut other = serde_json::to_value(&shard).unwrap();
    other["file"]["file"]["players"][0]["bot"] = json!("nobody");
    let error = worker(
        &catalog(),
        &WorkerArgs { jobs: Some(1) },
        other.to_string().as_bytes(),
        &mut Vec::new(),
    )
    .unwrap_err();
    assert!(error.to_string().contains("corridor-runner"), "{error}");
}

#[test]
fn remote_outside_a_checkout_runs_locally_with_a_warning() {
    let root = std::env::temp_dir().join(format!("linterna-goals-remote-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let in_checkout = std::process::Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["rev-parse", "HEAD"])
        .output()
        .is_ok_and(|o| o.status.success());
    if in_checkout {
        eprintln!(
            "{} is inside a git checkout; skipping so no host is contacted",
            root.display()
        );
        return;
    }
    let file = root.join("corridor.goals.json");
    std::fs::write(&file, doc().to_string()).unwrap();
    let hosts = root.join("hosts.json");
    std::fs::write(
        &hosts,
        json!({ "hosts": [{ "name": "box", "destination": "nobody@invalid.invalid", "jobs": 4,
        "timeout_seconds": 1, "dir": "/nowhere", "command": "false" }] })
        .to_string(),
    )
    .unwrap();
    let args = EvaluateArgs {
        file: file.clone(),
        out: Some(root.join("remote")),
        jobs: Some(2),
        runs: None,
        set: vec![],
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let path = evaluate_on(&catalog(), &args, &root, Some(&hosts), &mut out, &mut err).unwrap();
    let err = String::from_utf8(err).unwrap();
    assert!(
        err.contains("warning:") && err.contains("remote hosts"),
        "{err}"
    );
    let local = EvaluateArgs {
        out: Some(root.join("local")),
        ..args.clone()
    };
    let local = evaluate_on(
        &catalog(),
        &local,
        &root,
        None,
        &mut Vec::new(),
        &mut Vec::new(),
    )
    .unwrap();
    let digest = |p: &PathBuf| {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
        v["evaluations"][0]["evaluation"]["digest"].clone()
    };
    assert_eq!(digest(&path), digest(&local));
    // A hosts file that does not parse is named.
    std::fs::write(&hosts, "{ hosts: oops").unwrap();
    let error = evaluate_on(
        &catalog(),
        &args,
        &root,
        Some(&hosts),
        &mut Vec::new(),
        &mut Vec::new(),
    )
    .unwrap_err();
    assert!(error.to_string().contains("hosts.json"), "{error}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
#[allow(irrefutable_let_patterns)]
fn the_command_line_parses_worker_and_remote() {
    let tool = Tool::parse_from([
        "linterna",
        "goals",
        "--remote",
        "hosts.json",
        "evaluate",
        "x.goals.json",
    ]);
    let Subcommands::Goals(g) = tool.command else {
        panic!("goals")
    };
    assert_eq!(g.remote, Some(PathBuf::from("hosts.json")));
    assert!(matches!(g.command, GoalsCommand::Evaluate(_)));
    let tool = Tool::parse_from(["linterna", "goals", "worker", "--jobs", "6"]);
    let Subcommands::Goals(g) = tool.command else {
        panic!("goals")
    };
    let GoalsCommand::Worker(w) = g.command else {
        panic!("worker")
    };
    assert_eq!(w.jobs, Some(6));
}
