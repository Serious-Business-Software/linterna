//! TDD tests for 12-button SNES `$4218/$4219` joypad mapping and 60 Hz NTSC frame pacing.

use game::{Inputs, buttons};
use snes::device::{Joypad, keys, snes_buttons};
use snes::pace::Pace;
use snes::pad::{Pad, SnesPad};

#[test]
fn hardware_joypad_bits_match_snes_auto_joypad_register_layout() {
    // Real SNES $4218 (low byte) and $4219 (high byte) layout:
    // Bit 15: B, 14: Y, 13: Select, 12: Start, 11: Up, 10: Down, 9: Left, 8: Right
    // Bit 7: A, 6: X, 5: L, 4: R, Bits 3..0: controller signature (0).
    assert_eq!(keys::B, 0x8000);
    assert_eq!(keys::Y, 0x4000);
    assert_eq!(keys::SELECT, 0x2000);
    assert_eq!(keys::START, 0x1000);
    assert_eq!(keys::UP, 0x0800);
    assert_eq!(keys::DOWN, 0x0400);
    assert_eq!(keys::LEFT, 0x0200);
    assert_eq!(keys::RIGHT, 0x0100);
    assert_eq!(keys::A, 0x0080);
    assert_eq!(keys::X, 0x0040);
    assert_eq!(keys::L, 0x0020);
    assert_eq!(keys::R, 0x0010);
}

#[test]
fn pad_maps_twelve_buttons_and_dpad_for_two_players_and_latches_short_presses() {
    let mut pad = Pad::default();
    // Refresh 1: Player 1 taps A (released before tick) and holds Right + Up;
    // Player 2 holds Left + Down + B + Start + R.
    pad.read([
        Joypad {
            held: keys::RIGHT | keys::UP,
            pressed: keys::A,
        },
        Joypad {
            held: keys::LEFT | keys::DOWN | keys::B | keys::START | keys::R,
            pressed: 0,
        },
    ]);
    // Refresh 2 before tick: Player 1 also taps X, Y, Select, L.
    pad.read([
        Joypad {
            held: keys::RIGHT,
            pressed: keys::X | keys::Y | keys::SELECT | keys::L,
        },
        Joypad {
            held: keys::LEFT | keys::DOWN | keys::B | keys::START | keys::R,
            pressed: 0,
        },
    ]);

    let inputs = pad.take();
    assert_eq!(inputs.players[0].axis, [1, 0]);
    assert_eq!(
        inputs.players[0].buttons,
        buttons::ACTION
            | buttons::INTERACT
            | buttons::RUN
            | buttons::BACK
            | buttons::SHOULDER_L
            | snes_buttons::L
    );

    assert_eq!(inputs.players[1].axis, [-1, -1]);
    assert_eq!(
        inputs.players[1].buttons,
        buttons::SECONDARY | buttons::START | snes_buttons::R
    );

    // Next tick without new presses only sees currently held buttons; opposing D-pad cancels to 0.
    pad.read([
        Joypad {
            held: keys::LEFT | keys::RIGHT | keys::UP | keys::DOWN | keys::A,
            pressed: 0,
        },
        Joypad::default(),
    ]);
    let next = pad.take();
    assert_eq!(next.players[0].axis, [0, 0]);
    assert_eq!(next.players[0].buttons, buttons::ACTION);
    assert_eq!(next.players[1].buttons, 0);

    pad.let_go();
    let cleared = pad.take();
    assert_eq!(cleared.players[0].buttons, 0);
}

#[test]
fn raw_register_words_track_edges_across_vblanks() {
    let mut pad = Pad::default();
    pad.read_raw([keys::A | keys::RIGHT, keys::B]);
    // Even if A is released on a second VBlank before take() (e.g. 30 Hz game), its press is preserved!
    pad.read_raw([keys::RIGHT, 0]);
    let inputs = pad.take();
    assert_eq!(inputs.players[0].axis, [1, 0]);
    assert_eq!(inputs.players[0].buttons, buttons::ACTION);
    assert_eq!(inputs.players[1].buttons, buttons::SECONDARY);

    // Next VBlank with nothing held yields clean idle inputs.
    pad.read_raw([0, 0]);
    let idle = pad.take();
    assert_eq!(idle.players[0].buttons, 0);
    assert_eq!(idle.players[1].buttons, 0);
}

#[test]
fn ntsc_pace_supports_exact_divisors_of_60_hz_and_rejects_unmatched_rates() {
    for valid in [60, 30, 20, 15, 10] {
        let mut pace = Pace::new(valid).expect("divisor of 60 Hz");
        assert_eq!(pace.refresh_rate(), 60);
        // Over 60 hardware VBlanks (1 full NTSC second), total ticks must equal `valid` exactly.
        let total: u32 = (0..60).map(|_| pace.vblank_ticks()).sum();
        assert_eq!(total, valid, "exact ticks per 60 VBlanks for {valid} Hz");
    }
    assert!(Pace::new(0).is_none());
    assert!(Pace::new(45).is_none());
    assert!(Pace::new(50).is_none());

    // Microsecond clock pacing at 30 Hz (33,333 us per tick, refreshed every 16,667 us).
    let mut clock_pace = Pace::new(30).unwrap();
    assert_eq!(clock_pace.ticks(0), 1);
    assert_eq!(clock_pace.ticks(16_667), 0);
    assert_eq!(clock_pace.ticks(33_334), 1);
    assert_eq!(clock_pace.ticks(50_000), 0);
    assert_eq!(clock_pace.ticks(66_667), 1);
}

#[test]
fn snes_pad_round_trips_all_twelve_buttons_for_two_players_and_computes_edges() {
    let p1 = SnesPad {
        up: true,
        down: false,
        left: false,
        right: true,
        b: true,
        a: true,
        y: true,
        x: true,
        l: true,
        r: true,
        select: true,
        start: true,
    };
    let p2 = SnesPad {
        down: true,
        left: true,
        b: true,
        r: true,
        ..SnesPad::default()
    };

    // Hardware $4218/$4219 round-trip:
    let raw1 = p1.to_hardware_bits();
    assert_eq!(raw1, 0xF9F0);
    assert_eq!(SnesPad::from_hardware_bits(raw1), p1);

    // Non-zero controller signature bits (0x000F) indicate non-joypad peripheral -> neutral SnesPad.
    assert_eq!(SnesPad::from_hardware_bits(0xFFFF), SnesPad::default());

    // Engine `Inputs` two-player round-trip:
    let mut inputs = Inputs::default();
    p1.write_into(&mut inputs, 0);
    p2.write_into(&mut inputs, 1);
    assert_eq!(SnesPad::of(&inputs, 0), p1);
    assert_eq!(SnesPad::of(&inputs, 1), p2);
    assert_eq!(p1.dpad_axis(), [1, 1]);
    assert_eq!(p2.dpad_axis(), [-1, -1]);

    // Edge detection between ticks:
    let prev = SnesPad {
        a: true,
        right: true,
        ..SnesPad::default()
    };
    let edges = p1.pressed_since(prev);
    assert!(!edges.a && !edges.right);
    assert!(edges.b && edges.x && edges.y && edges.l && edges.r && edges.start && edges.select);
}
