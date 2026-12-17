//! DG-7a2: `reproduce` and `report.md` (contract rule 20; test 21's reproduce cases).

use goals::conformance::{Corridor, CorridorBot};
use goals::evaluate::evaluate;
use goals::exec::LocalPool;
use goals::report::{Report, Source, Timing, Tree};
use goals::report_md::{markdown, write_markdown};
use goals::reproduce::reproduce;
use goals::runner::{GoalRunner, runner};
use goals::search_log::SearchLog;
use goals::tune::tune;
use goals::{Candidate, GoalsFile, ResolvedFile};
use serde_json::json;

const RUNNER: GoalRunner = runner::<Corridor, CorridorBot>("corridor-runner", "runs right");

fn file() -> ResolvedFile {
    let f: GoalsFile = serde_json::from_value(json!({
        "version": 1, "game": "corridor", "seed": 9,
        "config": { "window": 26, "length": 200, "panic_seeds": [] },
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "novice": "novice" },
        "run": { "stops": [{ "event": { "kind": "died" } }, { "event": { "kind": "cleared" } }], "max_seconds": 30 },
        "metrics": { "death": { "time_to": { "event": { "kind": "died" } } } },
        "goals": [
            { "name": "deaths", "profile": "novice", "metric": "death", "stat": { "rate": "reached" },
              "target": { "between": [100, 200] }, "unit": "per_mille" },
            { "name": "late", "profile": "novice", "metric": "death", "stat": { "percentile": 50 },
              "target": { "at_least": 2 }, "unit": "seconds" }
        ],
        "params": [{ "pointer": "/window", "kind": "int", "min": "20", "max": "52", "step": "1" }],
        "budget": { "runs_per_eval": 64, "max_runs": 3000 }
    }))
    .unwrap();
    RUNNER.load(&f, &json!({})).unwrap()
}

fn source(tree: Tree) -> Source {
    Source {
        engine_commit: "0123abcd".into(),
        engine_tree: tree,
        game_crate: "goals".into(),
        game_commit: "0123abcd".into(),
        game_tree: Tree::Clean,
        cargo_lock: "feedface".into(),
        rustc: "rustc 1.95.0".into(),
    }
}

fn tuned(timing: Timing) -> Report {
    let f = file();
    let mut log = SearchLog::default();
    let result = tune(&f, &RUNNER, &mut LocalPool { jobs: 3 }, &mut |s| {
        log.push(s)
    })
    .unwrap();
    log.finish(&result);
    Report::tune(
        &f,
        &RUNNER,
        source(Tree::Clean),
        &result,
        &log,
        Some(timing),
    )
    .unwrap()
}

#[test]
fn reproduce_finds_the_edited_run() {
    let report = tuned(Timing {
        started: "2026-12-17T10:00:00Z".into(),
        seconds: 3,
        runs_per_second: 900,
    });
    let ok = reproduce(&report, &RUNNER, &mut LocalPool { jobs: 2 }).unwrap();
    assert_eq!(ok.mismatch, None);
    assert!(ok.warnings.is_empty(), "{:?}", ok.warnings);
    let mut v = serde_json::to_value(&report).unwrap();
    let record = &mut v["evaluations"][1]["evaluation"]["records"][37];
    record["ticks"] = json!(record["ticks"].as_u64().unwrap() + 1);
    let (profile, run) = (
        record["profile"].as_u64().unwrap(),
        record["run"].as_u64().unwrap(),
    );
    let edited = Report::from_json(&v.to_string()).unwrap();
    let bad = reproduce(&edited, &RUNNER, &mut LocalPool { jobs: 2 }).unwrap();
    let m = bad.mismatch.expect("the edited record is found");
    assert_eq!(
        (
            m.evaluation.as_str(),
            u64::from(m.profile),
            u64::from(m.run)
        ),
        ("held_out_chosen", profile, run)
    );
    // A stored digest that does not match is caught even when the records do.
    let mut v = serde_json::to_value(&report).unwrap();
    v["provenance"]["digests"][0]["digest"] = json!("0000000000000000");
    let m = reproduce(
        &Report::from_json(&v.to_string()).unwrap(),
        &RUNNER,
        &mut LocalPool { jobs: 1 },
    )
    .unwrap();
    assert_eq!(
        m.mismatch.map(|m| m.evaluation),
        Some("held_out_base".to_string())
    );
}

#[test]
fn dirty_trees_warn_and_markdown_reads_well() {
    let f = file();
    let e = evaluate(
        &f,
        &RUNNER,
        &mut LocalPool { jobs: 2 },
        &Candidate::base(1),
        0..64,
    )
    .unwrap();
    let report = Report::evaluation(&f, &RUNNER, source(Tree::Dirty), &e, [0, 64], None).unwrap();
    let r = reproduce(&report, &RUNNER, &mut LocalPool { jobs: 1 }).unwrap();
    assert_eq!(r.mismatch, None);
    assert_eq!(
        r.warnings.len(),
        1,
        "a dirty tree cannot check the code: {:?}",
        r.warnings
    );
    let md = markdown(&report);
    assert!(md.lines().next().unwrap().contains("dirty"), "{md}");
    assert!(md.contains("| Goal | Profile | Target |"));
    assert!(
        md.contains("| deaths | novice | 100 to 200 per mille |"),
        "{md}"
    );
    assert!(md.contains("| late | novice | at least 2.000 s |"), "{md}");

    let tuned = tuned(Timing {
        started: "x".into(),
        seconds: 1,
        runs_per_second: 1,
    });
    let md = markdown(&tuned);
    assert!(
        md.starts_with("# Goals report: corridor"),
        "a clean report starts with its title: {md}"
    );
    assert!(md.contains("held-out"));
    assert!(md.contains("change `seed`"));
    assert!(md.contains("| Before | After | Status |"));
    assert!(md.contains("## Search log"));
    let steps = tuned.search_log.len();
    assert_eq!(
        md.lines()
            .filter(|l| l.starts_with("| ") && l.contains(" | screen | "))
            .count(),
        tuned
            .search_log
            .iter()
            .filter(|s| s.phase == goals::tune::Phase::Screen)
            .count()
    );
    assert!(md.contains(&format!("{steps} evaluations")));
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("goals_report_md");
    std::fs::create_dir_all(&dir).unwrap();
    let path = write_markdown(&tuned, &dir).unwrap();
    assert_eq!(std::fs::read_to_string(path).unwrap(), md);
}
