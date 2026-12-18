//! DG-16: Lantern's goal bot copes with delayed input (contract decision 2: the skill layer delays a bot's intents by
//! its reaction time). With no wanderers the maze is all there is, so a competent bot at novice reaction times should
//! escape nearly always, and a slower player almost as often.

use app::registry::Catalog;
use goals::evaluate::evaluate;
use goals::exec::LocalPool;
use goals::{Candidate, GoalsFile};
use serde_json::{Value, json};

/// Per mille of 64 runs of `profile` that escape within 300 seconds, with no wanderers.
fn escaped(profile: &str) -> i64 {
    let catalog = Catalog::builtin();
    let runner = catalog
        .goal_runner("lantern", "lantern-pathfinder")
        .unwrap();
    let mut config: Value =
        serde_json::from_str(catalog.default_config("lantern").unwrap()).unwrap();
    config["wanderers"] = json!(0);
    let f: GoalsFile = serde_json::from_value(json!({
        "version": 1, "game": "lantern", "seed": 11, "config": config,
        "players": [{ "slot": 0, "bot": "lantern-pathfinder" }],
        "profiles": { "p": profile },
        "run": { "stops": [{ "event": { "kind": "escaped" } }], "max_seconds": 300 },
        "metrics": { "escape": { "time_to": { "event": { "kind": "escaped" } } } },
        "goals": [{ "name": "escape", "profile": "p", "metric": "escape", "stat": { "rate": "reached" }, "target": { "at_least": 1 }, "unit": "per_mille" }]
    }))
    .unwrap();
    let file = runner.load(&f, &config).unwrap();
    let e = evaluate(
        &file,
        &runner,
        &mut LocalPool::new(None),
        &Candidate::base(0),
        0..64,
    )
    .unwrap();
    let reached = e.records.iter().filter(|r| r.metrics[0].is_some()).count() as i64;
    reached * 1000 / 64
}

#[test]
fn delayed_players_still_find_the_exit_of_an_empty_maze() {
    for (profile, at_least) in [("perfect", 1000), ("novice", 900), ("slow", 800)] {
        let rate = escaped(profile);
        assert!(
            rate >= at_least,
            "{profile} escaped {rate} per mille, want at least {at_least}"
        );
    }
}
