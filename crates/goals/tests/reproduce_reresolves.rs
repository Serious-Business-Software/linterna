//! Review R4b: `reproduce` re-resolves the report's goals file from its source with the runner instead of trusting
//! the stored resolution, so a hand-edited tick limit, goal or profile cannot run (contract rule 20).

use goals::conformance::{Corridor, CorridorBot};
use goals::evaluate::evaluate;
use goals::exec::LocalPool;
use goals::file::Stat;
use goals::report::{Report, Source, Tree};
use goals::reproduce::reproduce;
use goals::runner::{GoalRunner, runner};
use goals::{Candidate, GoalsError, GoalsFile};
use serde_json::json;

const RUNNER: GoalRunner = runner::<Corridor, CorridorBot>("corridor-runner", "runs right");

#[test]
fn a_report_whose_resolution_differs_from_its_source_is_refused() {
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
    let f = RUNNER.load(&f, &json!({})).unwrap();
    let e = evaluate(
        &f,
        &RUNNER,
        &mut LocalPool { jobs: 2 },
        &Candidate::base(0),
        0..16,
    )
    .unwrap();
    let source = Source {
        engine_commit: "c".into(),
        engine_tree: Tree::Clean,
        game_crate: "goals".into(),
        game_commit: "c".into(),
        game_tree: Tree::Clean,
        cargo_lock: "l".into(),
        rustc: "r".into(),
    };
    let report = Report::evaluation(&f, &RUNNER, source, &e, [0, 16], None).unwrap();
    assert_eq!(
        reproduce(&report, &RUNNER, &mut LocalPool { jobs: 2 })
            .unwrap()
            .mismatch,
        None
    );
    let mut ticks = report.clone();
    ticks.provenance.file.max_ticks += 1;
    let mut stat = report.clone();
    stat.provenance.file.goals[0].stat = Stat::Percentile(0);
    let mut seconds = report.clone();
    seconds.provenance.file.file.run.max_seconds = 1_000_000;
    for bad in [ticks, stat, seconds] {
        let error = reproduce(&bad, &RUNNER, &mut LocalPool { jobs: 2 }).unwrap_err();
        assert!(
            matches!(&error, GoalsError::Invalid { .. }) && error.to_string().contains("source"),
            "{error}"
        );
    }
}
