//! The suite every `Executor` must pass (rules 17, 20 and 21): the same records as running each item in turn, in
//! item order, with the same digest; an empty batch; and the lowest-index panic for a batch with two panicking runs.

use crate::bot::game_seed;
use crate::conformance::{Corridor, CorridorBot};
use crate::digest::digest;
use crate::error::GoalsError;
use crate::exec::{Batch, Executor, run_one};
use crate::file::GoalsFile;
use crate::param::Candidate;
use crate::resolve::ResolvedFile;
use crate::runner::{GoalRunner, runner};
use serde_json::{Value, json};

/// The runner the suite uses; a remote worker must know it by this bot name.
pub const RUNNER: GoalRunner =
    runner::<Corridor, CorridorBot>("corridor-runner", "the conformance bot");

/// The suite's goals file: Corridor with a tunable `window`, two profiles, and `panic_runs` panicking at tick 5.
pub fn file(panic_runs: &[u32]) -> ResolvedFile {
    let seeds: Vec<u32> = panic_runs.iter().map(|r| game_seed(23, *r)).collect();
    let v: Value = json!({
        "version": 1, "game": "corridor", "seed": 23,
        "config": { "window": 25, "length": 400, "panic_seeds": seeds },
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "a": "average", "b": "slow" },
        "run": { "stops": ["run_end"], "max_seconds": 20 },
        "metrics": { "t": { "time_to": { "event": { "kind": "cleared" } } }, "jumps": { "count": { "kind": "jumped" } } },
        "goals": [{ "name": "g", "profile": "b", "metric": "t", "stat": { "percentile": 50 },
                    "target": { "at_most": 10 }, "unit": "seconds" }],
        "params": [{ "pointer": "/window", "kind": "int", "min": "10", "max": "40", "step": "5" }],
        "budget": { "runs_per_eval": 16, "max_runs": 20000 }
    });
    let f: GoalsFile = serde_json::from_value(v).expect("the suite's file parses");
    RUNNER
        .load(&f, &json!({}))
        .expect("the suite's file resolves")
}

/// Three candidates, two profiles, runs 0..12, interleaved so the item order is not a natural one.
pub fn batch() -> Batch {
    let mut items = Vec::new();
    for run in 0..12 {
        for (c, p) in [(2, 1), (0, 0), (1, 1), (2, 0)] {
            items.push((c, p, run));
        }
    }
    Batch {
        items,
        candidates: vec![
            Candidate::base(1),
            Candidate {
                positions: vec![Some(0)],
            },
            Candidate {
                positions: vec![Some(6)],
            },
        ],
    }
}

/// Runs the suite against `exec`; the error names the first difference.
pub fn check(exec: &mut dyn Executor) -> Result<(), String> {
    let f = file(&[]);
    let b = batch();
    let mut expected = Vec::new();
    for item in &b.items {
        expected.push(run_one(&RUNNER, &f, &b, *item).map_err(|e| format!("reference run: {e}"))?);
    }
    let got = exec
        .run(&RUNNER, &f, &b)
        .map_err(|e| format!("the batch failed: {e}"))?;
    if got.len() != expected.len() {
        return Err(format!(
            "{} records for {} items",
            got.len(),
            expected.len()
        ));
    }
    if let Some(i) = (0..got.len()).find(|i| got[*i] != expected[*i]) {
        return Err(format!(
            "item {i} ({:?}) differs from running it alone",
            b.items[i]
        ));
    }
    let (a, e) = (digest(&got), digest(&expected));
    if a.as_ref().ok() != e.as_ref().ok() {
        return Err("the digest differs".into());
    }
    let empty = Batch {
        items: Vec::new(),
        candidates: b.candidates.clone(),
    };
    match exec.run(&RUNNER, &f, &empty) {
        Ok(records) if records.is_empty() => {}
        other => return Err(format!("an empty batch gave {other:?}")),
    }
    // Runs 3 and 7 panic; the first item with run 3 is item 12, candidate 2, profile 1.
    match exec.run(&RUNNER, &file(&[3, 7]), &b) {
        Err(GoalsError::RunPanicked {
            candidate: 2,
            profile: 1,
            run: 3,
            ..
        }) => Ok(()),
        other => Err(format!(
            "a batch with panicking runs 3 and 7 gave {other:?}"
        )),
    }
}
