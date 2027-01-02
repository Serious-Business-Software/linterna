//! Deterministic gameplay, replay hashing, sound events, and Atari 2600 TIA projection tests for Star Vault.

use atari2600::prelude::*;
use atari2600::pretend::Pretend;
use star_vault::{Config, Phase, StarVault, runner};

#[test]
fn config_validates_shield_range() {
    assert!(StarVault::init(&Config { shields: 0 }, 1).is_err());
    assert!(StarVault::init(&Config { shields: 10 }, 1).is_err());
    let state = StarVault::init(&Config::default(), 42).unwrap();
    assert_eq!(state.phase, Phase::Title);
    assert_eq!(state.shields, 3);
}

#[test]
fn select_cycles_sector_and_fire_starts_play_and_launches_plasma_bolt() {
    let mut session = Session::<StarVault>::new(Config::default(), 99, 32).unwrap();
    assert_eq!(session.state().phase, Phase::Title);
    assert_eq!(session.state().sector, 0);

    // Press SECONDARY (console Select) to cycle sector layout on title screen.
    let mut select = Inputs::default();
    select.players[0].buttons = buttons::SECONDARY;
    session.step(&select);
    assert_eq!(session.state().sector, 1);

    // Press ACTION (joystick Fire) to enter Playing phase.
    let mut fire = Inputs::default();
    fire.players[0].buttons = buttons::ACTION;
    session.step(&fire);
    assert_eq!(session.state().phase, Phase::Playing);

    // Release for one tick, then steer right + up and press Fire to shoot a plasma bolt.
    session.step(&Inputs::default());
    let x_before = session.state().ship_x;
    let y_before = session.state().ship_y;
    let mut move_and_shoot = Inputs::default();
    move_and_shoot.players[0].axis = [1, 1];
    move_and_shoot.players[0].buttons = buttons::ACTION;
    session.step(&move_and_shoot);

    assert!(session.state().ship_x > x_before);
    assert!(session.state().ship_y < y_before);
    assert!(session.state().shot.is_some());
    assert!(session.events().iter().any(|e| e.kind == "fire"));
}

#[test]
fn hitting_drone_and_collecting_core_award_points_and_emit_events() {
    let mut state = StarVault::init(&Config::default(), 17).unwrap();
    let mut start = Inputs::default();
    start.players[0].buttons = buttons::START;
    let mut ctx = TickCtx::new(17, 0);
    StarVault::tick(&mut state, &start, &mut ctx);
    assert_eq!(state.phase, Phase::Playing);

    // Position the player's plasma bolt right below the drone and step one tick.
    state.shot = Some([state.drone_x, state.drone_y + 4]);
    let mut ctx1 = TickCtx::new(17, 1);
    StarVault::tick(&mut state, &Inputs::default(), &mut ctx1);
    assert_eq!(state.score, 25);
    assert!(ctx1.events().iter().any(|e| e.kind == "boom"));

    // Move ship onto the energy core and step one tick with Left Difficulty A (expert mode 2x score).
    state.ship_x = state.core_x;
    state.ship_y = state.core_y;
    let mut expert_inputs = Inputs::default();
    Atari2600Pad {
        left_difficulty_a: true,
        ..Atari2600Pad::default()
    }
    .write_into(0, &mut expert_inputs);
    let mut ctx2 = TickCtx::new(17, 2);
    StarVault::tick(&mut state, &expert_inputs, &mut ctx2);
    assert!(state.expert_mode);
    assert_eq!(state.score, 45);
    assert!(ctx2.events().iter().any(|e| e.kind == "coin"));
}

#[test]
fn two_sessions_with_identical_seed_and_inputs_produce_identical_hashes() {
    let mut a = runner(12345).unwrap();
    let mut b = runner(12345).unwrap();
    let pattern = [
        keys::FIRE,
        0,
        keys::RIGHT | keys::FIRE,
        keys::RIGHT | keys::UP,
        keys::LEFT,
        keys::DOWN | keys::FIRE,
        0,
        keys::RIGHT,
    ];
    for step in 0..120_usize {
        let bits = pattern[step % pattern.len()];
        a.step_ntsc(bits);
        b.step_ntsc(bits);
        assert_eq!(a.state_hash(), b.state_hash(), "mismatch at frame {step}");
    }
}

#[test]
fn running_on_pretend_atari2600_populates_all_tia_hardware_layers() {
    let mut device = Pretend::new();
    let mut game = runner(77).unwrap();

    // Start play on frame 0 with Fire, then release, then fire a shot while moving right.
    device.controls.held = keys::FIRE;
    game.frame(&mut device);
    device.clock += 33_334;
    device.controls.held = 0;
    game.frame(&mut device);
    device.clock += 33_334;
    device.controls.held = keys::RIGHT | keys::FIRE;
    game.frame(&mut device);

    let tia = &device.last_frame;
    assert_ne!(tia.player0.lines, [0; 192], "hero ship on Player 0");
    assert_ne!(tia.player1.lines, [0; 192], "security drone on Player 1");
    assert!(
        (0..192).any(|y| tia.missile0.enabled_at(y)),
        "plasma bolt on Missile 0"
    );
    assert!(
        (0..192).any(|y| tia.ball.enabled_at(y)),
        "energy core on Ball"
    );
    assert!(
        (0..48).any(|r| (0..40).any(|c| tia.pf(c, r))),
        "asymmetric vault walls and score on Playfield"
    );
    assert!(
        tia.audio[0].audv > 0 || tia.audio[1].audv > 0,
        "TIA audio active on fire"
    );
}
