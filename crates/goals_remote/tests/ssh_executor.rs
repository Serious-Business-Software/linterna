//! DG-13b1: the SSH executor (contract rule 21; test 17), with no network. The executor's launcher is replaced:
//! provenance commands become `echo`s of a fake checkout chosen by the host's destination, and the worker command
//! re-runs this test binary with `--exact worker`, where the `worker` test serves a shard when
//! `GOALS_REMOTE_TEST_WORKER` names a mode. The harness's own lines ("running 1 test", ...) reach the coordinator
//! too, which is the point: they lack the `LGW1` prefix and are ignored.

use goals::conformance::{Corridor, CorridorBot};
use goals::digest::digest;
use goals::exec::{Batch, Executor, LocalPool};
use goals::runner::{GoalRunner, runner};
use goals::{Candidate, GoalsError, GoalsFile, ResolvedFile, RunRecord};
use goals_remote::frame::PREFIX;
use goals_remote::ssh::{Host, SshExecutor};
use goals_remote::worker::serve;
use serde_json::json;
use std::io::Write;
use std::process::Command;

const RUNNER: GoalRunner = runner::<Corridor, CorridorBot>("corridor-runner", "runs right");
const MODE: &str = "GOALS_REMOTE_TEST_WORKER";
const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

/// The worker side: idle in a normal test run; serves stdin in the mode the coordinator's launcher set.
#[test]
fn worker() {
    let Ok(mode) = std::env::var(MODE) else {
        return;
    };
    let mut framed = Vec::new();
    match mode.as_str() {
        "fail" => return,
        "hang" => std::thread::sleep(std::time::Duration::from_secs(20)),
        _ => {}
    }
    serve(&RUNNER, std::io::stdin().lock(), &mut framed, Some(2)).unwrap();
    let text = String::from_utf8(framed).unwrap();
    let mut out = std::io::stdout().lock();
    // The harness has printed "test worker ... " without a newline; a framed line must start a line.
    writeln!(out).unwrap();
    for line in text.lines() {
        let record = line.strip_prefix(PREFIX).filter(|r| !r.starts_with("END"));
        match (mode.as_str(), record) {
            ("noend", None) => {}
            ("alter", Some(r)) => {
                let mut r: RunRecord = serde_json::from_str(r).unwrap();
                r.ticks += 1;
                writeln!(out, "{PREFIX}{}", serde_json::to_string(&r).unwrap()).unwrap();
            }
            _ => writeln!(out, "{line}").unwrap(),
        }
    }
}

fn launch(host: &Host, remote: &str) -> Command {
    let mode = host.destination.as_str();
    let echo = |text: &str| {
        let mut c = Command::new("echo");
        c.arg(text);
        c
    };
    if remote.contains("rev-parse") {
        return echo(if mode == "other" {
            "fedcba9876543210fedcba9876543210fedcba98"
        } else {
            COMMIT
        });
    }
    if remote.contains("status --porcelain") {
        return echo(if mode == "dirty" { " M src/lib.rs" } else { "" });
    }
    assert!(remote.contains("goals worker"), "{remote}");
    let mut c = Command::new(std::env::current_exe().unwrap());
    c.args(["--exact", "worker", "--nocapture", "--test-threads", "1"])
        .env(MODE, mode);
    c
}

fn host(name: &str, mode: &str, jobs: u32) -> Host {
    Host {
        name: name.into(),
        destination: mode.into(),
        jobs,
        timeout_seconds: 3,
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

fn batch() -> Batch {
    Batch {
        items: (0..48u32).map(|r| (0, 0, r)).collect(),
        candidates: vec![Candidate::base(0)],
    }
}

fn run(
    hosts: Vec<Host>,
    commit: &str,
    clean: bool,
) -> (Result<Vec<RunRecord>, GoalsError>, Vec<String>) {
    let mut exec =
        SshExecutor::new(hosts, commit, clean, LocalPool::new(Some(2))).with_launch(launch);
    let records = exec.run(&RUNNER, &file(), &batch());
    (records, exec.warnings)
}

fn local() -> Vec<RunRecord> {
    LocalPool::new(Some(2))
        .run(&RUNNER, &file(), &batch())
        .unwrap()
}

#[test]
fn shards_merge_in_item_order_with_the_local_digest() {
    let (records, warnings) = run(vec![host("a", "ok", 1), host("b", "ok", 3)], COMMIT, true);
    let records = records.unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(records, local());
    assert_eq!(digest(&records).unwrap(), digest(&local()).unwrap());
}

#[test]
fn a_failed_host_runs_its_shard_locally_with_a_warning() {
    for mode in ["noend", "fail", "hang"] {
        let (records, warnings) = run(
            vec![host("good", "ok", 1), host("bad", mode, 1)],
            COMMIT,
            true,
        );
        assert_eq!(records.unwrap(), local(), "{mode}");
        assert_eq!(warnings.len(), 1, "{mode}: {warnings:?}");
        assert!(
            warnings[0].contains("bad") && warnings[0].contains("locally"),
            "{mode}: {warnings:?}"
        );
    }
}

#[test]
fn an_altered_record_is_caught_when_sampled() {
    let (records, _) = run(vec![host("liar", "alter", 1)], COMMIT, true);
    match records {
        Err(GoalsError::RemoteDivergence { host, item }) => {
            assert_eq!(host, "liar");
            assert!(item < 48);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn hosts_on_another_commit_or_a_dirty_tree_are_refused() {
    for mode in ["other", "dirty"] {
        let (records, warnings) = run(vec![host("h", mode, 1)], COMMIT, true);
        assert_eq!(records.unwrap(), local());
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("refused"), "{mode}: {warnings:?}");
    }
    // A coordinator whose own checkout is unknown or dirty uses no host.
    for (commit, clean) in [("unknown", true), (COMMIT, false)] {
        let (records, warnings) = run(vec![host("h", "ok", 1)], commit, clean);
        assert_eq!(records.unwrap(), local());
        assert!(
            warnings.iter().any(|w| w.contains("remote hosts")),
            "{warnings:?}"
        );
    }
}
