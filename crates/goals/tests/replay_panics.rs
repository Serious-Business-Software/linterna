//! Review fix: a game that panics while a kept run is re-run with recording is `RunPanicked` naming the run, like a
//! panic in the run itself (rules 8 and 19), not an abort of the command.

use goals::conformance::{Corridor, CorridorBot};
use goals::evaluate::evaluate;
use goals::exec::LocalPool;
use goals::keep::{select, write_replays};
use goals::runner::{GoalRunner, runner};
use goals::{Candidate, GoalsError, GoalsFile, ResolvedFile, RunRecord};
use serde_json::json;
use std::path::{Path, PathBuf};

const RUNNER: GoalRunner = runner::<Corridor, CorridorBot>("corridor-runner", "runs right");

fn panicking(
    _: &ResolvedFile,
    _: &Candidate,
    _: u16,
    _: u32,
    _: &Path,
) -> Result<RunRecord, GoalsError> {
    panic!("the recording broke")
}

#[test]
fn a_panic_while_writing_a_kept_replay_is_run_panicked() {
    let f: GoalsFile = serde_json::from_value(json!({
        "version": 1, "game": "corridor", "seed": 9,
        "config": { "window": 26, "length": 200, "panic_seeds": [] },
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "novice": "novice" },
        "run": { "stops": [{ "event": { "kind": "died" } }], "max_seconds": 30 },
        "metrics": { "death": { "time_to": { "event": { "kind": "died" } } } },
        "goals": [{ "name": "a", "profile": "novice", "metric": "death", "stat": { "rate": "reached" }, "target": { "at_least": 1 }, "unit": "per_mille" }]
    }))
    .unwrap();
    let file = RUNNER.load(&f, &json!({})).unwrap();
    let e = evaluate(
        &file,
        &RUNNER,
        &mut LocalPool { jobs: 2 },
        &Candidate::base(0),
        0..16,
    )
    .unwrap();
    let mut kept = select(&file, &e);
    let first = kept[0].run;
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("replay_panics");
    let _ = std::fs::remove_dir_all(&dir);
    let broken = GoalRunner {
        replay: panicking,
        ..RUNNER
    };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        write_replays(&file, &broken, &e, &mut kept, &dir)
    }));
    match result {
        Ok(Err(GoalsError::RunPanicked { run, message, .. })) => {
            assert_eq!(run, first);
            assert!(message.contains("the recording broke"), "{message}");
        }
        other => panic!("{:?}", other.map_err(|_| "the panic escaped write_replays")),
    }
}
