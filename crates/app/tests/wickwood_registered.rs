//! Wickwood is an agent preview with its sounds: its default config loads, runs, records and verifies, and a level
//! can be picked for captures.

use app::game_cmd::{Common, GameCommand};
use app::registry;
use game::replay::load_game_replay;

#[test]
fn wickwood_is_a_preview_but_not_in_the_default_catalog() {
    let names = |r: agent::Registry| -> Vec<&str> { r.entries.iter().map(|e| e.name).collect() };
    assert!(names(registry::agent_registry_with_previews()).contains(&"wickwood"));
    assert!(!names(registry::agent_registry()).contains(&"wickwood"));
}

#[test]
fn wickwood_runs_from_its_default_config_and_its_replay_verifies() {
    let record =
        std::env::temp_dir().join(format!("linterna-wickwood-{}.json", std::process::id()));
    let output = registry::run_command(
        "wickwood",
        GameCommand::Run {
            common: Common::default(),
            ticks: 400,
            record: Some(record.clone()),
        },
    )
    .unwrap()
    .unwrap();
    assert_eq!(output["tick"], 400);
    let text = std::fs::read_to_string(&record).unwrap();
    std::fs::remove_file(&record).unwrap();
    let replay = load_game_replay(&text).unwrap();
    assert_eq!(
        registry::verify_replay(&replay).unwrap(),
        serde_json::json!({"ok": true})
    );
}

#[test]
fn wickwood_has_sounds_and_can_start_in_any_level() {
    let player = registry::wickwood_audio_player(audio::NullBackend::recording()).unwrap();
    assert!(player.backend().recorded().is_empty());
    let common = Common {
        sets: vec!["/skip_title=true".into(), "/start_level=5".into()],
        ..Common::default()
    };
    let output = registry::run_command("wickwood", GameCommand::State { common, tick: 10 })
        .unwrap()
        .unwrap();
    assert_eq!(output["level_index"], 5);
    assert_eq!(output["mode"], "Play");
}
