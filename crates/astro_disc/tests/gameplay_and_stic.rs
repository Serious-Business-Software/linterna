//! Deterministic replay, gameplay mechanics, and STIC/PSG hardware projection tests for Astro Disc.

use astro_disc::{AstroDisc, Config, Phase, SUB, runner};
use intellivision::prelude::*;
use intellivision::pretend::Pretend;

#[test]
fn invalid_config_ranges_are_rejected() {
    assert!(
        AstroDisc::init(
            &Config {
                seconds: 2,
                shields: 3
            },
            1
        )
        .is_err()
    );
    assert!(
        AstroDisc::init(
            &Config {
                seconds: 60,
                shields: 0
            },
            1
        )
        .is_err()
    );
}

#[test]
fn identical_seeds_and_inputs_produce_identical_hashes_and_replays() {
    let mut a = Session::<AstroDisc>::new(Config::default(), 42, 30).unwrap();
    let mut b = Session::<AstroDisc>::new(Config::default(), 42, 30).unwrap();

    for t in 0..90u32 {
        let mut inp = Inputs::default();
        if t == 0 || t % 12 == 3 {
            inp.players[0].buttons = buttons::ACTION;
        }
        inp.players[0].axis = match (t / 10) % 4 {
            0 => [1, 0],
            1 => [1, -1],
            2 => [-1, 0],
            _ => [0, 1],
        };
        assert_eq!(a.step(&inp), b.step(&inp));
    }
    assert_eq!(a.state().phase, Phase::Playing);
    assert_eq!(a.record(), b.record());
}

#[test]
fn disc_steers_ship_action_fires_bolt_and_collisions_score_and_damage() {
    let mut session = Session::<AstroDisc>::new(Config::default(), 9, 60).unwrap();
    assert_eq!(session.state().phase, Phase::Title);

    // Press ACTION to start play; verify "start" audio event is emitted.
    let mut start = Inputs::default();
    start.players[0].buttons = buttons::ACTION;
    session.step(&start);
    assert_eq!(session.state().phase, Phase::Playing);
    assert!(session.events().iter().any(|e| e.kind == "start"));

    let x0 = session.state().ship_x;
    let y0 = session.state().ship_y;

    // Steer NNE (16-way Disc index 1) and change gear to 3 using IntellivisionPad keypad!
    let mut move_pad = Inputs::default();
    IntellivisionPad {
        disc_dir: Some(5), // ESE (+X, +Y on screen)
        disc: Some(DiscDir::ESE),
        top_action: false,
        left_action: false,
        right_action: true,
        keypad: Some(KeypadKey::Digit(3)),
    }
    .write_into(&mut move_pad, 0);
    session.step(&move_pad);
    assert_eq!(session.state().gear, 3);
    assert_eq!(session.state().aim_dir, 5);
    assert!(session.state().ship_x > x0);
    assert!(session.state().ship_y > y0);

    let mut fire = Inputs::default();
    fire.players[0].buttons = buttons::ACTION;
    session.step(&fire);
    assert!(session.state().bolt.is_some());
    assert!(session.events().iter().any(|e| e.kind == "fire"));

    // Place an energy core directly on the ship and verify pickup increments score and emits "pickup".
    let sx = session.state().ship_x;
    let sy = session.state().ship_y;
    session.with_state(|s| {
        s.cores[0].x = sx;
        s.cores[0].y = sy;
        s.cores[0].vx = 0;
        s.cores[0].vy = 0;
    });
    session.step(&Inputs::default());
    assert!(session.state().score >= 10);
    assert!(session.events().iter().any(|e| e.kind == "pickup"));

    // Place a hazard drone directly onto an active bolt (parking cores away from ship) and verify blast scores +25.
    session.with_state(|s| {
        for core in &mut s.cores {
            core.x = 16 * SUB;
            core.y = 20 * SUB;
            core.vx = 0;
            core.vy = 0;
        }
        s.bolt = Some(astro_disc::Bolt {
            x: 120 * SUB,
            y: 50 * SUB,
            vx: 0,
            vy: 0,
            ttl: 10,
        });
        s.drones[0].x = 120 * SUB;
        s.drones[0].y = 50 * SUB;
        s.drones[0].vx = 0;
        s.drones[0].vy = 0;
    });
    let before_blast = session.state().score;
    session.step(&Inputs::default());
    assert_eq!(session.state().score, before_blast + 25);
    assert!(session.events().iter().any(|e| e.kind == "blast"));

    // Place a hazard drone on the vulnerable ship and verify shield loss + "hit" sound event.
    let shields_before = session.state().shields;
    let (px, py) = (session.state().ship_x, session.state().ship_y);
    session.with_state(|s| {
        s.invuln = 0;
        s.bolt = None;
        s.drones[1].x = px;
        s.drones[1].y = py;
        s.drones[1].vx = 0;
        s.drones[1].vy = 0;
    });
    session.step(&Inputs::default());
    assert_eq!(session.state().shields, shields_before - 1);
    assert!(session.events().iter().any(|e| e.kind == "hit"));
}

#[test]
fn astro_disc_runs_on_intellivision_pretend_device_with_mobs_grom_hud_and_psg() {
    let mut run = runner(17).unwrap();
    let mut dev = Pretend::default();
    dev.controllers[0].actions = ActionButtons::TOP;
    assert!(run.frame(&mut dev));
    assert_eq!(run.state().phase, Phase::Playing);

    // Top HUD row contains GROM ASCII "SC" and "SH" without using GRAM for text.
    let b0 = dev.last_frame.backtab[0];
    let b1 = dev.last_frame.backtab[1];
    assert_eq!((b0 >> 3) & 0xFF, u16::from(b'S' - b' '));
    assert_eq!((b1 >> 3) & 0xFF, u16::from(b'C' - b' '));

    // Hardware MOBs are active for the ship, cores, and drones, and PSG channel A is playing the start cue.
    let visible_mobs = dev.last_frame.mobs.iter().filter(|m| m.visible).count();
    assert!(visible_mobs >= 6, "expected >=6 MOBs, got {visible_mobs}");
    assert!(dev.last_frame.psg.channel_volume(0) > 0);
}
