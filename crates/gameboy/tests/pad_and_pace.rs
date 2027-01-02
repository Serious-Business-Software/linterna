//! Eight-button Game Boy joypad latching and 60 Hz VBlank tick pacing.

use game::buttons;
use gameboy::pace::Pace;
use gameboy::pad::Pad;
use gameboy::{Buttons, keys};

#[test]
fn pad_maps_dpad_and_four_buttons_to_player_one_inputs() {
    let mut pad = Pad::default();
    pad.read(Buttons {
        held: keys::RIGHT | keys::UP | keys::A | keys::SELECT,
        pressed: keys::B | keys::START,
    });
    let first = pad.take();
    assert_eq!(first.players[0].axis, [1, 1]);
    assert_eq!(
        first.players[0].buttons,
        buttons::ACTION | buttons::SECONDARY | buttons::START | buttons::BACK
    );

    // Transient `pressed` bits are consumed by one tick while `held` bits remain.
    let second = pad.take();
    assert_eq!(second.players[0].axis, [1, 1]);
    assert_eq!(second.players[0].buttons, buttons::ACTION | buttons::BACK);
}

#[test]
fn opposite_dpad_directions_cancel_cleanly_and_let_go_clears_state() {
    let mut pad = Pad::default();
    pad.read(Buttons {
        held: keys::LEFT | keys::RIGHT | keys::DOWN,
        pressed: keys::A,
    });
    let taken = pad.take();
    assert_eq!(taken.players[0].axis, [0, -1]);
    assert_eq!(taken.players[0].buttons, buttons::ACTION);

    pad.let_go();
    let cleared = pad.take();
    assert_eq!(cleared.players[0].axis, [0, 0]);
    assert_eq!(cleared.players[0].buttons, 0);
}

#[test]
fn pace_follows_60hz_vblank_for_supported_tick_rates_and_rejects_unaligned_rates() {
    assert!(Pace::new(0).is_none());
    assert!(Pace::new(45).is_none());
    assert!(Pace::new(75).is_none());

    let mut p60 = Pace::new(60).expect("60 Hz supported");
    assert_eq!(p60.refresh_rate(), 60);
    assert_eq!(p60.ticks(0), 1);
    assert_eq!(p60.ticks(16_667), 1);
    assert_eq!(p60.ticks(33_334), 1);

    let mut p30 = Pace::new(30).expect("30 Hz supported");
    assert_eq!(p30.ticks(0), 1);
    assert_eq!(p30.ticks(16_667), 0);
    assert_eq!(p30.ticks(33_334), 1);

    // Huge stall clamps to at most refresh share + 2 ticks rather than spiraling.
    assert_eq!(p60.ticks(5_000_000), 3);
}

#[test]
fn gameboy_pad_decodes_and_encodes_typed_eight_button_layout() {
    let pad = gameboy::GameboyPad {
        up: true,
        down: false,
        left: true,
        right: false,
        a: true,
        b: true,
        select: true,
        start: true,
    };
    let mut inputs = game::Inputs::default();
    inputs.players[0].buttons = buttons::RESUMED;
    pad.write_into(0, &mut inputs);
    assert_eq!(
        inputs.players[0].buttons & buttons::RESUMED,
        buttons::RESUMED
    );
    assert_eq!(gameboy::GameboyPad::of(&inputs), pad);
    assert_eq!(pad.axis(), [-1, 1]);
    assert_eq!(
        gameboy::GameboyPad::player(&inputs, 99),
        gameboy::GameboyPad::default()
    );
}
