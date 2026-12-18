//! Review fix: `linterna goals worker` stops when its coordinator goes away (contract rule 21). The coordinator keeps
//! the worker's stdin open until it has the records, so a closed stdin before then means the coordinator gave up (a
//! shard timeout kills the local `ssh`), and the worker exits instead of running its shard to the end on the host.

use app::registry::Catalog;
use goals::{Candidate, GoalsFile};
use goals_remote::frame::read_records;
use goals_remote::worker::Shard;
use serde_json::{Value, json};
use std::io::{BufReader, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// A Pong shard of `runs` runs.
fn shard(runs: u32) -> Vec<u8> {
    let catalog = Catalog::builtin();
    let runner = catalog.goal_runner("pong", "pong-tracker").unwrap();
    let f: GoalsFile = serde_json::from_value(json!({
        "version": 1, "game": "pong", "seed": 3,
        "players": [{ "slot": 0, "bot": "pong-tracker" }],
        "profiles": { "novice": "novice" },
        "run": { "stops": [{ "event": { "kind": "win" } }], "max_seconds": 600 },
        "metrics": { "points": { "final": "/scores/0" } },
        "goals": [{ "name": "a", "profile": "novice", "metric": "points", "stat": { "percentile": 50 }, "target": { "at_least": 1 }, "unit": "count" }]
    }))
    .unwrap();
    let config: Value = serde_json::from_str(catalog.default_config("pong").unwrap()).unwrap();
    let file = runner.load(&f, &config).unwrap();
    let shard = Shard {
        file,
        items: (0..runs).map(|r| (0, 0, r)).collect(),
        candidates: vec![Candidate::base(0)],
    };
    serde_json::to_vec(&shard).unwrap()
}

fn worker() -> std::process::Child {
    Command::new(env!("CARGO_BIN_EXE_linterna"))
        .args(["goals", "worker", "--jobs", "1"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

#[test]
fn a_worker_answers_while_its_stdin_stays_open() {
    let mut child = worker();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(&shard(4)).unwrap();
    stdin.flush().unwrap();
    // stdin stays open, as the coordinator keeps it, and the records still come. A worker that waits for the end of
    // its input never answers, so the read is bounded: the test fails instead of hanging.
    let stdout = child.stdout.take().unwrap();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(read_records(BufReader::new(stdout), 4).map(|r| r.len()));
    });
    let Ok(read) = receive.recv_timeout(Duration::from_secs(120)) else {
        child.kill().unwrap();
        child.wait().unwrap();
        panic!("the worker gave no records while its stdin stayed open");
    };
    assert_eq!(read.unwrap(), 4);
    drop(stdin);
    child.wait().unwrap();
}

#[test]
fn a_worker_whose_coordinator_leaves_stops_soon() {
    let mut child = worker();
    let mut stdin = child.stdin.take().unwrap();
    // Far more work than the test waits for: many minutes on one job.
    stdin.write_all(&shard(600_000)).unwrap();
    stdin.flush().unwrap();
    std::thread::sleep(Duration::from_millis(500));
    drop(stdin);
    let start = Instant::now();
    loop {
        if child.try_wait().unwrap().is_some() {
            break;
        }
        if start.elapsed() > Duration::from_secs(60) {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("the worker kept running after its stdin closed");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}
