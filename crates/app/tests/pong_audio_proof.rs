//! Proof that Pong events drive panned paddle_hit and score sounds live and from replay without changing Pong's hash.

use app::game_cmd::{Common, load_config};
use app::registry::pong_audio_player;
use audio::{Bus, NullBackend};
use game::Inputs;
use game::replay::load_game_replay;
use game::session::Session;
use pong::Pong;

#[test]
fn pong_events_drive_panned_paddle_and_score_sounds_without_changing_hash() {
    let common = Common {
        config: None,
        sets: vec!["/p1=\"bot\"".into(), "/p2=\"bot\"".into()],
        seed: 1,
    };
    let cfg = load_config::<Pong>(include_str!("../../pong/pong.json"), &common).unwrap();
    let mut session = Session::<Pong>::from_json(cfg, common.seed, 600).unwrap();
    let mut player = pong_audio_player(NullBackend::recording()).unwrap();

    for _ in 0..3600 {
        session.step(&Inputs::default());
        player.handle_events(session.events(), 0.0, 16.0);
    }

    assert_eq!(session.hash().to_hex(), "125a5681757a3348");
    let rec = player.backend().recorded();
    assert!(
        rec.iter()
            .any(|c| c.sound == "paddle_hit" && c.bus == Bus::Sfx && c.pan < -0.5),
        "expected left-panned paddle_hit in {rec:?}"
    );
    assert!(
        rec.iter()
            .any(|c| c.sound == "paddle_hit" && c.bus == Bus::Sfx && c.pan > 0.5),
        "expected right-panned paddle_hit in {rec:?}"
    );
    assert!(
        rec.iter().any(|c| c.sound == "score" && c.bus == Bus::Sfx),
        "expected score sound in {rec:?}"
    );
}

#[test]
fn replaying_a_pong_replay_reproduces_identical_audio() {
    let common = Common {
        config: None,
        sets: vec!["/p1=\"bot\"".into(), "/p2=\"bot\"".into()],
        seed: 1,
    };
    let cfg = load_config::<Pong>(include_str!("../../pong/pong.json"), &common).unwrap();
    let mut session = Session::<Pong>::from_json(cfg, common.seed, 600).unwrap();
    let mut live_player = pong_audio_player(NullBackend::recording()).unwrap();

    for _ in 0..3600 {
        session.step(&Inputs::default());
        live_player.handle_events(session.events(), 0.0, 16.0);
    }

    let json = serde_json::to_string(&session.record()).unwrap();
    let replay = load_game_replay(&json).unwrap();
    let mut replay_player = pong_audio_player(NullBackend::recording()).unwrap();
    for tick_events in &replay.events {
        replay_player.handle_event_records(tick_events, 0.0, 16.0);
    }

    assert_eq!(
        replay_player.backend().recorded(),
        live_player.backend().recorded()
    );
}
