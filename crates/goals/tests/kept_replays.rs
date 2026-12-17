//! DG-7b: kept replays (contract rule 19; test 21's replay cases).

use game::replay::{load_game_replay, verify};
use goals::conformance::{Corridor, CorridorBot};
use goals::evaluate::{Evaluation, evaluate};
use goals::exec::LocalPool;
use goals::keep::{KEEP_LIMIT, select};
use goals::report::{Report, Source, Tree};
use goals::runner::{GoalRunner, runner};
use goals::stats::{Estimate, percentile};
use goals::{Candidate, GoalsError, GoalsFile, ResolvedFile};
use serde_json::{Value, json};
use std::path::PathBuf;

const RUNNER: GoalRunner = runner::<Corridor, CorridorBot>("corridor-runner", "runs right");

fn file(profiles: &[&str], max_seconds: u32) -> ResolvedFile {
    let goals: Vec<Value> = profiles
        .iter()
        .map(|p| json!({ "name": format!("deaths {p}"), "profile": p, "metric": "death", "stat": { "percentile": 50 },
                         "target": { "at_least": 1 }, "unit": "seconds" }))
        .collect();
    let named: serde_json::Map<String, Value> = profiles
        .iter()
        .map(|p| (p.to_string(), json!("novice")))
        .collect();
    let f: GoalsFile = serde_json::from_value(json!({
        "version": 1, "game": "corridor", "seed": 5,
        "config": { "window": 30, "length": 440, "panic_seeds": [] },
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": named,
        "run": { "stops": [{ "event": { "kind": "died" } }, { "event": { "kind": "cleared" } }], "max_seconds": max_seconds },
        "metrics": {
            "cause": { "category": { "event": "died", "field": "value", "names": { "pit": 1, "spike": 2 } } },
            "death": { "time_to": { "event": { "kind": "died" } } }
        },
        "goals": goals
    }))
    .unwrap();
    RUNNER.load(&f, &json!({})).unwrap()
}

fn source() -> Source {
    Source {
        engine_commit: "c".into(),
        engine_tree: Tree::Clean,
        game_crate: "goals".into(),
        game_commit: "c".into(),
        game_tree: Tree::Clean,
        cargo_lock: "l".into(),
        rustc: "r".into(),
    }
}

fn dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn eval(f: &ResolvedFile) -> Evaluation {
    evaluate(
        f,
        &RUNNER,
        &mut LocalPool { jobs: 3 },
        &Candidate::base(0),
        0..64,
    )
    .unwrap()
}

#[test]
fn the_kept_runs_follow_rule_19() {
    let f = file(&["novice"], 4);
    let e = eval(&f);
    let kept = select(&f, &e);
    let has = |run: u32, reason: &str| {
        kept.iter()
            .any(|k| k.run == run && k.reasons.iter().any(|r| r == reason))
    };
    // The run nearest the median death time, ties to the lower index.
    let deaths: Vec<Option<i64>> = e.records.iter().map(|r| r.metrics[1]).collect();
    let Estimate::At(median) = percentile(&deaths, 50, true).estimate else {
        panic!("deaths are reached")
    };
    let nearest = e
        .records
        .iter()
        .filter_map(|r| r.metrics[1].map(|v| (v.abs_diff(median), r.run)))
        .min()
        .unwrap()
        .1;
    assert!(has(nearest, "nearest the median of death"), "{kept:?}");
    // The three lowest-index runs of each category value and each stop reason, and of the tick limit.
    let mut groups = 0;
    for (reason, matches) in [
        (
            "cause is pit",
            Box::new(|r: &goals::record::RunRecord| r.metrics[0] == Some(1))
                as Box<dyn Fn(&_) -> bool>,
        ),
        (
            "cause is spike",
            Box::new(|r: &goals::record::RunRecord| r.metrics[0] == Some(2)),
        ),
        (
            "stopped by stops[0]",
            Box::new(|r: &goals::record::RunRecord| r.stopped_by == 0),
        ),
        (
            "stopped by stops[1]",
            Box::new(|r: &goals::record::RunRecord| r.stopped_by == 1),
        ),
        (
            "stopped by the tick limit",
            Box::new(|r: &goals::record::RunRecord| r.stopped_by == 2),
        ),
    ] {
        let runs: Vec<u32> = e
            .records
            .iter()
            .filter(|r| matches(r))
            .map(|r| r.run)
            .take(3)
            .collect();
        groups += usize::from(!runs.is_empty());
        for run in &runs {
            assert!(has(*run, reason), "{reason} {run}: {kept:?}");
        }
        let all = kept
            .iter()
            .filter(|k| k.reasons.iter().any(|r| r == reason))
            .count();
        assert_eq!(all, runs.len(), "{reason}");
    }
    assert_eq!(
        groups, 5,
        "the scenario reaches every kind of reason: {kept:?}"
    );
    // One entry per run, with the record's stop tick; none has a path before replays are written.
    let mut runs: Vec<u32> = kept.iter().map(|k| k.run).collect();
    runs.sort_unstable();
    runs.dedup();
    assert_eq!(runs.len(), kept.len());
    for k in &kept {
        let r = e.records.iter().find(|r| r.run == k.run).unwrap();
        assert_eq!(
            (k.profile.as_str(), k.stop_tick, &k.path),
            ("novice", r.ticks, &None)
        );
    }
}

#[test]
fn kept_replays_verify_and_end_at_their_stop() {
    let f = file(&["novice"], 4);
    let e = eval(&f);
    let mut report = Report::evaluation(&f, &RUNNER, source(), &e, [0, 64], None).unwrap();
    let out = dir("goals_kept");
    report.keep_replays(&RUNNER, &out).unwrap();
    assert!(!report.kept.is_empty());
    for k in &report.kept {
        let path = k
            .path
            .as_ref()
            .expect("every kept run has a replay under the limit");
        assert!(path.starts_with("replays/"), "{path}");
        let replay = load_game_replay(&std::fs::read_to_string(out.join(path)).unwrap()).unwrap();
        assert_eq!(verify::<Corridor>(&replay).unwrap(), None);
        assert_eq!(
            replay.inputs.len() as u32,
            k.stop_tick,
            "the replay ends at the stop: {k:?}"
        );
    }
    let v = serde_json::to_value(&report).unwrap();
    assert_eq!(v["kept"].as_array().unwrap().len(), report.kept.len());
    // A record whose final hash the re-run does not give is refused.
    let mut bad = e.clone();
    let first = report.kept[0].run;
    let record = bad.records.iter_mut().find(|r| r.run == first).unwrap();
    record.final_hash = fixed::StateHash { a: 1, b: 2 };
    let mut report = Report::evaluation(&f, &RUNNER, source(), &bad, [0, 64], None).unwrap();
    let err = report
        .keep_replays(&RUNNER, &dir("goals_kept_bad"))
        .unwrap_err();
    assert!(
        matches!(err, GoalsError::Nondeterministic { run } if run == first),
        "{err:?}"
    );
}

#[test]
fn at_most_64_replays_in_list_order() {
    let profiles = ["a", "b", "c", "d", "e", "f", "g", "h"];
    let f = file(&profiles, 4);
    let e = eval(&f);
    let kept = select(&f, &e);
    assert!(
        kept.len() > KEEP_LIMIT,
        "the scenario has more than {KEEP_LIMIT}: {}",
        kept.len()
    );
    // The medians of every profile come first, in profile order.
    for (i, p) in profiles.iter().enumerate() {
        assert_eq!(kept[i].profile, *p);
        assert!(kept[i].reasons[0].starts_with("nearest the median"));
    }
    let mut report = Report::evaluation(&f, &RUNNER, source(), &e, [0, 64], None).unwrap();
    report
        .keep_replays(&RUNNER, &dir("goals_kept_many"))
        .unwrap();
    assert_eq!(
        report.kept.len(),
        kept.len(),
        "the rest are named without a replay"
    );
    assert_eq!(
        report.kept.iter().filter(|k| k.path.is_some()).count(),
        KEEP_LIMIT
    );
    assert!(report.kept[..KEEP_LIMIT].iter().all(|k| k.path.is_some()));
}
