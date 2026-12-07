//! Garland is an agent preview with its sounds: its default config loads, runs, records and verifies, and the bot
//! can play a chosen level for captures.

use app::game_cmd::{Common, GameCommand};
use app::registry;
use game::replay::load_game_replay;

#[test]
fn garland_is_a_preview_but_not_in_the_default_catalog() {
    let names = |r: agent::Registry| -> Vec<&str> { r.entries.iter().map(|e| e.name).collect() };
    assert!(names(registry::agent_registry_with_previews()).contains(&"garland"));
    assert!(!names(registry::agent_registry()).contains(&"garland"));
}

#[test]
fn garland_runs_from_its_default_config_and_its_replay_verifies() {
    let record = std::env::temp_dir().join(format!("linterna-garland-{}.json", std::process::id()));
    let output = registry::run_command(
        "garland",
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
fn garland_has_sounds_and_the_bot_can_play_any_level() {
    registry::garland_audio_player(audio::NullBackend::recording()).unwrap();
    let sets = ["/skip_title=true", "/start_level=12", "/autoplay=true"];
    let common = Common {
        sets: sets.iter().map(|s| s.to_string()).collect(),
        ..Common::default()
    };
    let output = registry::run_command("garland", GameCommand::State { common, tick: 200 })
        .unwrap()
        .unwrap();
    assert_eq!(output["level"]["number"], 12);
    assert_eq!(output["mode"], "Play");
    assert!(output["moves_left"].as_u64().unwrap() < output["level"]["moves"].as_u64().unwrap());
}
