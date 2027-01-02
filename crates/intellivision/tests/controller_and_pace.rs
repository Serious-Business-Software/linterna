//! Controller bit decoding, 16-way Disc and keypad mapping, and 60 Hz NTSC tick pacing.

use game::buttons;
use intellivision::controller::{ActionButtons, Controller, ControllerPad, DiscDir, KeypadKey};
use intellivision::pace::Pace;
use intellivision::pad::IntellivisionPad;

#[test]
fn typed_intellivision_pad_round_trips_sixteen_disc_angles_three_side_actions_and_twelve_keypad_keys()
 {
    let keys = [
        None,
        Some(KeypadKey::Digit(0)),
        Some(KeypadKey::Digit(1)),
        Some(KeypadKey::Digit(2)),
        Some(KeypadKey::Digit(3)),
        Some(KeypadKey::Digit(4)),
        Some(KeypadKey::Digit(5)),
        Some(KeypadKey::Digit(6)),
        Some(KeypadKey::Digit(7)),
        Some(KeypadKey::Digit(8)),
        Some(KeypadKey::Digit(9)),
        Some(KeypadKey::Clear),
        Some(KeypadKey::Enter),
    ];
    for dir_idx in 0..16u8 {
        for &kp in &keys {
            let pad = IntellivisionPad {
                disc_dir: Some(dir_idx),
                disc: intellivision::pad::disc_from_index(dir_idx),
                top_action: (dir_idx & 1) != 0,
                left_action: (dir_idx & 2) != 0,
                right_action: (dir_idx & 4) != 0,
                keypad: kp,
            };
            let mut inputs = game::Inputs::default();
            pad.write_into(&mut inputs, 1);
            let clamped = inputs.clamped();
            let decoded = IntellivisionPad::of(&clamped, 1);
            assert_eq!(decoded, pad);
        }
    }
}

#[test]
fn idle_controller_port_is_all_ones_active_low() {
    let idle = Controller::default();
    assert_eq!(idle.encode_port(), 0xFF);
    assert_eq!(Controller::decode_port(0xFF), idle);
}

#[test]
fn all_sixteen_disc_directions_round_trip_with_side_action_buttons() {
    let all_dirs = [
        (DiscDir::N, [0, 1]),
        (DiscDir::NNE, [1, 1]),
        (DiscDir::NE, [1, 1]),
        (DiscDir::ENE, [1, 1]),
        (DiscDir::E, [1, 0]),
        (DiscDir::ESE, [1, -1]),
        (DiscDir::SE, [1, -1]),
        (DiscDir::SSE, [1, -1]),
        (DiscDir::S, [0, -1]),
        (DiscDir::SSW, [-1, -1]),
        (DiscDir::SW, [-1, -1]),
        (DiscDir::WSW, [-1, -1]),
        (DiscDir::W, [-1, 0]),
        (DiscDir::WNW, [-1, 1]),
        (DiscDir::NW, [-1, 1]),
        (DiscDir::NNW, [-1, 1]),
    ];

    for (dir, expected_axis) in all_dirs {
        let plain = Controller {
            disc: Some(dir),
            actions: 0,
            keypad: None,
        };
        let port = plain.encode_port();
        assert_ne!(port, 0xFF);
        let decoded = Controller::decode_port(port);
        assert_eq!(decoded.disc, Some(dir));
        assert_eq!(decoded.actions, 0);
        assert_eq!(decoded.keypad, None);
        assert_eq!(dir.axis(), expected_axis);

        for action in [
            ActionButtons::TOP,
            ActionButtons::BOTTOM_LEFT,
            ActionButtons::BOTTOM_RIGHT,
        ] {
            let combined = Controller {
                disc: Some(dir),
                actions: action,
                keypad: None,
            };
            let decoded_combo = Controller::decode_port(combined.encode_port());
            assert_eq!(decoded_combo.disc, Some(dir));
            assert_eq!(decoded_combo.actions, action);
            assert_eq!(decoded_combo.keypad, None);
        }
    }
}

#[test]
fn twelve_keypad_keys_round_trip_through_active_low_port() {
    let keys = [
        KeypadKey::Digit(0),
        KeypadKey::Digit(1),
        KeypadKey::Digit(2),
        KeypadKey::Digit(3),
        KeypadKey::Digit(4),
        KeypadKey::Digit(5),
        KeypadKey::Digit(6),
        KeypadKey::Digit(7),
        KeypadKey::Digit(8),
        KeypadKey::Digit(9),
        KeypadKey::Clear,
        KeypadKey::Enter,
    ];
    for key in keys {
        let ctrl = Controller {
            disc: None,
            actions: 0,
            keypad: Some(key),
        };
        let decoded = Controller::decode_port(ctrl.encode_port());
        assert_eq!(decoded.keypad, Some(key));
        assert_eq!(decoded.disc, None);
        assert_eq!(decoded.actions, 0);
    }
}

#[test]
fn controller_pad_maps_two_players_and_latches_short_presses() {
    let mut pad = ControllerPad::default();
    let p1 = Controller {
        disc: Some(DiscDir::NE),
        actions: ActionButtons::TOP,
        keypad: None,
    };
    let p2 = Controller {
        disc: Some(DiscDir::W),
        actions: ActionButtons::BOTTOM_LEFT,
        keypad: None,
    };
    pad.sample([p1, p2]);
    // Even if released on the next VBlank before a 30 Hz tick consumes it, the press is latched.
    pad.sample([
        Controller::default(),
        Controller {
            disc: None,
            actions: 0,
            keypad: Some(KeypadKey::Enter),
        },
    ]);

    let inputs = pad.take();
    assert_eq!(inputs.players[0].axis, [1, 1]);
    assert_ne!(inputs.players[0].buttons & buttons::ACTION, 0);
    assert_eq!(inputs.players[1].axis, [-1, 0]);
    assert_ne!(inputs.players[1].buttons & buttons::SECONDARY, 0);
    assert_ne!(inputs.players[1].buttons & buttons::START, 0);

    // Player 1 released everything before the second sample; Player 2 released SECONDARY but still holds Enter (START + keypad).
    let held_only = pad.take();
    assert_eq!(held_only.players[0].buttons, 0);
    assert_ne!(held_only.players[1].buttons & buttons::START, 0);
    assert_eq!(
        IntellivisionPad::of(&held_only, 1).keypad,
        Some(KeypadKey::Enter)
    );

    pad.sample([Controller::default(), Controller::default()]);
    let cleared = pad.take();
    assert_eq!(cleared.players[0].buttons, 0);
    assert_eq!(cleared.players[1].buttons, 0);
}

#[test]
fn ntsc_pace_accepts_divisors_of_sixty_and_rejects_non_divisors() {
    for valid in [60, 30, 20, 15, 12, 10] {
        let mut pace = Pace::new(valid).expect("divisor of 60 Hz should be supported");
        assert_eq!(pace.refresh_rate(), 60);
        let stride = 60 / valid;
        let mut total = 0;
        for _ in 0..60 {
            total += pace.step_vblank();
        }
        assert_eq!(total, valid);
        assert_eq!(stride * valid, 60);
    }
    assert!(Pace::new(0).is_none());
    assert!(Pace::new(45).is_none());
    assert!(Pace::new(50).is_none());
}
