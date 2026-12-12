//! A catalog is a value: a game in its own repository builds one with its own games and runs the engine's command
//! line and agent tools against it. One game is enough for `game-run`, `game-verify`, the agent's `games` and the
//! default config; a preview shows only with previews; and the built-in catalog is the engine's table.

use app::Catalog;
use app::agent::{Engine, NoProgress, parse_command};
use app::cli::Tool;
use app::game_cmd::{Common, GameCommand};
use clap::Parser;

const PONG: &str = include_str!("../../pong/pong.json");

fn one_game() -> Catalog {
    Catalog::new().game::<pong::Pong>(PONG, "Pong, alone in its catalog")
}

fn bots() -> Common {
    Common {
        sets: vec!["/p1=\"bot\"".into(), "/p2=\"bot\"".into()],
        seed: 1,
        ..Common::default()
    }
}

#[test]
fn a_catalog_with_one_game_runs_it() {
    let catalog = one_game();
    assert_eq!(catalog.names(), ["pong"]);
    assert_eq!(catalog.default_config("pong"), Some(PONG));
    assert!(catalog.default_config("lantern").is_none());
    let run = |c: &Catalog| {
        let cmd = GameCommand::Run {
            common: bots(),
            ticks: 300,
            record: None,
        };
        c.run_command("pong", cmd).unwrap().unwrap()
    };
    let json = run(&catalog);
    assert_eq!(json["game"], "pong");
    assert_eq!(
        json,
        run(&Catalog::builtin()),
        "the same run as the built-in Pong"
    );
    let lantern = GameCommand::Run {
        common: Common::default(),
        ticks: 1,
        record: None,
    };
    let error = catalog
        .run_command("lantern", lantern)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("lantern") && error.contains("pong"),
        "{error}"
    );
}

#[test]
fn a_catalog_verifies_its_games_replays() {
    let record = std::env::temp_dir().join(format!("linterna-catalog-{}.json", std::process::id()));
    let cmd = GameCommand::Run {
        common: bots(),
        ticks: 120,
        record: Some(record.clone()),
    };
    one_game().run_command("pong", cmd).unwrap();
    let text = std::fs::read_to_string(&record).unwrap();
    std::fs::remove_file(&record).unwrap();
    let replay = game::replay::load_game_replay(&text).unwrap();
    assert_eq!(one_game().verify_replay(&replay).unwrap()["ok"], true);
    assert!(Catalog::new().verify_replay(&replay).is_err());
}

#[test]
fn the_agent_lists_a_catalogs_games() {
    let catalog = one_game()
        .game::<lantern::Lantern>(include_str!("../../lantern/lantern.json"), "Lantern")
        .preview();
    let names = |previews| -> Vec<&str> {
        catalog
            .agent_registry(previews)
            .entries
            .iter()
            .map(|e| e.name)
            .collect()
    };
    assert_eq!(names(false), ["pong"]);
    assert_eq!(names(true), ["pong", "lantern"]);
    let mut engine = Engine::new(catalog.agent_registry(false));
    let games = engine
        .execute(
            parse_command(r#"{"command": "games"}"#).unwrap(),
            &NoProgress,
        )
        .unwrap();
    let games = serde_json::to_value(games).unwrap().to_string();
    assert!(games.contains("Pong, alone in its catalog"), "{games}");
    assert!(!games.contains("\"lantern\""), "{games}");
}

#[test]
fn the_command_line_runs_against_a_catalog() {
    let tool = Tool::parse_from(["linterna", "game-run", "pong", "--ticks", "10"]);
    app::tool::run_tool(&one_game(), tool).unwrap();
    let tool = Tool::parse_from(["linterna", "game-run", "lantern", "--ticks", "10"]);
    let error = app::tool::run_tool(&one_game(), tool)
        .unwrap_err()
        .to_string();
    assert!(error.contains("unknown game"), "{error}");
}

#[test]
fn the_built_in_catalog_is_the_engine_table() {
    let builtin = Catalog::builtin();
    assert_eq!(builtin.names(), app::registry::registered_games());
    let names =
        |r: app::agent::Registry| -> Vec<&str> { r.entries.iter().map(|e| e.name).collect() };
    assert_eq!(
        names(builtin.agent_registry(false)),
        names(app::registry::agent_registry())
    );
    assert_eq!(
        names(builtin.agent_registry(true)),
        names(app::registry::agent_registry_with_previews())
    );
    assert_eq!(builtin.bundle_names(), app::registry::games());
    assert_eq!(one_game().bundle_names(), ["pong"]);
}
