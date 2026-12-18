//! Review fix: idle probes run in parallel, and a host whose probe does not answer within its bound is not probed
//! again for the rest of the executor's life (a hung host must not cost every batch a timeout). A probe that answers
//! "busy" is asked again next batch. No network: the launcher is replaced, re-running this test binary as the worker.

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
use std::sync::atomic::{AtomicU32, Ordering};

const RUNNER: GoalRunner = runner::<Corridor, CorridorBot>("corridor-runner", "runs right");
const MODE: &str = "GOALS_REMOTE_UNANSWERED_WORKER";
const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
static HUNG: AtomicU32 = AtomicU32::new(0);
static BUSY: AtomicU32 = AtomicU32::new(0);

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
    let echo = |text: &str| {
        let mut c = Command::new("echo");
        c.arg(text);
        c
    };
    match remote {
        "hangs" => {
            HUNG.fetch_add(1, Ordering::SeqCst);
            let mut c = Command::new("sleep");
            c.arg("30");
            c
        }
        "busy" => {
            BUSY.fetch_add(1, Ordering::SeqCst);
            Command::new("false")
        }
        _ if remote.contains("rev-parse") => echo(COMMIT),
        _ if remote.contains("status --porcelain") => echo(""),
        _ => {
            assert!(remote.contains("goals worker"), "{remote}");
            let mut c = Command::new(std::env::current_exe().unwrap());
            c.args(["--exact", "worker", "--nocapture", "--test-threads", "1"])
                .env(MODE, "1");
            c
        }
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

#[test]
fn a_probe_that_never_answers_is_asked_once_and_a_busy_one_each_batch() {
    let host = |name: &str, timeout: u32| json!({ "name": name, "destination": name, "jobs": 1, "timeout_seconds": timeout, "dir": "/srv", "command": "linterna" });
    let hosts: HostsFile = serde_json::from_value(json!({
        "hosts": [host("mac", 20), host("gate", 1), host("other", 20)],
        "idle_probes": { "gate": "hangs", "other": "busy" }
    }))
    .unwrap();
    assert!(hosts.check().is_ok());
    let probes: BTreeMap<String, String> = hosts.idle_probes.clone();
    let batch = Batch {
        items: (0..24u32).map(|r| (0, 0, r)).collect(),
        candidates: vec![Candidate::base(0)],
    };
    let local = LocalPool::new(Some(2))
        .run(&RUNNER, &file(), &batch)
        .unwrap();
    let mut exec = SshExecutor::new(hosts.hosts.clone(), COMMIT, true, LocalPool::new(Some(2)))
        .with_launch(launch)
        .with_idle_probes(probes);
    for _ in 0..3 {
        assert_eq!(exec.run(&RUNNER, &file(), &batch).unwrap(), local);
    }
    assert_eq!(
        HUNG.load(Ordering::SeqCst),
        1,
        "the hung probe is asked once"
    );
    assert_eq!(
        BUSY.load(Ordering::SeqCst),
        3,
        "the busy probe is asked each batch"
    );
    let unanswered: Vec<&String> = exec
        .warnings
        .iter()
        .filter(|w| w.contains("gate") && w.contains("did not answer"))
        .collect();
    assert_eq!(unanswered.len(), 1, "{:?}", exec.warnings);
}
