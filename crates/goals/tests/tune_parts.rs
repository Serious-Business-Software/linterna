//! DG-6a1: the pieces the tuner builds on: an evaluation re-assembled from a prefix of another's records or from two
//! ranges equals a direct evaluation (rule 22's "at no cost" prefixes), and a base value's nearest grid position.

use goals::conformance::{Corridor, CorridorBot};
use goals::evaluate::{assemble, evaluate};
use goals::exec::LocalPool;
use goals::runner::{GoalRunner, runner};
use goals::{Candidate, Encoding, GoalsFile, ParamKind, ParamSpec};
use serde_json::json;

const RUNNER: GoalRunner = runner::<Corridor, CorridorBot>("corridor-runner", "runs right");

#[test]
fn prefixes_and_merges_equal_direct_evaluations() {
    let f: GoalsFile = serde_json::from_value(json!({
        "version": 1, "game": "corridor", "seed": 4,
        "config": { "window": 30, "length": 200, "panic_seeds": [] },
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "a": "average", "b": "novice" },
        "run": { "stops": ["run_end"], "max_seconds": 20 },
        "metrics": { "death": { "time_to": { "event": { "kind": "died" } } } },
        "goals": [
            { "name": "x", "profile": "a", "metric": "death", "stat": { "rate": "reached" },
              "target": { "at_most": 100 }, "unit": "per_mille" },
            { "name": "y", "profile": "b", "metric": "death", "stat": { "percentile": 25 },
              "target": { "at_least": 2 }, "unit": "seconds" }
        ]
    }))
    .unwrap();
    let f = RUNNER.load(&f, &json!({})).unwrap();
    let c = Candidate::base(0);
    let mut pool = LocalPool { jobs: 3 };
    let all = evaluate(&f, &RUNNER, &mut pool, &c, 0..64).unwrap();
    let head = evaluate(&f, &RUNNER, &mut pool, &c, 0..16).unwrap();
    let tail = evaluate(&f, &RUNNER, &mut pool, &c, 16..64).unwrap();
    let prefix = all.records.iter().filter(|r| r.run < 16).cloned().collect();
    assert_eq!(assemble(&f, &c, prefix).unwrap(), head);
    let mut merged = head.records.clone();
    merged.extend(tail.records);
    assert_eq!(assemble(&f, &c, merged).unwrap(), all);
}

fn spec(
    kind: ParamKind,
    encoding: Option<Encoding>,
    min: &str,
    max: &str,
    step: &str,
) -> ParamSpec {
    ParamSpec {
        pointer: "/p".into(),
        kind,
        encoding,
        min: min.into(),
        max: max.into(),
        step: step.into(),
    }
}

#[test]
fn base_values_find_their_nearest_grid_position() {
    let int = spec(ParamKind::Int, None, "20", "52", "1").grid().unwrap();
    assert_eq!(int.nearest(&json!(26)), Some((6, true)));
    assert_eq!(int.nearest(&json!(12)), Some((0, false)));
    assert_eq!(int.nearest(&json!(90)), Some((32, false)));
    let even = spec(ParamKind::Int, None, "0", "10", "2").grid().unwrap();
    assert_eq!(
        even.nearest(&json!(5)),
        Some((2, false)),
        "ties go to the lower position"
    );
    let dec = spec(ParamKind::Fx, Some(Encoding::Decimal), "0.5", "2", "0.25")
        .grid()
        .unwrap();
    assert_eq!(dec.nearest(&json!("1.25")), Some((3, true)));
    assert_eq!(dec.nearest(&json!("1.3")), Some((3, false)));
    assert_eq!(dec.nearest(&json!("1")), Some((2, true)));
    let raw = spec(ParamKind::Fx, Some(Encoding::Raw), "1", "3", "0.5")
        .grid()
        .unwrap();
    assert_eq!(raw.nearest(&json!(98304)), Some((1, true)), "1.5 as raw Fx");
    assert_eq!(raw.nearest(&json!(100000)), Some((1, false)));
    for bad in [json!(1.5), json!("wide"), json!(null), json!([1])] {
        assert_eq!(int.nearest(&bad), None, "{bad}");
    }
}
