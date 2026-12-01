use app::game_keys::GameKeys;
use game::buttons;
use winit::keyboard::KeyCode;

#[test]
fn a_and_d_and_left_and_right_set_the_horizontal_axis() {
    let mut k = GameKeys::default();
    assert!(k.press(KeyCode::KeyA, true));
    assert!(k.press(KeyCode::ArrowRight, true));
    let i = k.inputs();
    assert_eq!((i.players[0].axis, i.players[1].axis), ([-1, 0], [1, 0]));
    k.press(KeyCode::KeyD, true);
    k.press(KeyCode::ArrowLeft, true);
    let i = k.inputs();
    assert_eq!((i.players[0].axis[0], i.players[1].axis[0]), (0, 0));
}

#[test]
fn either_shift_holds_the_action_button_for_player_1() {
    for code in [KeyCode::ShiftLeft, KeyCode::ShiftRight] {
        let mut k = GameKeys::default();
        assert!(k.press(code, true));
        assert_eq!(k.inputs().players[0].buttons, buttons::ACTION);
        assert_eq!(k.inputs().players[1].buttons, 0);
        k.press(KeyCode::Space, true);
        assert_eq!(
            k.inputs().players[0].buttons,
            buttons::ACTION | buttons::START
        );
        k.clear();
        assert_eq!(k, GameKeys::default());
    }
}
