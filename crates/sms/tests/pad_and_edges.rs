//! Authentic Sega Master System 2-player control pads (`0xDC` / `0xDD`) and console Pause (`NMI`) / Reset input tests.

use game::{Inputs, StateHasher, buttons};
use sms::{
    ConsoleButtons, PORT_DC_IDLE, PORT_DD_IDLE, Pad, SmsPad, SmsPadEdges, decode_ports,
    encode_ports,
};

#[test]
fn two_player_pads_and_console_buttons_round_trip_through_engine_inputs() {
    let p1 = SmsPad {
        up: true,
        down: false,
        left: true,
        right: false,
        button_1: true,
        button_2: false,
        pause: true,
        reset: false,
    };
    let p2 = SmsPad {
        up: false,
        down: true,
        left: false,
        right: true,
        button_1: false,
        button_2: true,
        pause: false,
        reset: false,
    };

    let mut inputs = Inputs::default();
    p1.write_into(0, &mut inputs);
    p2.write_into(1, &mut inputs);

    assert_eq!(inputs.players[0].axis, [-1, 1]);
    assert_eq!(inputs.players[0].buttons, buttons::ACTION | buttons::START);
    assert_eq!(inputs.players[1].axis, [1, -1]);
    assert_eq!(inputs.players[1].buttons, buttons::SECONDARY);

    assert_eq!(SmsPad::from_inputs(&inputs, 0), p1);
    assert_eq!(SmsPad::of(&inputs, 0), p1);
    assert_eq!(SmsPad::from_inputs(&inputs, 1), p2);
    assert_eq!(SmsPad::of(&inputs, 1), p2);

    let console = ConsoleButtons::from_inputs(&inputs);
    assert_eq!(
        console,
        ConsoleButtons {
            pause: true,
            reset: false,
        }
    );
}

#[test]
fn hardware_ports_dc_dd_and_nmi_follow_active_low_sega_master_system_layout() {
    assert_eq!(
        encode_ports(
            SmsPad::default(),
            SmsPad::default(),
            ConsoleButtons::default()
        ),
        (PORT_DC_IDLE, PORT_DD_IDLE, false)
    );
    assert_eq!(PORT_DC_IDLE, 0xFF);
    assert_eq!(PORT_DD_IDLE, 0xFF);

    let p1 = SmsPad {
        up: true,
        down: false,
        left: false,
        right: true,
        button_1: true,
        button_2: true,
        pause: false,
        reset: false,
    };
    let p2 = SmsPad {
        up: true,
        down: false,
        left: true,
        right: false,
        button_1: false,
        button_2: true,
        pause: false,
        reset: false,
    };
    let console = ConsoleButtons {
        pause: true,
        reset: true,
    };

    let (dc, dd, nmi) = encode_ports(p1, p2, console);
    // Port 0xDC: bit 0 (P1 Up), bit 3 (P1 Right), bit 4 (P1 Btn1), bit 5 (P1 Btn2), bit 6 (P2 Up) active low (0).
    assert_eq!(dc, !(0x01 | 0x08 | 0x10 | 0x20 | 0x40));
    // Port 0xDD: bit 0 (P2 Left), bit 3 (P2 Btn2), bit 4 (Console Reset) active low (0).
    assert_eq!(dd, !(0x01 | 0x08 | 0x10));
    assert!(nmi);

    let (dec_p1, dec_p2, dec_console) = decode_ports(dc, dd, nmi);
    assert_eq!(dec_p2, p2);
    assert_eq!(dec_console, console);
    assert!(dec_p1.up && dec_p1.right && dec_p1.button_1 && dec_p1.button_2);
    assert!(dec_p1.pause && dec_p1.reset);
}

#[test]
fn sms_pad_edges_and_hardware_latch_preserve_single_frame_taps_and_nmi_pulses() {
    let mut pad = Pad::default();
    // Frame 1 (between game ticks on a 30 Hz game): tap P1 Button 1 and fire Pause NMI, then release on frame 2.
    pad.read_ports(!0x10, 0xFF, true);
    pad.read_ports(0xFF, 0xFF, false);

    let first_tick = pad.take();
    let p1 = SmsPad::of(&first_tick, 0);
    assert!(
        p1.button_1,
        "short button_1 tap between ticks must be latched"
    );
    assert!(
        p1.pause,
        "Pause NMI pulse must be delivered to the next tick"
    );

    let second_tick = pad.take();
    let p1_after = SmsPad::of(&second_tick, 0);
    assert!(!p1_after.button_1);
    assert!(!p1_after.pause);

    let mut edges = SmsPadEdges::default();
    edges.update(&first_tick);
    assert!(edges.pressed(0).button_1);
    assert!(edges.pressed(0).pause);
    assert!(edges.held(0).button_1);

    edges.update(&second_tick);
    assert!(!edges.pressed(0).button_1);
    assert!(edges.released(0).button_1);
    assert!(edges.released(0).pause);

    let mut h1 = StateHasher::new();
    let mut h2 = StateHasher::new();
    edges.hash_into(&mut h1);
    edges.hash_into(&mut h2);
    assert_eq!(h1.finish(), h2.finish());
}
