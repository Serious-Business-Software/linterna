//! DG-5a: `LocalPool` runs a batch on any number of threads with the same records, and reports the lowest-index
//! failing run (contract rule 17, tests 14's job-count half and 15).

use goals::conformance::{Corridor, CorridorBot};
use goals::exec::{Batch, Executor, LocalPool};
use goals::runner::{GoalRunner, runner};
use goals::{Candidate, GoalsError, GoalsFile, ResolvedFile, game_seed};
use serde_json::{Value, json};

const RUNNER: GoalRunner = runner::<Corridor, CorridorBot>("corridor-runner", "runs right");

fn file(config: Value) -> ResolvedFile {
    let v = json!({
        "version": 1, "game": "corridor", "seed": 11, "config": config,
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "a": "perfect", "b": "novice" },
        "run": { "stops": ["run_end"], "max_seconds": 20 },
        "metrics": { "t": { "time_to": "run_end" }, "jumps": { "count": { "kind": "jumped" } } },
        "goals": [{ "name": "g", "profile": "b", "metric": "t", "stat": { "percentile": 50 },
                    "target": { "at_most": 10 }, "unit": "seconds" }],
        "params": [{ "pointer": "/window", "kind": "int", "min": "0", "max": "40", "step": "10" }],
        "budget": { "runs_per_eval": 16, "max_runs": 20000 }
    });
    let f: GoalsFile = serde_json::from_value(v).unwrap();
    RUNNER.load(&f, &json!({})).unwrap()
}

fn config(panic_runs: &[u32]) -> Value {
    let seeds: Vec<u32> = panic_runs.iter().map(|r| game_seed(11, *r)).collect();
    json!({ "window": 20, "length": 300, "panic_seeds": seeds })
}

/// Items over two candidates and both profiles, interleaved so the order is not the natural one.
fn batch(runs: std::ops::Range<u32>) -> Batch {
    let mut items = Vec::new();
    for run in runs {
        items.push((1, 1, run));
        items.push((0, 0, run));
    }
    Batch {
        items,
        candidates: vec![
            Candidate::base(1),
            Candidate {
                positions: vec![Some(4)],
            },
        ],
    }
}

#[test]
fn records_do_not_depend_on_jobs() {
    let f = file(config(&[]));
    let b = batch(0..24);
    let one = LocalPool { jobs: 1 }.run(&RUNNER, &f, &b).unwrap();
    assert_eq!(one.len(), b.items.len());
    for (record, item) in one.iter().zip(&b.items) {
        assert_eq!((record.candidate, record.profile, record.run), *item);
        let direct = (RUNNER.run_item)(&f, &b.candidates[item.0 as usize], item.1, item.2).unwrap();
        assert_eq!(record.final_hash, direct.final_hash);
        assert_eq!(record.metrics, direct.metrics);
    }
    for jobs in [2, 3, 8] {
        assert_eq!(
            LocalPool { jobs }.run(&RUNNER, &f, &b).unwrap(),
            one,
            "jobs {jobs}"
        );
    }
    assert!(LocalPool::new(None).jobs >= 1);
    assert_eq!(LocalPool::new(Some(0)).jobs, 1);
    assert_eq!(LocalPool::new(Some(6)).jobs, 6);
}

#[test]
fn a_panicking_run_is_reported() {
    let f = file(config(&[5, 11]));
    let b = batch(0..16);
    for jobs in [1, 8] {
        let mut pool = LocalPool { jobs };
        match pool.run(&RUNNER, &f, &b) {
            Err(GoalsError::RunPanicked {
                candidate,
                profile,
                run,
                message,
            }) => {
                // Item 10 is (candidate 1, profile 1, run 5), before item 11 (candidate 0, profile 0, run 5).
                assert_eq!((candidate, profile, run), (1, 1, 5), "jobs {jobs}");
                assert!(message.contains("panic"), "{message}");
            }
            other => panic!("jobs {jobs}: {other:?}"),
        }
    }
}

#[test]
fn a_failing_run_stops_the_batch_at_the_lowest_index() {
    // Candidate 1 sets `window` 0, which `init` refuses: its first item (index 0) fails for any number of jobs.
    let f = file(config(&[]));
    let mut b = batch(0..8);
    b.candidates[1] = Candidate {
        positions: vec![Some(0)],
    };
    for jobs in [1, 3, 8] {
        let mut pool = LocalPool { jobs };
        match pool.run(&RUNNER, &f, &b) {
            Err(GoalsError::Invalid { field, .. }) => assert_eq!(field, "config", "jobs {jobs}"),
            other => panic!("jobs {jobs}: {other:?}"),
        }
    }
}
