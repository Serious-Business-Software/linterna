//! Teatime is a web game: it plays with its sounds, its config overrides are checked before a restart, and the
//! browser starts from the same config as the desktop.

use teatime::{Teatime, TeatimeConfig};

#[test]
fn teatime_is_a_web_game_with_sound() {
    assert!(web::GAMES.contains(&"teatime"));
    assert!(web::attended(&[]));
    let player = web::game_audio_player("teatime", audio::NullBackend::recording())
        .expect("Teatime has sounds")
        .expect("they decode");
    assert!(
        player.backend().recorded().is_empty(),
        "nothing plays until the scene asks"
    );
}

#[test]
fn teatime_restarts_only_with_valid_overrides() {
    let sets = vec!["/chars_per_second=60".to_string()];
    assert_eq!(web::restart_overrides("teatime", &sets), Ok(()));
    let bad = web::restart_overrides("teatime", &["/walk_speed=0".to_string()]).unwrap_err();
    assert!(bad.contains("walk_speed"), "{bad}");
}

#[test]
fn the_web_default_config_is_the_desktop_one() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../teatime/teatime.json"
    ))
    .unwrap();
    let config: TeatimeConfig = serde_json::from_str(&text).unwrap();
    assert_eq!(config, TeatimeConfig::default());
    assert_eq!(<Teatime as game::Game>::NAME, "teatime");
}
