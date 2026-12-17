//! DG-13a: the worker protocol (contract rule 21): `serve` over in-memory pipes and the coordinator's frame reader.

use goals::conformance::{Corridor, CorridorBot};
use goals::exec::{Batch, Executor, LocalPool};
use goals::runner::{GoalRunner, runner};
use goals::{Candidate, GoalsFile, ResolvedFile, RunRecord};
use goals_remote::frame::{FrameError, PREFIX, read_records};
use goals_remote::worker::{Shard, serve};
use serde_json::json;

const RUNNER: GoalRunner = runner::<Corridor, CorridorBot>("corridor-runner", "runs right");

fn file() -> ResolvedFile {
    let f: GoalsFile = serde_json::from_value(json!({
        "version": 1, "game": "corridor", "seed": 5,
        "config": { "window": 26, "length": 300, "panic_seeds": [] },
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "novice": "novice", "expert": "expert" },
        "run": { "stops": [{ "event": { "kind": "died" } }, { "event": { "kind": "cleared" } }], "max_seconds": 10 },
        "metrics": { "death": { "time_to": { "event": { "kind": "died" } } } },
        "goals": [
            { "name": "a", "profile": "novice", "metric": "death", "stat": { "rate": "reached" }, "target": { "at_least": 1 }, "unit": "per_mille" },
            { "name": "b", "profile": "expert", "metric": "death", "stat": { "rate": "reached" }, "target": { "at_least": 1 }, "unit": "per_mille" }
        ]
    }))
    .unwrap();
    RUNNER.load(&f, &json!({})).unwrap()
}

fn batch() -> Batch {
    let items = (0..2u16)
        .flat_map(|p| (10..30u32).map(move |r| (0, p, r)))
        .collect();
    Batch {
        items,
        candidates: vec![Candidate::base(0)],
    }
}

fn served() -> (String, Vec<RunRecord>) {
    let (file, batch) = (file(), batch());
    let shard = Shard {
        file: file.clone(),
        items: batch.items.clone(),
        candidates: batch.candidates.clone(),
    };
    let input = serde_json::to_vec(&shard).unwrap();
    let mut output = Vec::new();
    let count = serve(&RUNNER, &input[..], &mut output, Some(2)).unwrap();
    assert_eq!(count, 40);
    let local = LocalPool::new(Some(3)).run(&RUNNER, &file, &batch).unwrap();
    (String::from_utf8(output).unwrap(), local)
}

#[test]
fn a_served_shard_gives_the_local_records_in_order() {
    let (text, local) = served();
    assert!(
        text.lines().all(|l| l.starts_with(PREFIX)),
        "every worker line is framed"
    );
    assert_eq!(text.lines().last().unwrap(), format!("{PREFIX}END 40"));
    let records = read_records(text.as_bytes(), 40).unwrap();
    assert_eq!(records, local);
}

#[test]
fn unprefixed_lines_are_ignored_and_bad_frames_fail() {
    let (text, local) = served();
    // Build output and harness lines around and between the records change nothing.
    let mut noisy = String::from("   Compiling goals v0.1.0\nrunning 1 test\n");
    for line in text.lines() {
        noisy.push_str(line);
        noisy.push_str("\ntest worker ... ok\n");
    }
    assert_eq!(read_records(noisy.as_bytes(), 40).unwrap(), local);
    // No END line.
    let cut: String = text
        .lines()
        .filter(|l| !l.contains("END"))
        .map(|l| format!("{l}\n"))
        .collect();
    assert!(matches!(
        read_records(cut.as_bytes(), 40),
        Err(FrameError::MissingEnd { .. })
    ));
    // An END count that is not the number of records, or not the shard's size.
    let wrong = text.replace(&format!("{PREFIX}END 40"), &format!("{PREFIX}END 39"));
    assert!(matches!(
        read_records(wrong.as_bytes(), 40),
        Err(FrameError::WrongCount { .. })
    ));
    assert!(matches!(
        read_records(text.as_bytes(), 41),
        Err(FrameError::WrongCount { .. })
    ));
    // A framed line that is not a record.
    let bad = format!("{PREFIX}not json\n{text}");
    assert!(matches!(
        read_records(bad.as_bytes(), 40),
        Err(FrameError::BadLine { line: 1, .. })
    ));
}

#[test]
fn a_malformed_shard_is_an_error_not_a_panic() {
    let mut output = Vec::new();
    assert!(serve(&RUNNER, &b"{ not a shard"[..], &mut output, Some(1)).is_err());
    assert!(output.is_empty() || !String::from_utf8_lossy(&output).contains("END"));
}
