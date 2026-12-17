//! DG-3b2: `runner::<G, B>` builds a `Copy` `GoalRunner` in a const, whose checks, candidate acceptance, runs,
//! replays and queries are the game's (contract rules 2, 19, 22 and 25).

use game::query::{Condition, count, first_tick};
use game::replay::{load_game_replay, verify};
use goals::conformance::{Corridor, CorridorBot};
use goals::metrics::record_run;
use goals::runner::{GoalRunner, candidate_config, runner};
use goals::{Candidate, GoalsError, GoalsFile};
use serde_json::{Value, json};

const RUNNERS: [GoalRunner; 1] = [runner::<Corridor, CorridorBot>(
    "corridor-runner",
    "runs right",
)];

fn default() -> Value {
    json!({ "window": 30, "length": 400, "panic_seeds": [] })
}

fn file(edit: impl FnOnce(&mut Value)) -> GoalsFile {
    let mut v = json!({
        "version": 1,
        "game": "corridor",
        "seed": 3,
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "novice": "novice" },
        "run": { "stops": [{ "event": { "kind": "died" } }, "run_end"], "max_seconds": 30 },
        "metrics": { "x": { "final": "/x" }, "t": { "time_to": "run_end" } },
        "goals": [
            { "name": "g", "profile": "novice", "metric": "x", "stat": { "percentile": 50 },
              "target": { "at_least": 100 }, "unit": "raw" }
        ],
        "params": [{ "pointer": "/window", "kind": "int", "min": "0", "max": "40", "step": "20" }],
        "budget": { "runs_per_eval": 16, "max_runs": 20000 }
    });
    edit(&mut v);
    serde_json::from_value(v).unwrap()
}

fn fields(errors: Vec<GoalsError>) -> Vec<String> {
    errors
        .into_iter()
        .map(|e| match e {
            GoalsError::Invalid { field, .. } => field,
            other => panic!("not a field error: {other:?}"),
        })
        .collect()
}

#[test]
fn runner_is_const_copy_and_names_its_game() {
    let r = RUNNERS[0];
    let copy = r;
    assert_eq!(
        (r.game, r.bot, r.about, r.tick_rate),
        ("corridor", "corridor-runner", "runs right", 60)
    );
    assert_eq!(copy.game, r.game);
}

#[test]
fn load_checks_names_config_and_pointers() {
    let r = RUNNERS[0];
    let resolved = r.load(&file(|_| {}), &default()).unwrap();
    assert_eq!(resolved.tick_rate, 60);
    assert_eq!(resolved.file.config, Some(default()));
    let errors = r
        .load(
            &file(|v| {
                v["game"] = json!("pong");
                v["players"][0]["bot"] = json!("other");
                v["config"] = json!({ "window": 0, "length": 400, "panic_seeds": [] });
            }),
            &default(),
        )
        .unwrap_err();
    assert_eq!(fields(errors), vec!["game", "players[0].bot", "config"]);
    let errors = r
        .load(
            &file(|v| {
                v["metrics"]["x"] = json!({ "final": "/nope" });
                v["metrics"]["p"] = json!({ "progress": "/also_nope" });
                v["report"] = json!({ "heat_maps": [
                    { "name": "h", "event": { "kind": "died" }, "pointer": "/missing", "cell": "5" }
                ] });
            }),
            &default(),
        )
        .unwrap_err();
    assert_eq!(
        fields(errors),
        vec!["metrics.p", "metrics.x", "report.heat_maps[0].pointer"]
    );
    let errors = r
        .load(
            &file(|v| v["config"] = json!({ "window": "wide" })),
            &default(),
        )
        .unwrap_err();
    assert_eq!(fields(errors), vec!["config"]);
}

#[test]
fn accepts_runs_replays_and_queries() {
    let r = RUNNERS[0];
    let f = r.load(&file(|_| {}), &default()).unwrap();
    let refused = Candidate {
        positions: vec![Some(0)],
    };
    let wide = Candidate {
        positions: vec![Some(2)],
    };
    let base = Candidate::base(1);
    assert!((r.accepts)(&f, &refused).unwrap_err().contains("window"));
    assert_eq!((r.accepts)(&f, &wide), Ok(()));
    assert_eq!((r.accepts)(&f, &base), Ok(()));
    assert_eq!(candidate_config(&f, &wide).unwrap()["window"], json!(40));
    assert_eq!(candidate_config(&f, &base).unwrap(), default());

    let record = (r.run_item)(&f, &wide, 0, 4).unwrap();
    let config = candidate_config(&f, &wide).unwrap();
    let direct = record_run::<Corridor, CorridorBot>(&f, &config, 0, 0, 4, false)
        .unwrap()
        .0;
    assert_eq!(record, direct);
    assert_eq!(record.candidate, 0, "the executor numbers candidates");

    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("goals_runner");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("run4.json");
    let replayed = (r.replay)(&f, &wide, 0, 4, &path).unwrap();
    assert_eq!(replayed, record, "a kept replay re-creates the same run");
    let replay = load_game_replay(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(verify::<Corridor>(&replay).unwrap(), None);
    let cond = Condition::parse("/x >= 50").unwrap();
    let expected = (
        first_tick::<Corridor>(&replay, &cond).unwrap(),
        count::<Corridor>(&replay, &cond).unwrap(),
    );
    assert!(expected.0.is_some());
    assert_eq!((r.query)(&path, "/x >= 50").unwrap(), expected);
    assert!((r.query)(&path, "/x >=").is_err());
    assert!((r.query)(&dir.join("absent.json"), "/x >= 50").is_err());
}
