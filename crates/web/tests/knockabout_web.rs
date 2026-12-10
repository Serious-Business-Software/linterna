//! Knockabout is a web game: a person plays it with its sounds, its config overrides are checked before a restart,
//! and the browser build starts from the same config as the desktop, with hit stop, shake, sparks and slow motion on.

use samples::brawl::{DEFAULT, Knockabout};
use samples::juice::Effects;

#[test]
fn knockabout_is_a_web_game_with_sound() {
    assert!(web::GAMES.contains(&"knockabout"));
    assert!(web::attended(&[]));
    let player = web::game_audio_player("knockabout", audio::NullBackend::recording())
        .expect("Knockabout has sounds")
        .expect("they decode");
    assert!(player.is_streamed("music_title"));
    assert!(
        player.backend().recorded().is_empty(),
        "nothing plays until the game asks"
    );
}

#[test]
fn knockabout_restarts_only_with_valid_overrides() {
    let sets = vec!["/crt=true".to_string(), "/slow_motion=false".to_string()];
    assert_eq!(web::restart_overrides("knockabout", &sets), Ok(()));
    let bad = web::restart_overrides("knockabout", &["/bloom=3".to_string()]).unwrap_err();
    assert!(bad.contains("bloom"), "{bad}");
}

#[test]
fn the_web_default_config_is_the_desktop_one() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../samples/knockabout.json"
    ))
    .unwrap();
    let effects: Effects = serde_json::from_str(&text).unwrap();
    assert_eq!(effects, DEFAULT);
    assert_eq!(<Knockabout as game::Game>::NAME, "knockabout");
}
