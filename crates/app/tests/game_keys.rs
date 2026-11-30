use app::game_keys::{GameKeys, axis_from_keys};
use game::buttons;
use winit::keyboard::KeyCode;

#[test]
fn opposite_or_no_keys_give_zero() {
    assert_eq!(axis_from_keys(true, true), 0);
    assert_eq!(axis_from_keys(false, false), 0);
    assert_eq!(axis_from_keys(true, false), -1);
    assert_eq!(axis_from_keys(false, true), 1);
}

#[test]
fn each_player_has_their_own_keys() {
    let mut k = GameKeys::default();
    assert!(k.press(KeyCode::KeyW, true));
    assert!(k.press(KeyCode::ArrowDown, true));
    let i = k.inputs();
    assert_eq!((i.players[0].axis[1], i.players[1].axis[1]), (1, -1));
    assert_eq!((i.players[0].axis[0], i.players[1].axis[0]), (0, 0));
    assert!(k.press(KeyCode::Space, true));
    assert!(k.press(KeyCode::Enter, true));
    let i = k.inputs();
    assert_eq!(i.players[0].buttons, buttons::START);
    assert_eq!(i.players[1].buttons, buttons::START);
    assert!(!k.press(KeyCode::KeyQ, true));
}

#[test]
fn opposite_keys_held_together_cancel_for_that_player_only() {
    let mut k = GameKeys::default();
    k.press(KeyCode::KeyW, true);
    k.press(KeyCode::KeyS, true);
    k.press(KeyCode::ArrowUp, true);
    let i = k.inputs();
    assert_eq!((i.players[0].axis[1], i.players[1].axis[1]), (0, 1));
    k.press(KeyCode::KeyS, false);
    assert_eq!(k.inputs().players[0].axis[1], 1);
}

#[test]
fn losing_focus_clears_every_held_key() {
    let mut k = GameKeys::default();
    for code in [
        KeyCode::KeyW,
        KeyCode::ArrowUp,
        KeyCode::Space,
        KeyCode::Enter,
    ] {
        k.press(code, true);
    }
    k.clear();
    assert_eq!(k, GameKeys::default());
    assert_eq!(k.inputs(), game::Inputs::default());
}
