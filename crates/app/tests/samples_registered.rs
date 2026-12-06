//! The sample games are agent previews whose default configs load, run, record and verify (F-80).

use app::game_cmd::{Common, GameCommand};
use app::registry;
use game::replay::load_game_replay;

#[test]
fn the_samples_are_previews_but_not_in_the_default_catalog() {
    let names = |r: agent::Registry| -> Vec<&str> { r.entries.iter().map(|e| e.name).collect() };
    let previews = names(registry::agent_registry_with_previews());
    assert!(previews.contains(&"dodge"), "{previews:?}");
    assert!(previews.contains(&"platformer"), "{previews:?}");
    assert!(!names(registry::agent_registry()).contains(&"dodge"));
}

#[test]
fn each_sample_runs_from_its_default_config_and_its_replay_verifies() {
    for game in ["dodge", "platformer"] {
        let record = std::env::temp_dir().join(format!(
            "linterna-sample-{game}-{}.json",
            std::process::id()
        ));
        let output = registry::run_command(
            game,
            GameCommand::Run {
                common: Common::default(),
                ticks: 120,
                record: Some(record.clone()),
            },
        )
        .unwrap()
        .unwrap();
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
