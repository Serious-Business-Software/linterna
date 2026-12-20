//! OP-8a: the online window's pure parts: either player's keys drive the one slot this member owns (rule 11), and
//! the title carries the code while waiting.

use app::online_window::{online_inputs, online_title};
use netplay::online::OnlinePhase;
use netplay::{NetStatus, PeerId, PeerLinkStatus, Role};
use runtime::game_keys::GameKeys;
use winit::keyboard::KeyCode;

#[test]
fn either_players_keys_drive_the_owned_slot() {
    let mut keys = GameKeys::default();
    assert!(keys.press(KeyCode::ArrowUp, true));
    let host = online_inputs(&keys, 0b01);
    assert_eq!(host.len(), 1);
    assert_eq!(host[0].player.axis, [0, 1]);
    let guest = online_inputs(&keys, 0b10);
    assert_eq!(guest.len(), 1);
    assert_eq!(guest[0].player.axis, [0, 1]);
    keys.press(KeyCode::ArrowUp, false);
    keys.press(KeyCode::KeyS, true);
    assert_eq!(online_inputs(&keys, 0b10)[0].player.axis, [0, -1]);
    keys.press(KeyCode::ArrowUp, true);
    assert_eq!(
        online_inputs(&keys, 0b10)[0].player.axis,
        [0, -1],
        "player 1's keys win when both are held"
    );
    assert!(
        online_inputs(&keys, 0).is_empty(),
        "no slot before the match"
    );
}

#[test]
fn the_title_shows_the_code_then_the_match() {
    let waiting = OnlinePhase::Waiting {
        code: "K7MQ2X".into(),
    };
    let title = online_title("pong", &waiting, None, None);
    assert!(title.contains("K7M-Q2X"), "{title}");
    let mut status = NetStatus {
        input_delay: Some(3),
        ..NetStatus::default()
    };
    status.links.insert(
        PeerId(2),
        PeerLinkStatus {
            peer: PeerId(2),
            role: Role::Player,
            connected: true,
            rtt_ms: Some(42),
            advantage: 0,
            last_tick_heard: None,
            acked_tick: None,
            waiting: false,
            dropped: false,
            silent: false,
            hostile_dropped: 0,
        },
    );
    let playing = online_title("pong", &OnlinePhase::Playing, Some(120), Some(&status));
    assert!(playing.contains("tick 120"), "{playing}");
    assert!(playing.contains("42 ms"), "{playing}");
    assert!(playing.contains("delay 3"), "{playing}");
    let ended = online_title("pong", &OnlinePhase::Ended("left".into()), None, None);
    assert!(ended.contains("ended (left)"), "{ended}");
    assert!(online_title("pong", &OnlinePhase::Connecting, None, None).contains("connecting"));
}
