//! DG-6a: the pattern search over parameter grids (contract rules 22 and 23; test 18 without its budget clause and
//! test 19's determinism, logging, clamping and same-range cases).

use goals::conformance::{Corridor, CorridorBot};
use goals::evaluate::evaluate;
use goals::exec::LocalPool;
use goals::runner::{GoalRunner, runner};
use goals::status::Status;
use goals::tune::{Phase, StopReason, TuneStep, tune};
use goals::{Candidate, GoalsFile, ResolvedFile};
use serde_json::{Value, json};

const RUNNER: GoalRunner = runner::<Corridor, CorridorBot>("corridor-runner", "runs right");

fn file(window: u32, runs: u32, params: Value) -> ResolvedFile {
    let f: GoalsFile = serde_json::from_value(json!({
        "version": 1, "game": "corridor", "seed": 9,
        "config": { "window": window, "length": 200, "panic_seeds": [] },
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "novice": "novice" },
        "run": { "stops": [{ "event": { "kind": "died" } }, { "event": { "kind": "cleared" } }], "max_seconds": 30 },
        "metrics": { "death": { "time_to": { "event": { "kind": "died" } } } },
        "goals": [{ "name": "deaths", "profile": "novice", "metric": "death", "stat": { "rate": "reached" },
                    "target": { "between": [100, 200] }, "unit": "per_mille" }],
        "params": params,
        "budget": { "runs_per_eval": runs, "max_runs": 1000000 }
    }))
    .unwrap();
    RUNNER.load(&f, &json!({})).unwrap()
}

fn window_grid() -> Value {
    json!([{ "pointer": "/window", "kind": "int", "min": "20", "max": "52", "step": "1" }])
}

fn run(f: &ResolvedFile) -> (goals::tune::TuneResult, Vec<TuneStep>) {
    let mut steps = Vec::new();
    let result = tune(f, &RUNNER, &mut LocalPool::new(None), &mut |s| {
        steps.push(s.clone())
    })
    .unwrap();
    (result, steps)
}

#[test]
fn tuner_finds_a_window_that_meets_the_goal() {
    let f = file(26, 1000, window_grid());
    let (result, steps) = run(&f);
    assert_eq!(result.stop, StopReason::AllMet);
    let chosen = result.chosen.positions[0].expect("a grid value");
    assert!(
        result
            .evaluation
            .goals
            .iter()
            .all(|g| g.status == Status::Met)
    );
    let mut met = Vec::new();
    for i in 0..33 {
        let e = evaluate(
            &f,
            &RUNNER,
            &mut LocalPool::new(None),
            &Candidate {
                positions: vec![Some(i)],
            },
            0..1000,
        )
        .unwrap();
        if e.goals[0].status == Status::Met {
            met.push(i);
        }
    }
    assert!(
        met.contains(&chosen),
        "chose window {}, brute force finds {met:?} Met",
        20 + chosen
    );
    assert!(
        steps.len() < 33,
        "the search evaluated fewer candidates than the grid has"
    );
}

#[test]
fn tuner_is_deterministic_and_logs_everything() {
    // The base window 12 lies below the grid (its nearest value is 20), and length 200 sits at its grid's low end.
    let params = json!([
        { "pointer": "/window", "kind": "int", "min": "20", "max": "52", "step": "1" },
        { "pointer": "/length", "kind": "int", "min": "200", "max": "600", "step": "50" }
    ]);
    let f = file(12, 64, params);
    let (a, steps) = run(&f);
    let (b, again) = run(&f);
    assert_eq!(steps, again, "two tunes log the same steps");
    assert_eq!(a, b);
    assert_eq!(steps[0].phase, Phase::Base);
    assert_eq!(steps[0].candidate, Candidate::base(2));
    assert_eq!(steps[0].number, 0);
    // Candidate numbers are given in the order candidates are first proposed.
    let mut seen: Vec<u32> = Vec::new();
    for s in &steps {
        if !seen.contains(&s.number) {
            assert_eq!(s.number, seen.len() as u32, "{s:?}");
            seen.push(s.number);
        }
    }
    let (q, n) = (16, 64);
    for s in &steps {
        let range = match s.phase {
            Phase::Base | Phase::Confirm => [0, n],
            Phase::Sweep | Phase::Screen => [0, q],
        };
        assert_eq!(s.range, range, "{s:?}");
        // Positions never pass a grid's end.
        assert!(s.candidate.positions[0].is_none_or(|p| p <= 32));
        assert!(s.candidate.positions[1].is_none_or(|p| p <= 8));
    }
    // The sweep evaluates each parameter's ends; the search's move to the window grid's low end (clamped) and the
    // repeated looks at the current point come from the cache.
    let sweep: Vec<&TuneStep> = steps.iter().filter(|s| s.phase == Phase::Sweep).collect();
    assert_eq!(sweep.len(), 4);
    assert_eq!(sweep[0].candidate.positions, vec![Some(0), None]);
    assert_eq!(sweep[1].candidate.positions, vec![Some(32), None]);
    assert!(
        steps.iter().any(|s| s.cached),
        "cached evaluations are listed"
    );
    assert!(
        steps
            .iter()
            .filter(|s| s.cached)
            .all(|s| steps.iter().any(|t| !t.cached
                && t.candidate == s.candidate
                && t.range[0] == 0
                && t.range[1] >= s.range[1]))
    );
    // The length starts at its grid's low end, so its -s move clamps to the same point and is skipped.
    assert!(
        !steps
            .iter()
            .any(|s| s.phase == Phase::Screen && s.candidate.positions == vec![None, Some(0)])
    );
    assert!(matches!(a.stop, StopReason::Converged | StopReason::AllMet));
}
