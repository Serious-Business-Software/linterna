//! Owner decision on where goal runs may run: a host may name an idle probe, a command run on it before each batch is
//! dispatched, and is used for that batch only if the probe exits 0 (the shared gate server, only when its gate queue
//! is empty). No network: the launcher is replaced as in `ssh_executor.rs`, re-running this test binary as the worker.

use goals::conformance::{Corridor, CorridorBot};
use goals::exec::{Batch, Executor, LocalPool};
use goals::runner::{GoalRunner, runner};
use goals::{Candidate, GoalsFile, ResolvedFile};
use goals_remote::hosts::HostsFile;
use goals_remote::ssh::{Host, SshExecutor};
use goals_remote::worker::serve;
use serde_json::json;
use std::collections::BTreeMap;
use std::io::Write;
use std::process::Command;

const RUNNER: GoalRunner = runner::<Corridor, CorridorBot>("corridor-runner", "runs right");
const MODE: &str = "GOALS_REMOTE_PROBE_WORKER";
const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

#[test]
fn worker() {
    if std::env::var(MODE).is_err() {
        return;
    }
    let mut framed = Vec::new();
    serve(&RUNNER, std::io::stdin().lock(), &mut framed, Some(2)).unwrap();
    let mut out = std::io::stdout().lock();
    writeln!(out).unwrap();
    out.write_all(&framed).unwrap();
}

fn launch(_host: &Host, remote: &str) -> Command {
    match remote {
        "queue-empty" => Command::new("true"),
        "queue-busy" => Command::new("false"),
        _ if remote.contains("rev-parse") => {
            let mut c = Command::new("echo");
            c.arg(COMMIT);
            c
        }
        _ if remote.contains("status --porcelain") => {
            let mut c = Command::new("echo");
            c.arg("");
            c
        }
        _ => {
            assert!(remote.contains("goals worker"), "{remote}");
            let mut c = Command::new(std::env::current_exe().unwrap());
            c.args(["--exact", "worker", "--nocapture", "--test-threads", "1"])
                .env(MODE, "1");
            c
        }
    }
}

fn hosts(probes: BTreeMap<String, String>) -> HostsFile {
    let host = |name: &str| json!({ "name": name, "destination": name, "jobs": 1, "timeout_seconds": 20, "dir": "/srv", "command": "linterna" });
    serde_json::from_value(json!({ "hosts": [host("mac"), host("gate")], "idle_probes": probes }))
        .unwrap()
}

fn file() -> ResolvedFile {
    let f: GoalsFile = serde_json::from_value(json!({
        "version": 1, "game": "corridor", "seed": 5,
        "config": { "window": 26, "length": 300, "panic_seeds": [] },
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "novice": "novice" },
        "run": { "stops": [{ "event": { "kind": "died" } }, { "event": { "kind": "cleared" } }], "max_seconds": 10 },
        "metrics": { "death": { "time_to": { "event": { "kind": "died" } } } },
        "goals": [{ "name": "a", "profile": "novice", "metric": "death", "stat": { "rate": "reached" }, "target": { "at_least": 1 }, "unit": "per_mille" }]
    }))
    .unwrap();
    RUNNER.load(&f, &json!({})).unwrap()
}

/// Runs two batches; returns the warnings.
fn run(probe: &str) -> Vec<String> {
    let hosts = hosts(BTreeMap::from([("gate".to_string(), probe.to_string())]));
    assert!(hosts.check().is_ok());
    let batch = Batch {
        items: (0..24u32).map(|r| (0, 0, r)).collect(),
        candidates: vec![Candidate::base(0)],
    };
    let local = LocalPool::new(Some(2))
        .run(&RUNNER, &file(), &batch)
        .unwrap();
    let mut exec = SshExecutor::new(hosts.hosts.clone(), COMMIT, true, LocalPool::new(Some(2)))
        .with_launch(launch)
        .with_idle_probes(hosts.idle_probes.clone());
    for _ in 0..2 {
        assert_eq!(exec.run(&RUNNER, &file(), &batch).unwrap(), local);
    }
    exec.warnings
}

#[test]
fn a_host_whose_probe_says_busy_is_skipped_for_the_batch() {
    assert!(run("queue-empty").is_empty());
    let warnings = run("queue-busy");
    // Once, however many batches found it busy.
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].contains("gate") && warnings[0].contains("busy"),
        "{warnings:?}"
    );
}

#[test]
fn a_probe_for_a_host_the_file_lacks_is_refused() {
    let hosts = hosts(BTreeMap::from([(
        "nobody".to_string(),
        "queue-empty".to_string(),
    )]));
    let error = hosts.check().unwrap_err();
    assert!(
        error.contains("nobody") && error.contains("idle_probes"),
        "{error}"
    );
}
