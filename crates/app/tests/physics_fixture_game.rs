//! The physics fixture is registered like other games but stays off the default catalog, and its
//! replays verify through the ordinary CLI registry path.

use app::game_cmd::{Common, GameCommand};
use app::registry;
use game::replay::load_game_replay;

#[test]
fn legacy_games_keep_the_default_catalog_and_the_fixture_is_preview_only() {
    let names: Vec<&str> = registry::agent_registry()
        .entries
        .iter()
        .map(|entry| entry.name)
        .collect();
    assert_eq!(names, ["pong", "lantern"]);
    assert!(!registry::games().contains(&"physics-fixture"));
    let previews: Vec<&str> = registry::agent_registry_with_previews()
        .entries
        .iter()
        .map(|entry| entry.name)
        .collect();
    assert!(previews.contains(&"physics-fixture"), "{previews:?}");
}

#[test]
fn the_fixture_game_runs_and_verifies_through_the_cli_registry() {
    let record = std::env::temp_dir().join(format!(
        "linterna-physics-fixture-{}.json",
        std::process::id()
    ));
    let output = registry::run_command(
        "physics-fixture",
        GameCommand::Run {
            common: Common::default(),
            ticks: 30,
            record: Some(record.clone()),
        },
    )
    .unwrap()
    .unwrap();
    assert_eq!(output["game"], "physics-fixture");
    assert_eq!(output["tick"], 30);
    let text = std::fs::read_to_string(&record).unwrap();
    std::fs::remove_file(&record).unwrap();
    let replay = load_game_replay(&text).unwrap();
    assert_eq!(
        registry::verify_replay(&replay).unwrap(),
        serde_json::json!({"ok": true})
    );
}

#[test]
fn an_unavailable_pinned_backend_fails_the_fixture_replay_clearly() {
    let record = std::env::temp_dir().join(format!(
        "linterna-physics-fixture-bad-{}.json",
        std::process::id()
    ));
    registry::run_command(
        "physics-fixture",
        GameCommand::Run {
            common: Common::default(),
            ticks: 4,
            record: Some(record.clone()),
        },
    )
    .unwrap();
    let text = std::fs::read_to_string(&record).unwrap();
    std::fs::remove_file(&record).unwrap();
    let mut replay = load_game_replay(&text).unwrap();
    replay.config["backend_name"] = "scripted-missing".into();
    let error = registry::verify_replay(&replay).unwrap_err().to_string();
    assert!(error.contains("backend unavailable"), "{error}");
}
