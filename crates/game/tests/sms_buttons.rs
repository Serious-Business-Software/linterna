//! Sega Master System controller button aliases map onto the recorded `PlayerInput::buttons` bitset.

use game::{ButtonEdges, Inputs, PlayerInput, buttons};

#[test]
fn master_system_button_constants_match_recorded_player_buttons() {
    assert_eq!(buttons::SMS_BUTTON_1, buttons::ACTION);
    assert_eq!(buttons::SMS_BUTTON_2, buttons::SECONDARY);
    assert_eq!(buttons::SMS_PAUSE, buttons::START);
    assert_eq!(buttons::SMS_RESET, buttons::BACK);

    let mut edges = ButtonEdges::default();
    let mut inputs = Inputs::default();
    inputs.players[0] = PlayerInput {
        axis: [1, -1],
        buttons: buttons::SMS_BUTTON_1 | buttons::SMS_PAUSE,
    };
    inputs.players[1] = PlayerInput {
        axis: [-1, 1],
        buttons: buttons::SMS_BUTTON_2,
    };
    edges.update(&inputs);

    assert!(edges.pressed(0, buttons::SMS_BUTTON_1));
    assert!(edges.pressed(0, buttons::SMS_PAUSE));
    assert!(!edges.pressed(0, buttons::SMS_BUTTON_2));
    assert!(edges.pressed(1, buttons::SMS_BUTTON_2));
}
