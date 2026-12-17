//! Review fix: the SSH executor never waits past a host's timeout (contract rule 21), and a hosts file's timeout has
//! a default and must be positive. No network: the launcher is replaced as in `ssh_executor.rs`, re-running this test
//! binary as the worker.

use goals::conformance::{Corridor, CorridorBot};
use goals::exec::{Batch, Executor, LocalPool};
use goals::runner::{GoalRunner, runner};
use goals::{Candidate, GoalsFile, ResolvedFile};
use goals_remote::hosts::HostsFile;
use goals_remote::ssh::{Host, SshExecutor};
use goals_remote::worker::serve;
use serde_json::json;
use std::io::Write;
use std::process::Command;
use std::time::{Duration, Instant};

const RUNNER: GoalRunner = runner::<Corridor, CorridorBot>("corridor-runner", "runs right");
const MODE: &str = "GOALS_REMOTE_BOUNDED_WORKER";
const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

/// The worker side: idle in a normal test run; with the variable set, serves stdin and then lingers.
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
    out.flush().unwrap();
    drop(out);
    // Every record and the END line are out; the process does not exit.
    std::thread::sleep(Duration::from_secs(300));
}

fn launch(host: &Host, remote: &str) -> Command {
    let slow_check = host.destination == "slowcheck";
    let mut c = if remote.contains("rev-parse") || remote.contains("status --porcelain") {
        let mut c = Command::new(if slow_check { "sleep" } else { "echo" });
        c.arg(match (slow_check, remote.contains("rev-parse")) {
            (true, _) => "300",
            (false, true) => COMMIT,
            (false, false) => "",
        });
        c
    } else {
        let mut c = Command::new(std::env::current_exe().unwrap());
        c.args(["--exact", "worker", "--nocapture", "--test-threads", "1"])
            .env(MODE, "linger");
        c
    };
    c.env_remove("RUST_TEST_THREADS");
    c
}

fn host(destination: &str) -> Host {
    Host {
        name: "h".into(),
        destination: destination.into(),
        jobs: 1,
        timeout_seconds: 20,
        dir: "/srv/game".into(),
        command: "linterna".into(),
    }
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

/// Runs a batch on one host; returns the warnings and how long it took.
fn timed(h: Host) -> (Vec<String>, Duration) {
    let batch = Batch {
        items: (0..16u32).map(|r| (0, 0, r)).collect(),
        candidates: vec![Candidate::base(0)],
    };
    let local = LocalPool::new(Some(2))
        .run(&RUNNER, &file(), &batch)
        .unwrap();
    let mut exec =
        SshExecutor::new(vec![h], COMMIT, true, LocalPool::new(Some(2))).with_launch(launch);
    let start = Instant::now();
    assert_eq!(exec.run(&RUNNER, &file(), &batch).unwrap(), local);
    (exec.warnings, start.elapsed())
}

#[test]
fn a_worker_that_lingers_after_its_end_line_is_not_waited_for() {
    let (warnings, took) = timed(host("linger"));
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(took < Duration::from_secs(60), "took {took:?}");
}

#[test]
fn a_host_check_that_hangs_refuses_the_host_within_its_timeout() {
    let (warnings, took) = timed(Host {
        timeout_seconds: 3,
        ..host("slowcheck")
    });
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("refused"), "{warnings:?}");
    assert!(took < Duration::from_secs(60), "took {took:?}");
}

#[test]
fn a_hosts_file_timeout_defaults_to_half_an_hour_and_must_be_positive() {
    let hosts: HostsFile = serde_json::from_value(json!({ "hosts": [
        { "name": "a", "destination": "a", "jobs": 2, "dir": "d", "command": "c" }
    ]}))
    .unwrap();
    assert_eq!(hosts.hosts[0].timeout_seconds, 1800);
    assert!(hosts.check().is_ok());
    for (field, bad) in [("timeout_seconds", json!(0)), ("jobs", json!(0))] {
        let mut host = json!({ "name": "a", "destination": "a", "jobs": 2, "timeout_seconds": 5, "dir": "d", "command": "c" });
        host[field] = bad;
        let hosts: HostsFile = serde_json::from_value(json!({ "hosts": [host] })).unwrap();
        let error = hosts.check().unwrap_err();
        assert!(error.contains(field) && error.contains("a"), "{error}");
    }
}
