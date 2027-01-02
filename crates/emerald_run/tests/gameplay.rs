//! Deterministic gameplay, 2-player `SmsPad` + Pause/Reset controls, and Mode-4 VDP/PSG projection tests for `emerald_run`.

use emerald_run::{Config, EmeraldRun, Phase, runner};
use sms::prelude::*;

#[test]
fn dpad_movement_emerald_collection_bolt_firing_dash_pause_and_reset_work_deterministically() {
    let mut r1 = runner(42).unwrap();
    let mut r2 = runner(42).unwrap();
    let mut dev1 = Pretend::default();
    let mut dev2 = Pretend::default();

    r1.frame(&mut dev1);
    r2.frame(&mut dev2);
    assert_eq!(r1.session().state().phase, Phase::Playing);
    let start_x = r1.session().state().p1_x;

    // Move right and collect the opening emerald placed ahead of the hero.
    dev1.pad_1.right = true;
    dev2.pad_1.right = true;
    for _ in 0..16 {
        dev1.clock += 16_667;
        dev2.clock += 16_667;
        r1.frame(&mut dev1);
        r2.frame(&mut dev2);
    }
    assert!(r1.session().state().p1_x > start_x);
    assert!(
        r1.session().state().score >= 10,
        "walking through the opening emerald awards score"
    );
    assert_eq!(r1.session().hash(), r2.session().hash());

    // Fire a pulse bolt with Button 1 and trigger dash/shield with Button 2.
    dev1.pad_1.button_1 = true;
    dev1.pad_1.button_2 = true;
    for _ in 0..2 {
        dev1.clock += 16_667;
        r1.frame(&mut dev1);
    }
    assert!(r1.session().state().shield_ticks > 0);
    assert!(!r1.session().state().bolts.is_empty());
    assert!(
        !dev1.psg_bytes.is_empty(),
        "shoot and dash events synthesize SN76489 commands"
    );

    // Tap Console Pause (NMI on hardware): state freezes until unpaused!
    dev1.pad_1.button_1 = false;
    dev1.pad_1.button_2 = false;
    dev1.tap_pause();
    for _ in 0..2 {
        dev1.clock += 16_667;
        r1.frame(&mut dev1);
    }
    assert!(r1.session().state().paused);
    let paused_x = r1.session().state().p1_x;
    for _ in 0..6 {
        dev1.clock += 16_667;
        r1.frame(&mut dev1);
    }
    assert_eq!(
        r1.session().state().p1_x,
        paused_x,
        "movement freezes while paused"
    );

    // Tap Console Pause again to resume.
    dev1.tap_pause();
    for _ in 0..4 {
        dev1.clock += 16_667;
        r1.frame(&mut dev1);
    }
    assert!(!r1.session().state().paused);
    assert!(r1.session().state().p1_x > paused_x);

    // Player 2 joins when pressing Button 1 on Pad 2.
    dev1.pad_2.button_1 = true;
    dev1.pad_2.up = true;
    for _ in 0..4 {
        dev1.clock += 16_667;
        r1.frame(&mut dev1);
    }
    assert!(r1.session().state().p2_active);

    // Console Reset returns score to 0 cleanly.
    dev1.console.reset = true;
    for _ in 0..2 {
        dev1.clock += 16_667;
        r1.frame(&mut dev1);
    }
    assert_eq!(r1.session().state().score, 0);

    // Projected VdpFrame uses both SAT hardware sprites and Name Table HUD tiles!
    let frame = dev1.last_frame.as_ref().expect("frame rendered");
    assert!(
        frame.sprite_count >= 3,
        "hero, emeralds, and drones project as hardware SAT sprites"
    );
    let hud_tiles = frame.name_table[0..64].iter().filter(|&&w| w != 0).count();
    assert!(
        hud_tiles >= 8,
        "HUD banner and score digits populate Name Table"
    );
}

#[test]
fn invalid_config_is_rejected_at_init() {
    let bad = Config { round_seconds: 0 };
    assert!(EmeraldRun::init(&bad, 1).is_err());
}
