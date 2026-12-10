//! Juice lab is a web game: a person plays it, its config overrides are checked before a restart, and the browser
//! build's default config is the one the desktop starts from, every effect off.

use samples::juice::{Effects, JuiceLab};

#[test]
fn juice_is_a_web_game_that_a_person_plays() {
    assert!(web::GAMES.contains(&"juice"));
    assert!(web::attended(&[]));
    assert!(web::game_audio_player("juice", audio::NullBackend::recording()).is_none());
}

#[test]
fn juice_restarts_only_with_valid_overrides() {
    let sets = vec!["/crt=true".to_string(), "/bloom=true".to_string()];
    assert_eq!(web::restart_overrides("juice", &sets), Ok(()));
    let bad = web::restart_overrides("juice", &["/crt=3".to_string()]).unwrap_err();
    assert!(bad.contains("crt"), "{bad}");
}

#[test]
fn the_web_default_config_has_every_effect_off() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../samples/juice.json"
    ))
    .unwrap();
    let effects: Effects = serde_json::from_str(&text).unwrap();
    assert_eq!(effects, Effects::default());
    assert_eq!(<JuiceLab as game::Game>::NAME, "juice");
}
