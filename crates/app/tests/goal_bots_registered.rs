//! DG-9b: Pong and Lantern register their goal bots (contract rule 25; test 23's Pong and Lantern cases).

use agent::{Engine, NoProgress, parse_command};
use app::registry::Catalog;
use goals::evaluate::evaluate;
use goals::exec::LocalPool;
use goals::{Candidate, GoalsFile};
use serde_json::{Value, json};

/// A goals file with one player of skill `profile` and one goal on `metric`.
fn goals_file(
    game: &str,
    bot: &str,
    profile: &str,
    config: Value,
    stops: &[&str],
    metric: Value,
) -> GoalsFile {
    let stops: Vec<Value> = stops
        .iter()
        .map(|k| json!({ "event": { "kind": k } }))
        .collect();
    serde_json::from_value(json!({
        "version": 1, "game": game, "seed": 3, "config": config,
        "players": [{ "slot": 0, "bot": bot }],
        "profiles": { "players": profile },
        "run": { "stops": stops, "max_seconds": 120 },
        "metrics": { "it": metric },
        "goals": [{ "name": "it", "profile": "players", "metric": "it", "stat": { "rate": "reached" },
                    "target": { "at_least": 1 }, "unit": "per_mille" }]
    }))
    .unwrap()
}

/// A 64-run evaluation of `bot` with skill `profile` on `game`, through the built-in catalog, with `changes` made to
/// the game's default config; returns how many runs reached the metric.
fn reached(
    game: &str,
    bot: &str,
    profile: &str,
    changes: Value,
    stops: &[&str],
    metric: Value,
) -> usize {
    let catalog = Catalog::builtin();
    let runner = catalog.goal_runner(game, bot).expect("registered");
    // A goals file's config replaces the default, so the changes are made to a copy of the default.
    let mut config: Value = serde_json::from_str(catalog.default_config(game).unwrap()).unwrap();
    for (key, value) in changes.as_object().unwrap() {
        config[key] = value.clone();
    }
    let file = goals_file(game, bot, profile, config.clone(), stops, metric);
    let file = runner.load(&file, &config).unwrap();
    let e = evaluate(
        &file,
        &runner,
        &mut LocalPool::new(None),
        &Candidate::base(0),
        0..64,
    )
    .unwrap();
    assert_eq!(e.records.len(), 64);
    e.records.iter().filter(|r| r.metrics[0].is_some()).count()
}

#[test]
fn pong_and_lantern_list_their_bots() {
    let mut engine = Engine::new(Catalog::builtin().agent_registry(false));
    let games = engine
        .execute(
            parse_command(r#"{"command": "games"}"#).unwrap(),
            &NoProgress,
        )
        .unwrap();
    let v = serde_json::to_value(games).unwrap();
    let bots = |game: &str| -> Vec<String> {
        let g = v["games"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["name"] == game)
            .unwrap();
        g["bots"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| b["name"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(bots("pong"), ["pong-tracker"]);
    assert_eq!(bots("lantern"), ["lantern-pathfinder"]);
}

#[test]
fn the_pong_tracker_returns_the_ball() {
    // The tracker plays the left paddle against Pong's own bot and hits the ball back.
    let config = json!({ "p1": "human", "p2": "bot", "win_score": 3 });
    let hits = json!({ "time_to": { "event": { "kind": "paddle_hit", "id": 0 } } });
    let perfect = reached(
        "pong",
        "pong-tracker",
        "perfect",
        config.clone(),
        &["win"],
        hits.clone(),
    );
    assert_eq!(perfect, 64, "a perfect tracker hits the ball in every run");
    let average = reached("pong", "pong-tracker", "average", config, &["win"], hits);
    assert!(
        average >= 48,
        "an average tracker hit the ball in {average} of 64 runs"
    );
}

#[test]
fn the_lantern_pathfinder_plays_like_lanterns_own_bot() {
    // With perfect skill the pathfinder is Lantern's own bot (`/bot`), so it escapes as often; human delays and
    // hesitation make it escape less often.
    let escaped = json!({ "time_to": { "event": { "kind": "escaped" } } });
    let stops = ["escaped", "caught"];
    let own = reached(
        "lantern",
        "lantern-pathfinder",
        "perfect",
        json!({ "bot": true }),
        &stops,
        escaped.clone(),
    );
    let perfect = reached(
        "lantern",
        "lantern-pathfinder",
        "perfect",
        json!({ "bot": false }),
        &stops,
        escaped.clone(),
    );
    let average = reached(
        "lantern",
        "lantern-pathfinder",
        "average",
        json!({ "bot": false }),
        &stops,
        escaped,
    );
    assert!(own >= 32, "Lantern's own bot escaped in {own} of 64 runs");
    assert_eq!(perfect, own);
    assert!(average < perfect, "average {average}, perfect {perfect}");
}
