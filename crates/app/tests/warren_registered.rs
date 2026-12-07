//! Warren is an agent preview like the samples: its default config loads, runs, records and verifies.

use app::game_cmd::{Common, GameCommand};
use app::registry;
use game::replay::load_game_replay;

#[test]
fn warren_is_a_preview_but_not_in_the_default_catalog() {
    let names = |r: agent::Registry| -> Vec<&str> { r.entries.iter().map(|e| e.name).collect() };
    assert!(names(registry::agent_registry_with_previews()).contains(&"warren"));
    assert!(!names(registry::agent_registry()).contains(&"warren"));
}

#[test]
fn warren_runs_from_its_default_config_and_its_replay_verifies() {
    let record = std::env::temp_dir().join(format!("linterna-warren-{}.json", std::process::id()));
    let output = registry::run_command(
        "warren",
        GameCommand::Run {
            common: Common::default(),
            ticks: 240,
            record: Some(record.clone()),
        },
    )
    .unwrap()
    .unwrap();
    assert_eq!(output["tick"], 240);
    let text = std::fs::read_to_string(&record).unwrap();
    std::fs::remove_file(&record).unwrap();
    let replay = load_game_replay(&text).unwrap();
    assert_eq!(
        registry::verify_replay(&replay).unwrap(),
        serde_json::json!({"ok": true})
    );
}
