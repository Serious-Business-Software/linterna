//! Wickwood can be played in the browser with its sounds and music, on the same simulation as the desktop build.

use app::game_cmd::{Common, GameCommand};
use app::registry;

#[test]
fn wickwood_is_a_web_game_that_a_person_plays_with_sound() {
    assert!(web::GAMES.contains(&"wickwood"));
    assert!(web::attended(&[]));
    let player = web::game_audio_player("wickwood", audio::NullBackend::recording())
        .expect("wickwood has sounds")
        .unwrap();
    assert!(player.backend().recorded().is_empty());
    assert!(web::game_audio_player("pong", audio::NullBackend::recording()).is_some());
    assert!(web::game_audio_player("lantern", audio::NullBackend::recording()).is_none());
}

#[test]
fn wickwood_restarts_only_with_valid_overrides() {
    let sets = vec!["/skip_title=true".to_string(), "/start_level=5".to_string()];
    assert_eq!(web::restart_overrides("wickwood", &sets), Ok(()));
    let bad = web::restart_overrides("wickwood", &["/start_level=9".to_string()]).unwrap_err();
    assert!(bad.contains("start_level"), "{bad}");
}

#[test]
fn a_desktop_wickwood_replay_verifies_in_the_web_build() {
    let record =
        std::env::temp_dir().join(format!("linterna-web-wickwood-{}.json", std::process::id()));
    let output = registry::run_command(
        "wickwood",
        GameCommand::Run {
            common: Common::default(),
            ticks: 300,
            record: Some(record.clone()),
        },
    )
    .unwrap()
    .unwrap();
    let text = std::fs::read_to_string(&record).unwrap();
    std::fs::remove_file(&record).unwrap();
    let hash = web::verify_game_replay("wickwood", &text).unwrap();
    assert_eq!(serde_json::Value::String(hash), output["hash"]);
}
