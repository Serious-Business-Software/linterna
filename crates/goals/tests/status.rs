//! DG-4b: rates with Wilson intervals, goal status and loss with tie-breaking (contract rules 14 to 16, tests 12
//! and 13). `wilson.csv` was computed offline at 80 significant digits.

use fixed::StateHash;
use goals::rates::{rate, wilson};
use goals::stats::{Bound, Estimate};
use goals::status::{Score, Status, goal_result, loss, miss, status_of};
use goals::{GoalsFile, ResolvedFile, RunRecord, Target, resolve};
use serde_json::json;

#[test]
fn rates_and_wilson_intervals() {
    let text = std::fs::read_to_string(format!(
        "{}/tests/data/wilson.csv",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let mut rows = 0;
    for line in text.lines().skip(1) {
        let r: Vec<i64> = line.split(',').map(|c| c.parse().unwrap()).collect();
        let (n, x) = (r[0] as u32, r[1] as u32);
        assert_eq!(rate(x, n), r[2], "n {n} x {x}");
        assert_eq!(wilson(x, n), [r[3], r[4]], "n {n} x {x}");
        rows += 1;
    }
    assert!(rows >= 40);
    assert_eq!(rate(1, 16), 63, "62.5 rounds half up");
    assert_eq!(rate(1, 2000), 1, "0.5 rounds half up");
    assert_eq!(rate(0, 0), 0);
}

#[test]
fn status_boundaries() {
    use Bound::{At, NotReached as NR, Open};
    let between = Target::Between(10, 20);
    let cases = [
        ([At(10), At(20)], between, Status::Met),
        ([At(9), At(20)], between, Status::Uncertain),
        ([At(21), At(30)], between, Status::Missed),
        ([At(0), At(9)], between, Status::Missed),
        ([Open, Open], between, Status::Uncertain),
        ([Open, At(5)], Target::AtMost(5), Status::Met),
        ([Open, At(6)], Target::AtMost(5), Status::Uncertain),
        ([At(6), Open], Target::AtMost(5), Status::Missed),
        ([At(6), NR], Target::AtMost(5), Status::Missed),
        ([At(3), NR], Target::AtMost(5), Status::Uncertain),
        ([At(3), NR], Target::AtLeast(3), Status::Met),
        ([NR, NR], Target::AtLeast(100), Status::Met),
        ([NR, NR], Target::AtMost(100), Status::Missed),
        ([Open, At(2)], Target::AtLeast(3), Status::Missed),
        ([Open, Open], Target::AtLeast(0), Status::Uncertain),
    ];
    for (interval, target, status) in cases {
        assert_eq!(
            status_of(&interval, &target),
            status,
            "{interval:?} {target:?}"
        );
    }
}

#[test]
fn loss_per_target_kind() {
    use Estimate::{At, NoData, NotReached};
    let cases = [
        (At(15), Target::Between(10, 20), 0),
        (At(25), Target::Between(10, 20), 500),
        (At(1), Target::Between(10, 20), 900),
        (At(0), Target::Between(10, 20), 1000),
        (At(7), Target::Between(5, 5), 1000),
        (At(5), Target::Between(5, 5), 0),
        (NotReached, Target::AtMost(7000), 28),
        (NotReached, Target::AtLeast(7000), 0),
        (At(50), Target::AtLeast(100), 500),
        (At(3), Target::AtMost(0), 1000),
        (At(-300), Target::AtLeast(-200), 500),
        (At(i64::MAX), Target::AtMost(i64::MIN), 1000),
        (NoData, Target::AtLeast(0), 1000),
    ];
    for (estimate, target, expected) in cases {
        assert_eq!(
            miss(&estimate, &target, 7200),
            expected,
            "{estimate:?} {target:?}"
        );
    }
    let a = Score {
        loss: 10,
        missed: 0,
        uncertain: 3,
        candidate: 9,
    };
    let b = Score {
        loss: 10,
        missed: 1,
        uncertain: 0,
        candidate: 1,
    };
    let c = Score {
        loss: 10,
        missed: 0,
        uncertain: 2,
        candidate: 12,
    };
    let d = Score {
        loss: 10,
        missed: 0,
        uncertain: 2,
        candidate: 4,
    };
    let e = Score {
        loss: 9,
        missed: 5,
        uncertain: 5,
        candidate: 50,
    };
    let mut all = vec![a, b, c, d, e];
    all.sort();
    assert_eq!(all, vec![e, d, c, a, b]);
}

fn file() -> ResolvedFile {
    let v = json!({
        "version": 1, "game": "corridor", "seed": 1,
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "a": "perfect", "b": "novice" },
        "run": { "stops": ["run_end"], "max_seconds": 10 },
        "metrics": {
            "cause": { "category": { "event": "died", "field": "value", "names": { "pit": 1, "spike": 2 } } },
            "jumps": { "count": { "kind": "jumped" } },
            "t": { "time_to": "run_end" }
        },
        "goals": [
            { "name": "p50", "profile": "b", "metric": "t", "stat": { "percentile": 50 },
              "target": { "at_most": 5 }, "unit": "seconds" },
            { "name": "done", "profile": "b", "metric": "t", "stat": { "rate": "reached" },
              "target": { "at_least": 500 }, "unit": "per_mille" },
            { "name": "quick", "profile": "b", "metric": "t", "stat": { "rate": { "at_most": 3 } },
              "target": { "at_least": 100 }, "unit": "per_mille", "weight": 3 },
            { "name": "pits", "profile": "b", "metric": "cause", "stat": { "rate": { "is": "pit" } },
              "target": { "at_most": 900 }, "unit": "per_mille" },
            { "name": "jumps", "profile": "b", "metric": "jumps", "stat": "mean",
              "target": { "between": [2, 8] }, "unit": "count" },
            { "name": "few", "profile": "a", "metric": "jumps", "stat": "mean",
              "target": { "at_least": 0 }, "unit": "count" }
        ]
    });
    let f: GoalsFile = serde_json::from_value(v).unwrap();
    resolve(f, 60, json!({}), &|_| Ok(())).unwrap()
}

fn record(profile: u16, run: u32, cause: Option<i64>, jumps: i64, t: Option<i64>) -> RunRecord {
    RunRecord {
        candidate: 0,
        profile,
        run,
        game_seed: 0,
        bot_seeds: vec![0],
        stopped_by: 0,
        ticks: 1,
        final_hash: StateHash { a: 0, b: 0 },
        metrics: vec![cause, Some(jumps), t],
        positions: vec![],
        progress: None,
    }
}

#[test]
fn goal_results_status_and_loss() {
    let f = file();
    // Profile b: 20 runs; t = 60 * (i + 1) ticks for even i, not reached for odd; cause pit for i < 5, spike for
    // 5..10, none after; jumps = i.
    let mut records: Vec<RunRecord> = (0..20u32)
        .map(|i| {
            let t = (i % 2 == 0).then_some(60 * (i64::from(i) + 1));
            let cause = match i {
                0..5 => Some(1),
                5..10 => Some(2),
                _ => None,
            };
            record(1, i, cause, i64::from(i), t)
        })
        .collect();
    records.extend((0..15u32).map(|i| record(0, i, None, 1, Some(5))));
    let results: Vec<_> = f
        .goals
        .iter()
        .map(|g| goal_result(&f, g, &records))
        .collect();
    // p50 of 20 with 10 censored: rank 10 is the 10th of 10 reached values (t = 60 * 19 = 1140 ticks).
    let p50 = &results[0];
    assert_eq!(p50.estimate, Estimate::At(1140));
    assert_eq!((p50.runs, p50.censored, p50.missing), (20, 10, 0));
    assert_eq!(p50.interval[1], Bound::NotReached);
    assert_eq!(
        p50.status,
        Status::Missed,
        "1140 ticks is past 300 and the interval agrees"
    );
    let done = &results[1];
    assert_eq!(done.estimate, Estimate::At(500));
    assert_eq!(
        done.interval,
        [Bound::At(wilson(10, 20)[0]), Bound::At(wilson(10, 20)[1])]
    );
    assert_eq!(done.status, Status::Uncertain);
    // At most 3 seconds = 180 ticks: runs 0 (60) and 2 (180), odd runs being censored; so 2 of 20.
    assert_eq!(results[2].estimate, Estimate::At(100));
    assert_eq!(results[2].censored, 10);
    // Five pits of twenty runs, the ten without a death counting as not matching.
    let pits = &results[3];
    assert_eq!(pits.estimate, Estimate::At(250));
    assert_eq!((pits.runs, pits.missing), (20, 10));
    assert_eq!(pits.status, Status::Met);
    assert_eq!(results[4].estimate, Estimate::At(9), "floor(190 / 20)");
    // Profile a has 15 runs: Uncertain even though every value is far inside the target.
    let few = &results[5];
    assert_eq!(few.estimate, Estimate::At(1));
    assert_eq!(few.interval, [Bound::At(1), Bound::At(1)]);
    assert_eq!(few.status, Status::Uncertain);
    // Loss: p50 misses by (1140 - 300) / 300 -> capped 1000; quick (weight 3) is at 100 -> 0; jumps 9 vs [2, 8]
    // -> 1 / 6 -> 166; the rest are inside.
    assert_eq!(loss(&f, &results), 1000 + 166);
    let score = Score::of(7, &f, &results);
    assert_eq!(
        score,
        Score {
            loss: 1166,
            missed: 1,
            uncertain: 4,
            candidate: 7
        }
    );

    // A mean over a value past 2^40 is NoData, Uncertain, with a warning naming the run; loss counts it 1000.
    records[3].metrics[1] = Some((1 << 40) + 1);
    let jumps = goal_result(&f, &f.goals[4], &records);
    assert_eq!(jumps.estimate, Estimate::NoData);
    assert_eq!(jumps.status, Status::Uncertain);
    assert!(
        jumps
            .warning
            .as_deref()
            .is_some_and(|w| w.contains("run 3")),
        "{:?}",
        jumps.warning
    );
    // All values missing: NoData.
    let none: Vec<RunRecord> = (0..20).map(|i| record(1, i, None, 0, None)).collect();
    let pits = goal_result(&f, &f.goals[3], &none);
    assert_eq!(
        (pits.estimate, pits.status),
        (Estimate::NoData, Status::Uncertain)
    );
}
