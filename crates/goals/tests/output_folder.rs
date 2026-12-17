//! DG-11a: the output folder shared by the command line and the agent (contract rules 26 and 27).

use goals::conformance::{Corridor, CorridorBot};
use goals::evaluate::evaluate;
use goals::exec::LocalPool;
use goals::output::{default_folder, holds_other_report, stem, write_all};
use goals::report::{Report, Source, Tree};
use goals::runner::{GoalRunner, runner};
use goals::{Candidate, GoalsFile, ResolvedFile};
use serde_json::json;
use std::path::{Path, PathBuf};

const RUNNER: GoalRunner = runner::<Corridor, CorridorBot>("corridor-runner", "runs right");

fn file(window: i64) -> ResolvedFile {
    let f: GoalsFile = serde_json::from_value(json!({
        "version": 1, "game": "corridor", "seed": 5,
        "config": { "window": window, "length": 200, "panic_seeds": [] },
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "novice": "novice" },
        "run": { "stops": [{ "event": { "kind": "died" } }, { "event": { "kind": "cleared" } }], "max_seconds": 10 },
        "metrics": {
            "death": { "time_to": { "event": { "kind": "died" } } },
            "reach": { "progress": "/x" }
        },
        "goals": [{ "name": "deaths", "profile": "novice", "metric": "death", "stat": { "rate": "reached" },
                    "target": { "at_least": 100 }, "unit": "per_mille" }],
        "report": { "heat_maps": [{ "name": "deaths", "event": { "kind": "died" }, "cell": "8" }] }
    }))
    .unwrap();
    RUNNER.load(&f, &json!({})).unwrap()
}

fn source(commit: &str) -> Source {
    Source {
        engine_commit: commit.into(),
        engine_tree: Tree::Clean,
        game_crate: "goals".into(),
        game_commit: commit.into(),
        game_tree: Tree::Clean,
        cargo_lock: "l".into(),
        rustc: "r".into(),
    }
}

fn report(window: i64, commit: &str) -> Report {
    let f = file(window);
    let e = evaluate(
        &f,
        &RUNNER,
        &mut LocalPool::new(Some(2)),
        &Candidate::base(0),
        0..16,
    )
    .unwrap();
    Report::evaluation(&f, &RUNNER, source(commit), &e, [0, 16], None).unwrap()
}

#[test]
fn the_stem_drops_the_goals_suffix() {
    assert_eq!(stem(Path::new("a/pong.goals.json")), "pong");
    assert_eq!(stem(Path::new("lantern.json")), "lantern");
    assert_eq!(stem(Path::new("odd")), "odd");
}

#[test]
fn the_folder_is_named_by_the_digest_and_written_whole() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("output_folder");
    let _ = std::fs::remove_dir_all(&root);
    let mut a = report(26, "c1");
    let digest = a.evaluations[0].evaluation.digest.to_hex();
    let folder = default_folder(&root, "corridor", &a);
    assert_eq!(
        folder,
        root.join(".linterna/goals")
            .join(format!("corridor-{digest}"))
    );
    assert!(
        !holds_other_report(&folder, &a).unwrap(),
        "an empty folder holds no report"
    );
    let mut notes = Vec::new();
    let path = write_all(&mut a, &RUNNER, &folder, &mut |n| notes.push(n)).unwrap();
    assert_eq!(path, folder.join("report.json"));
    for name in [
        "report.md",
        "heat-deaths.json",
        "heat-deaths.png",
        "curve-reach.csv",
        "curve-reach-stops.csv",
        "curve-reach.svg",
    ] {
        assert!(folder.join(name).exists(), "{name}");
    }
    assert!(
        a.kept.iter().any(|k| k.path.is_some()),
        "kept replays are written"
    );
    assert!(!notes.is_empty(), "the writer says what it is doing");
    // The same evaluation with other provenance is the same report; another config is not.
    assert!(!holds_other_report(&folder, &report(26, "c2")).unwrap());
    assert!(holds_other_report(&folder, &report(30, "c1")).unwrap());
}
