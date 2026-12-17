//! DG-6b: the budget with its held-out reserve, the held-out confirmation and the search log (contract rules 22a
//! and 24; test 18's budget clause, test 19's budget cases and test 20).

use goals::conformance::{Corridor, CorridorBot};
use goals::exec::LocalPool;
use goals::runner::{GoalRunner, runner};
use goals::search_log::SearchLog;
use goals::tune::{Phase, StopReason, TuneResult, TuneStep, tune};
use goals::{GoalsError, GoalsFile, ResolvedFile};
use serde_json::{Value, json};

const RUNNER: GoalRunner = runner::<Corridor, CorridorBot>("corridor-runner", "runs right");
const HELD_OUT: u32 = 1_000_000;

fn goals_file(window: u32, runs: u32, max_runs: u64, params: Value) -> GoalsFile {
    serde_json::from_value(json!({
        "version": 1, "game": "corridor", "seed": 9,
        "config": { "window": window, "length": 200, "panic_seeds": [] },
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "novice": "novice" },
        "run": { "stops": [{ "event": { "kind": "died" } }, { "event": { "kind": "cleared" } }], "max_seconds": 30 },
        "metrics": { "death": { "time_to": { "event": { "kind": "died" } } } },
        "goals": [{ "name": "deaths", "profile": "novice", "metric": "death", "stat": { "rate": "reached" },
                    "target": { "between": [100, 200] }, "unit": "per_mille" }],
        "params": params,
        "budget": { "runs_per_eval": runs, "max_runs": max_runs }
    }))
    .unwrap()
}

fn two_params() -> Value {
    json!([
        { "pointer": "/window", "kind": "int", "min": "20", "max": "52", "step": "1" },
        { "pointer": "/length", "kind": "int", "min": "200", "max": "600", "step": "50" }
    ])
}

/// A tune, with its search log finished by the held-out steps.
fn run(f: &ResolvedFile) -> (TuneResult, SearchLog) {
    let mut log = SearchLog::default();
    let result = tune(f, &RUNNER, &mut LocalPool::new(None), &mut |s| log.push(s)).unwrap();
    let search = log.steps.len();
    log.finish(&result);
    assert_eq!(
        log.steps.len(),
        search + 2,
        "the held-out steps of the base and the chosen candidate"
    );
    (result, log)
}

fn held_out(s: &TuneStep) -> bool {
    s.range[0] >= HELD_OUT
}

fn check_accounting(f: &ResolvedFile, result: &TuneResult, steps: &[TuneStep]) {
    let max = f.file.budget.max_runs.unwrap();
    assert!(result.spent <= max, "spent {} of {max}", result.spent);
    assert_eq!(result.spent, steps.iter().map(|s| s.cost).sum::<u64>());
    for s in steps {
        if s.cached || s.refused.is_some() {
            assert_eq!(s.cost, 0, "{s:?}");
        }
    }
}

#[test]
fn the_tune_stays_within_its_budget() {
    let params =
        json!([{ "pointer": "/window", "kind": "int", "min": "20", "max": "52", "step": "1" }]);
    let f = RUNNER
        .load(&goals_file(26, 1000, 20_000, params), &json!({}))
        .unwrap();
    let (result, log) = run(&f);
    assert_eq!(result.stop, StopReason::AllMet);
    check_accounting(&f, &result, &log.steps);
    // The base costs n, the confirmation of a screened candidate n - q.
    assert_eq!(log.steps[0].cost, 1000);
    let confirm = log
        .steps
        .iter()
        .find(|s| s.phase == Phase::Confirm)
        .unwrap();
    assert_eq!(confirm.cost, 750);
}

#[test]
fn a_budget_that_runs_out_stops_before_the_next_evaluation() {
    // n = 64, P = 1: the base costs 64 and the held-out reserve 4 * 64 = 256, leaving 80 of 400 for the search.
    let f = RUNNER
        .load(&goals_file(12, 64, 400, two_params()), &json!({}))
        .unwrap();
    let (result, log) = run(&f);
    assert_eq!(result.stop, StopReason::Budget);
    check_accounting(&f, &result, &log.steps);
    let search: u64 = log
        .steps
        .iter()
        .filter(|s| !held_out(s))
        .map(|s| s.cost)
        .sum();
    assert!(search + 256 <= 400, "the reserve is kept: {search}");
    assert!(
        search + 256 + 48 > 400,
        "it stopped only when the next confirmation (48) would not fit"
    );
    let held: u64 = log
        .steps
        .iter()
        .filter(|s| held_out(s))
        .map(|s| s.cost)
        .sum();
    assert_eq!(
        held,
        if result.chosen == goals::Candidate::base(2) {
            128
        } else {
            256
        }
    );
    // Exactly the minimum (base plus reserve) leaves no room for the search: only the base and held-out runs.
    let f = RUNNER
        .load(&goals_file(12, 64, 320, two_params()), &json!({}))
        .unwrap();
    let (result, log) = run(&f);
    assert_eq!(result.stop, StopReason::Budget);
    let phases: Vec<Phase> = log.steps.iter().map(|s| s.phase).collect();
    assert_eq!(phases, vec![Phase::Base, Phase::Confirm, Phase::Confirm]);
    assert!(log.steps[1..].iter().all(held_out));
    assert_eq!(result.chosen, goals::Candidate::base(2));
    assert_eq!(
        result.spent,
        64 + 128,
        "the base's held-out runs, once: the chosen candidate is the base"
    );
    assert!(log.steps[2].cached);
    // Below the minimum is refused when the file is loaded.
    let errors = RUNNER
        .load(&goals_file(12, 64, 319, two_params()), &json!({}))
        .unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| matches!(e, GoalsError::Invalid { field, .. } if field == "budget.max_runs")),
        "{errors:?}"
    );
}

#[test]
fn held_out_runs_confirm_the_result() {
    let f = RUNNER
        .load(&goals_file(12, 64, 2000, two_params()), &json!({}))
        .unwrap();
    let (result, log) = run(&f);
    for s in &log.steps {
        match held_out(s) {
            true => assert_eq!(
                (s.phase, s.range),
                (Phase::Confirm, [HELD_OUT, HELD_OUT + 128])
            ),
            false => assert!(
                s.range[1] <= 64,
                "the search never uses held-out runs: {s:?}"
            ),
        }
    }
    let [base, chosen] = &result.held_out;
    assert_eq!(base.candidate, goals::Candidate::base(2));
    assert_eq!(chosen.candidate, result.chosen);
    for e in [base, chosen] {
        assert_eq!(e.records.len(), 128);
        assert!(
            e.records
                .iter()
                .all(|r| (HELD_OUT..HELD_OUT + 128).contains(&r.run))
        );
    }
    let held: Vec<&TuneStep> = log.steps.iter().filter(|s| held_out(s)).collect();
    assert_eq!(held[0].number, 0);
    assert_eq!(held[1].number, result.number);
    assert_eq!(
        held[1].cached,
        result.chosen == base.candidate,
        "the same candidate twice is run once"
    );
    // The search log writes one JSON line per step.
    let text = log.lines().unwrap();
    assert_eq!(text.lines().count(), log.steps.len());
    let first: TuneStep = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    assert_eq!(first, log.steps[0]);
}
