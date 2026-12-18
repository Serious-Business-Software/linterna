//! Review R4b: a worker re-resolves its shard's goals file from the source with its runner and refuses a shard whose
//! resolution differs (a tick limit or goal edited in transit never runs on the host).

use goals::conformance::{Corridor, CorridorBot};
use goals::runner::{GoalRunner, runner};
use goals::{Candidate, GoalsError, GoalsFile, ResolvedFile};
use goals_remote::worker::{Shard, serve};
use serde_json::json;

const RUNNER: GoalRunner = runner::<Corridor, CorridorBot>("corridor-runner", "runs right");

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

fn shard(file: ResolvedFile) -> Vec<u8> {
    let shard = Shard {
        file,
        items: (0..4u32).map(|r| (0, 0, r)).collect(),
        candidates: vec![Candidate::base(0)],
    };
    serde_json::to_vec(&shard).unwrap()
}

#[test]
fn a_shard_whose_resolution_differs_from_its_source_is_refused() {
    let mut out = Vec::new();
    assert_eq!(
        serve(&RUNNER, &shard(file())[..], &mut out, Some(1)).unwrap(),
        4
    );
    let mut tampered = file();
    tampered.max_ticks += 1;
    let mut out = Vec::new();
    let error = serve(&RUNNER, &shard(tampered)[..], &mut out, Some(1)).unwrap_err();
    assert!(
        matches!(&error, GoalsError::Invalid { .. }) && error.to_string().contains("source"),
        "{error}"
    );
    assert!(out.is_empty(), "no records for a refused shard");
}
