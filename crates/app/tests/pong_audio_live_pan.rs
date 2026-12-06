//! Proof that Pong pans paddle-0 hits left and paddle-1 hits right when fed the live camera listener.

use app::game_cmd::{Common, load_config};
use app::game_runner::listener_x;
use app::registry::pong_audio_player;
use audio::{Bus, NullBackend};
use game::session::Session;
use game::{Game, Inputs};
use pong::Pong;
use render::draw_list::camera_for_view;

#[test]
fn pong_live_camera_listener_pans_paddle_hits_to_both_sides() {
    let common = Common {
        config: None,
        sets: vec!["/p1=\"bot\"".into(), "/p2=\"bot\"".into()],
        seed: 1,
    };
    let cfg = load_config::<Pong>(include_str!("../../pong/pong.json"), &common).unwrap();
    let mut session = Session::<Pong>::from_json(cfg, common.seed, 600).unwrap();
    let mut player = pong_audio_player(NullBackend::recording()).unwrap();

    let initial_cam = camera_for_view(&Pong::view(session.state()), 16.0 / 9.0);
    assert!((listener_x(&initial_cam) - 512.0).abs() < 1e-4);
    assert!((initial_cam.half_extent_units[0] - 16.0).abs() < 1e-4);

    let mut paddle0_pans = Vec::new();
    let mut paddle1_pans = Vec::new();
    for _ in 0..3600 {
        let camera = camera_for_view(&Pong::view(session.state()), 16.0 / 9.0);
        session.step(&Inputs::default());
        let before = player.backend().recorded().len();
        player.handle_events(
            session.events(),
            listener_x(&camera),
            camera.half_extent_units[0],
        );
        for (ev, cmd) in session
            .events()
            .iter()
            .filter(|e| e.kind == "paddle_hit")
            .zip(
                player.backend().recorded()[before..]
                    .iter()
                    .filter(|c| c.sound == "paddle_hit"),
            )
        {
            if ev.id == 0 {
                paddle0_pans.push(cmd.pan);
            } else if ev.id == 1 {
                paddle1_pans.push(cmd.pan);
            }
        }
    }

    assert_eq!(session.hash().to_hex(), "125a5681757a3348");
    assert!(
        !paddle0_pans.is_empty(),
        "expected at least one paddle-0 hit"
    );
    assert!(
        !paddle1_pans.is_empty(),
        "expected at least one paddle-1 hit"
    );
    assert!(
        paddle0_pans.iter().all(|&p| p < -0.5),
        "expected all paddle-0 hits below -0.5, got {paddle0_pans:?}"
    );
    assert!(
        paddle1_pans.iter().all(|&p| p > 0.5),
        "expected all paddle-1 hits above 0.5, got {paddle1_pans:?}"
    );

    let rec = player.backend().recorded();
    assert!(
        rec.iter()
            .any(|c| c.sound == "score" && c.bus == Bus::Sfx && c.pan < -0.5),
        "expected left-panned score in {rec:?}"
    );

    // Also verify both score sides pan symmetrically around the live camera listener.
    player.backend_mut().clear_recorded();
    player.handle_events(
        &[
            game::Event {
                kind: "score",
                id: 0,
                value: 1,
            },
            game::Event {
                kind: "score",
                id: 1,
                value: 1,
            },
        ],
        listener_x(&initial_cam),
        initial_cam.half_extent_units[0],
    );
    let score_rec = player.backend().recorded();
    assert_eq!(score_rec.len(), 2);
    assert!(score_rec[0].pan > 0.5, "{:?}", score_rec[0]);
    assert!(score_rec[1].pan < -0.5, "{:?}", score_rec[1]);
}
