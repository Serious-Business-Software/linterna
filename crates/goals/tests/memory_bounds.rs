//! Review R4d: memory stays bounded. A record keeps at most `metrics::MAX_POSITIONS` heat-map positions (the first
//! ones, so the result is still deterministic), and the search keeps no heat positions in the evaluations it caches
//! for reuse (only reported evaluations draw heat maps; held-out ones keep theirs).

use goals::conformance::{Corridor, CorridorBot};
use goals::evaluate::evaluate;
use goals::exec::LocalPool;
use goals::metrics::MAX_POSITIONS;
use goals::runner::{GoalRunner, runner};
use goals::tune::tune;
use goals::{Candidate, GoalsFile, ResolvedFile};
use serde_json::{Value, json};

const RUNNER: GoalRunner = runner::<Corridor, CorridorBot>("corridor-runner", "runs right");

fn file(length: u32, maps: usize, params: Value, runs: u32) -> ResolvedFile {
    let map = |i: usize| json!({ "name": format!("jumps{i}"), "event": { "kind": "jumped" }, "cell": "100" });
    let f: GoalsFile = serde_json::from_value(json!({
        "version": 1, "game": "corridor", "seed": 5,
        "config": { "window": 40, "length": length, "panic_seeds": [] },
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "p": "perfect" },
        "run": { "stops": [{ "event": { "kind": "died" } }, { "event": { "kind": "cleared" } }], "max_seconds": 1000 },
        "metrics": { "jumps": { "count": { "kind": "jumped" } } },
        "goals": [{ "name": "a", "profile": "p", "metric": "jumps", "stat": { "percentile": 50 }, "target": { "at_least": 100000 }, "unit": "count" }],
        "report": { "heat_maps": (0..maps).map(map).collect::<Vec<_>>() },
        "params": params,
        "budget": { "runs_per_eval": runs, "max_runs": 2000 }
    }))
    .unwrap();
    RUNNER.load(&f, &json!({})).unwrap()
}

#[test]
fn a_record_keeps_at_most_the_cap_of_positions() {
    let f = file(100_000, 8, json!([]), 16);
    let e = evaluate(
        &f,
        &RUNNER,
        &mut LocalPool::new(None),
        &Candidate::base(0),
        0..1,
    )
    .unwrap();
    let r = &e.records[0];
    let jumps = r.metrics[0].unwrap() as usize;
    assert!(
        jumps * 8 > MAX_POSITIONS,
        "the run must match more events than the cap: {jumps} jumps"
    );
    assert_eq!(r.positions.len(), MAX_POSITIONS);
    // The first ones, in event order: every map gets the first jump's position.
    assert_eq!(
        r.positions[..8].iter().map(|p| p.0).collect::<Vec<_>>(),
        (0..8).collect::<Vec<u16>>()
    );
}

#[test]
fn the_search_caches_no_heat_positions_but_held_out_runs_keep_them() {
    let params =
        json!([{ "pointer": "/window", "kind": "int", "min": "10", "max": "40", "step": "10" }]);
    let f = file(400, 1, params, 16);
    let result = tune(&f, &RUNNER, &mut LocalPool::new(None), &mut |_| {}).unwrap();
    for e in [&result.evaluation, &result.base] {
        assert!(
            e.records.iter().all(|r| r.positions.is_empty()),
            "search evaluations carry no positions"
        );
    }
    for e in &result.held_out {
        assert!(
            e.records.iter().any(|r| !r.positions.is_empty()),
            "held-out evaluations keep theirs"
        );
    }
}
