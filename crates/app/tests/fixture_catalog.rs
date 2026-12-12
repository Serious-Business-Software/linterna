//! The engine's own catalog after the games split: the default agent catalog has Pong and Lantern, the previews add
//! the fixture games, every registered game's default config parses, and each sample runs from its default config and
//! its replay verifies (F-80). It checks what is contained, never the whole list, so it holds whichever showcase games
//! are still registered.

use app::game_cmd::{Common, GameCommand};
use app::registry;
use game::replay::load_game_replay;

const FIXTURES: [&str; 6] = [
    "pong",
    "lantern",
    "particles",
    "physics-fixture",
    "dodge",
    "platformer",
];

fn names(registry: agent::Registry) -> Vec<&'static str> {
    registry.entries.iter().map(|e| e.name).collect()
}

#[test]
fn the_catalogs_contain_the_fixture_games() {
    let default = names(registry::agent_registry());
    for name in ["pong", "lantern"] {
        assert!(default.contains(&name), "{default:?}");
    }
    assert!(!default.contains(&"dodge"), "the samples are previews only");
    let previews = names(registry::agent_registry_with_previews());
    let table = registry::registered_games();
    for name in FIXTURES {
        assert!(previews.contains(&name), "{name}: {previews:?}");
        assert!(table.contains(&name), "{name}: {table:?}");
    }
    for name in table {
        serde_json::from_str::<serde_json::Value>(registry::default_config(name).unwrap()).unwrap();
    }
    assert!(registry::default_config("nope").is_none());
}

#[test]
fn each_sample_runs_and_its_replay_verifies() {
    for game in ["dodge", "platformer"] {
        let record = std::env::temp_dir().join(format!(
            "linterna-fixture-{game}-{}.json",
            std::process::id()
        ));
        let command = GameCommand::Run {
            common: Common::default(),
            ticks: 120,
            record: Some(record.clone()),
        };
        let output = registry::run_command(game, command).unwrap().unwrap();
        assert_eq!(output["tick"], 120, "{game}");
        let text = std::fs::read_to_string(&record).unwrap();
        std::fs::remove_file(&record).unwrap();
        let replay = load_game_replay(&text).unwrap();
        assert_eq!(
            registry::verify_replay(&replay).unwrap(),
            serde_json::json!({"ok": true}),
            "{game}"
        );
    }
}
