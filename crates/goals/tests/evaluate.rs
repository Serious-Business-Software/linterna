//! DG-5b1: evaluations, the digest's byte encoding and the determinism re-check (contract rules 5 and 20, tests 10
//! and 14's digest half).

use fixed::StateHash;
use game::PlayerInput;
use goals::conformance::{Corridor, CorridorBot, CorridorConfig, CorridorState};
use goals::digest::digest;
use goals::evaluate::evaluate;
use goals::exec::LocalPool;
use goals::runner::{GoalRunner, runner};
use goals::status::{goal_result, loss};
use goals::{Bot, Candidate, GoalsError, GoalsFile, Intent, ResolvedFile, RunRecord};
use serde_json::json;
use std::sync::atomic::{AtomicU32, Ordering};

const RUNNER: GoalRunner = runner::<Corridor, CorridorBot>("corridor-runner", "runs right");

fn file(bot: &str) -> GoalsFile {
    serde_json::from_value(json!({
        "version": 1, "game": "corridor", "seed": 5,
        "config": { "window": 30, "length": 300, "panic_seeds": [] },
        "players": [{ "slot": 0, "bot": bot }],
        "profiles": { "a": "expert", "b": "novice" },
        "run": { "stops": ["run_end"], "max_seconds": 20 },
        "metrics": { "jumps": { "count": { "kind": "jumped" } }, "t": { "time_to": { "event": { "kind": "cleared" } } } },
        "goals": [
            { "name": "fast", "profile": "a", "metric": "t", "stat": { "percentile": 50 },
              "target": { "at_most": 4 }, "unit": "seconds" },
            { "name": "clears", "profile": "b", "metric": "t", "stat": { "rate": "reached" },
              "target": { "at_least": 600 }, "unit": "per_mille", "weight": 2 }
        ]
    }))
    .unwrap()
}

fn resolved() -> ResolvedFile {
    RUNNER.load(&file("corridor-runner"), &json!({})).unwrap()
}

#[test]
fn evaluations_hold_records_goals_loss_and_digest() {
    let f = resolved();
    let base = Candidate::base(0);
    let e = evaluate(&f, &RUNNER, &mut LocalPool { jobs: 1 }, &base, 0..20).unwrap();
    assert_eq!(e.candidate, base);
    assert_eq!(e.records.len(), 40);
    let order: Vec<(u16, u32)> = e.records.iter().map(|r| (r.profile, r.run)).collect();
    let expected: Vec<(u16, u32)> = (0..2).flat_map(|p| (0..20).map(move |r| (p, r))).collect();
    assert_eq!(order, expected, "items by profile, then run index");
    let goals: Vec<_> = f
        .goals
        .iter()
        .map(|g| goal_result(&f, g, &e.records))
        .collect();
    assert_eq!(e.goals, goals);
    assert_eq!(e.loss, loss(&f, &goals));
    assert_eq!(e.digest, digest(&e.records).unwrap());
    for jobs in [2, 3, 8] {
        let again = evaluate(&f, &RUNNER, &mut LocalPool { jobs }, &base, 0..20).unwrap();
        assert_eq!(again, e, "jobs {jobs}");
    }
    let later = evaluate(&f, &RUNNER, &mut LocalPool { jobs: 4 }, &base, 100..120).unwrap();
    assert_ne!(later.digest, e.digest);
    assert_eq!(later.records[0].run, 100);
}

#[test]
fn the_digest_encoding_is_fixed() {
    let records = vec![
        RunRecord {
            candidate: 3,
            profile: 1,
            run: 17,
            game_seed: 0xDEAD_BEEF,
            bot_seeds: vec![1, 2],
            stopped_by: 2,
            ticks: 600,
            final_hash: StateHash {
                a: 0x0123_4567,
                b: 0x89AB_CDEF,
            },
            metrics: vec![None, Some(5), Some(-7), Some(1 << 40)],
            positions: vec![(0, [-1, 1 << 33]), (2, [65536, -(1 << 58)])],
            progress: Some(-3),
        },
        RunRecord {
            candidate: 0,
            profile: 0,
            run: 0,
            game_seed: 0,
            bot_seeds: vec![],
            stopped_by: 0,
            ticks: 1,
            final_hash: StateHash { a: 0, b: 0 },
            metrics: vec![],
            positions: vec![],
            progress: None,
        },
    ];
    // Computed offline by an independent implementation of `StateHasher` and the rule 20 encoding.
    assert_eq!(digest(&records).unwrap().to_hex(), "a3c141b2dc81b5dd");
    assert_eq!(digest(&[]).unwrap().to_hex(), "01fce5521efee872");
}

static STARTS: AtomicU32 = AtomicU32::new(0);

/// A bot that keeps state across runs: it waits as many ticks as runs have started in this process.
struct CountingBot {
    wait: u32,
}

impl Bot<Corridor> for CountingBot {
    fn start(_: &CorridorConfig, _: &CorridorState, _: u8) -> Self {
        CountingBot {
            wait: STARTS.fetch_add(1, Ordering::SeqCst),
        }
    }

    fn intent(&mut self, _: &CorridorState, tick: u32, _: &mut fixed::Rng) -> Intent {
        let mut player = PlayerInput::default();
        if tick >= self.wait {
            player.axis = [1, 0];
        }
        Intent {
            player,
            ..Intent::default()
        }
    }
}

#[test]
fn nondeterministic_bots_are_caught() {
    const COUNTING: GoalRunner = runner::<Corridor, CountingBot>("counting", "remembers");
    let f = COUNTING.load(&file("counting"), &json!({})).unwrap();
    match evaluate(
        &f,
        &COUNTING,
        &mut LocalPool { jobs: 2 },
        &Candidate::base(0),
        0..16,
    ) {
        Err(GoalsError::Nondeterministic { run }) => assert_eq!(run, 0),
        other => panic!("{other:?}"),
    }
}
