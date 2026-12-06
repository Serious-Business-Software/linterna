//! Pong owns its sounds. This lives with the app's tests because `pong::sounds` is behind Pong's `audio` feature,
//! which the app always enables.

use audio::{Bus, NullBackend};
use game::Inputs;
use game::replay::EventRecord;
use game::session::Session;
use pong::Pong;
use runtime::config::{Common, load_config};

#[test]
fn pongs_own_player_loads_paddle_hit_score_and_win() {
    let common = Common {
        sets: vec!["/p1=\"bot\"".into(), "/p2=\"bot\"".into()],
        ..Common::default()
    };
    let cfg = load_config::<Pong>(include_str!("../../pong/pong.json"), &common).unwrap();
    let mut session = Session::<Pong>::from_json(cfg, common.seed, 600).unwrap();
    let mut player = pong::sounds::audio_player(NullBackend::recording()).unwrap();
    for _ in 0..3600 {
        session.step(&Inputs::default());
        player.handle_events(session.events(), 0.0, 16.0);
    }
    let rec = player.backend().recorded();
    for name in ["paddle_hit", "score"] {
        assert!(
            rec.iter().any(|c| c.sound == name && c.bus == Bus::Sfx),
            "expected {name} in {rec:?}"
        );
    }
}

#[test]
fn every_pong_sound_is_loaded() {
    let mut player = pong::sounds::audio_player(NullBackend::recording()).unwrap();
    let names = ["paddle_hit", "score", "win"];
    let events: Vec<EventRecord> = names
        .iter()
        .map(|&kind| EventRecord {
            kind: kind.into(),
            id: 9,
            value: 0,
        })
        .collect();
    player.handle_event_records(&events, 0.0, 16.0);
    let played: Vec<&str> = player
        .backend()
        .recorded()
        .iter()
        .map(|c| c.sound.as_str())
        .collect();
    assert_eq!(played, names);
}
