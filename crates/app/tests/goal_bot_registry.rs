//! DG-9a: goal bots in the catalog and the agent's `games` answer (contract rule 25; test 23's scratch-game case).

use agent::{Engine, NoProgress, parse_command};
use app::registry::Catalog;
use goals::conformance::{Corridor, CorridorBot};
use goals::runner::runner;

const CONFIG: &str = r#"{ "window": 30, "length": 400, "panic_seeds": [] }"#;

fn games(catalog: &Catalog) -> serde_json::Value {
    let mut engine = Engine::new(catalog.agent_registry(false));
    let games = engine
        .execute(
            parse_command(r#"{"command": "games"}"#).unwrap(),
            &NoProgress,
        )
        .unwrap();
    serde_json::to_value(games).unwrap()
}

#[test]
fn a_game_in_its_own_repository_registers_bots() {
    let catalog = Catalog::new()
        .game::<Corridor>(CONFIG, "a corridor of hazards")
        .bot(runner::<Corridor, CorridorBot>(
            "corridor-runner",
            "runs right and jumps",
        ))
        .unwrap()
        .bot(runner::<Corridor, CorridorBot>(
            "corridor-second",
            "the same, twice",
        ))
        .unwrap();
    let registry = catalog.agent_registry(false);
    let bots: Vec<&str> = registry.entries[0].bots.iter().map(|b| b.bot).collect();
    assert_eq!(bots, ["corridor-runner", "corridor-second"]);
    let found = catalog.goal_runner("corridor", "corridor-second").unwrap();
    assert_eq!((found.game, found.about), ("corridor", "the same, twice"));
    assert!(catalog.goal_runner("corridor", "nobody").is_none());
    assert!(catalog.goal_runner("pong", "corridor-runner").is_none());
    let v = games(&catalog);
    assert_eq!(
        v["games"][0]["bots"],
        serde_json::json!([
            { "name": "corridor-runner", "about": "runs right and jumps" },
            { "name": "corridor-second", "about": "the same, twice" }
        ])
    );
}

#[test]
fn a_bot_for_another_game_is_refused_and_games_without_bots_omit_the_field() {
    let catalog = Catalog::new().game::<pong::Pong>(include_str!("../../pong/pong.json"), "Pong");
    let error = catalog
        .clone()
        .bot(runner::<Corridor, CorridorBot>("corridor-runner", "runs"))
        .err()
        .expect("refused");
    assert!(error.to_string().contains("corridor"), "{error}");
    let error = Catalog::new()
        .bot(runner::<Corridor, CorridorBot>("corridor-runner", "runs"))
        .err()
        .expect("refused");
    assert!(error.to_string().contains("no game"), "{error}");
    let v = games(&catalog);
    assert!(v["games"][0].get("bots").is_none(), "{v}");
    assert!(catalog.agent_registry(false).entries[0].bots.is_empty());
}
