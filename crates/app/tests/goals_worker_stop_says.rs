//! Review fix: a worker that stops because its stdin closed says so on stderr, so a wrapper that detaches stdin (or
//! `ssh -n`) shows up as a message on the host rather than a silent shard with no records.

use app::registry::Catalog;
use goals::{Candidate, GoalsFile};
use goals_remote::worker::Shard;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::process::{Command, Stdio};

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

#[test]
fn a_worker_stopped_by_a_closed_stdin_says_why() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_linterna"))
        .args(["goals", "worker", "--jobs", "1"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&shard(60_000))
        .unwrap();
    let mut err = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut err)
        .unwrap();
    let status = child.wait().unwrap();
    assert_eq!(status.code(), Some(3), "{err}");
    assert!(err.contains("stdin closed"), "stderr: {err:?}");
}
