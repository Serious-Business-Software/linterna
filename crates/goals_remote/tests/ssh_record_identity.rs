//! Review R4c: the coordinator accepts a worker's records only if each is the item it was asked for, in order, with
//! one value per metric; otherwise the host failed and its share runs locally. A framed line longer than
//! `frame::MAX_LINE` bytes is refused rather than read into memory. No network: the launcher is replaced.

use goals::conformance::{Corridor, CorridorBot};
use goals::exec::{Batch, Executor, LocalPool};
use goals::runner::{GoalRunner, runner};
use goals::{Candidate, GoalsFile, ResolvedFile, RunRecord};
use goals_remote::frame::{FrameError, MAX_LINE, PREFIX, read_records};
use goals_remote::ssh::{Host, SshExecutor};
use goals_remote::worker::serve;
use serde_json::json;
use std::io::Write;
use std::process::Command;

const RUNNER: GoalRunner = runner::<Corridor, CorridorBot>("corridor-runner", "runs right");
const MODE: &str = "GOALS_REMOTE_IDENTITY_WORKER";
const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

#[test]
fn worker() {
    let Ok(mode) = std::env::var(MODE) else {
        return;
    };
    let mut framed = Vec::new();
    serve(&RUNNER, std::io::stdin().lock(), &mut framed, Some(2)).unwrap();
    let mut out = std::io::stdout().lock();
    writeln!(out).unwrap();
    for line in String::from_utf8(framed).unwrap().lines() {
        match line.strip_prefix(PREFIX).filter(|r| !r.starts_with("END")) {
            Some(r) => {
                let mut r: RunRecord = serde_json::from_str(r).unwrap();
                match mode.as_str() {
                    "relabel" => r.run += 1000,
                    "short" => r.metrics.clear(),
                    "long" => r.metrics.push(None),
                    _ => {}
                }
                writeln!(out, "{PREFIX}{}", serde_json::to_string(&r).unwrap()).unwrap();
            }
            None => writeln!(out, "{line}").unwrap(),
        }
    }
}

fn launch(host: &Host, remote: &str) -> Command {
    let echo = |text: &str| {
        let mut c = Command::new("echo");
        c.arg(text);
        c
    };
    if remote.contains("rev-parse") {
        return echo(COMMIT);
    }
    if remote.contains("status --porcelain") {
        return echo("");
    }
    let mut c = Command::new(std::env::current_exe().unwrap());
    c.args(["--exact", "worker", "--nocapture", "--test-threads", "1"])
        .env(MODE, &host.destination);
    c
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
fn records_that_are_not_the_items_asked_for_fail_the_host() {
    let batch = Batch {
        items: (0..24u32).map(|r| (0, 0, r)).collect(),
        candidates: vec![Candidate::base(0)],
    };
    let local = LocalPool::new(Some(2))
        .run(&RUNNER, &file(), &batch)
        .unwrap();
    for mode in ["relabel", "short", "long"] {
        let host = Host {
            name: mode.into(),
            destination: mode.into(),
            jobs: 1,
            timeout_seconds: 20,
            dir: "/srv".into(),
            command: "linterna".into(),
        };
        let mut exec =
            SshExecutor::new(vec![host], COMMIT, true, LocalPool::new(Some(2))).with_launch(launch);
        let got = exec.run(&RUNNER, &file(), &batch).unwrap();
        assert_eq!(got, local, "{mode}");
        assert!(
            exec.warnings
                .iter()
                .any(|w| w.contains(mode) && w.contains("failed")),
            "{mode}: {:?}",
            exec.warnings
        );
    }
}

#[test]
fn a_framed_line_longer_than_the_limit_is_refused() {
    let mut output = PREFIX.as_bytes().to_vec();
    output.extend(std::iter::repeat_n(b'x', MAX_LINE + 1));
    output.extend(b"\n");
    let error = read_records(&output[..], 1).unwrap_err();
    assert!(
        matches!(error, FrameError::LineTooLong { line: 1 }),
        "{error}"
    );
    // A long line that is not framed (a harness or build line) is refused too: nothing unbounded is read.
    let mut output = vec![b'y'; MAX_LINE + 1];
    output.extend(format!("\n{PREFIX}END 0\n").into_bytes());
    assert!(matches!(
        read_records(&output[..], 0).unwrap_err(),
        FrameError::LineTooLong { line: 1 }
    ));
}
