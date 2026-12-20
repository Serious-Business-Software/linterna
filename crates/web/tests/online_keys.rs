//! OP-9c: in the browser's online loop either player's keys drive the one slot this member owns (rule 11), player
//! 1's winning when both are held, and nothing is sent before the match gives this member a slot.

use runtime::game_keys::GameKeys;
use web::online::online_inputs;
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
}

#[test]
fn no_slot_no_inputs() {
    let mut keys = GameKeys::default();
    keys.press(KeyCode::KeyW, true);
    assert!(online_inputs(&keys, 0).is_empty());
}
