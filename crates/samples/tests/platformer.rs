//! The platformer lands at exact heights, jumps and comes back down, collects coins and respawns.

use linterna::prelude::*;
use samples::platformer::{HALF, Platformer, PlatformerConfig};

fn hold(axis: [i8; 2], buttons: u16) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0] = PlayerInput { axis, buttons };
    inputs
}

fn start(config: PlatformerConfig) -> Session<Platformer> {
    Session::<Platformer>::new(config, 1, 60).unwrap()
}

fn steps(session: &mut Session<Platformer>, ticks: u32, inputs: Inputs) {
    for _ in 0..ticks {
        session.step(&inputs);
    }
}

#[test]
fn the_player_lands_exactly_on_the_ground() {
    let mut session = start(PlatformerConfig::default());
    steps(&mut session, 120, hold([0, 0], 0));
    let state = session.state();
    assert!(state.on_ground);
    assert_eq!(state.pos.y, HALF.y);
    assert_eq!(state.vel.y, Fx::ZERO);
}

#[test]
fn a_jump_rises_and_lands_back_on_the_same_ground() {
    let mut session = start(PlatformerConfig::default());
    steps(&mut session, 60, hold([0, 0], 0));
    session.step(&hold([0, 0], buttons::ACTION));
    let mut peak = Fx::ZERO;
    for _ in 0..200 {
        session.step(&hold([0, 0], 0));
        peak = peak.max(session.state().pos.y);
    }
    assert!(peak > Fx::from_int(4));
    assert!(session.state().on_ground);
    assert_eq!(session.state().pos.y, HALF.y);
}

#[test]
fn the_left_wall_stops_the_player() {
    let mut session = start(PlatformerConfig::default());
    steps(&mut session, 200, hold([-1, 0], 0));
    assert_eq!(session.state().pos.x, Fx::from_int(-12) + HALF.x);
}

#[test]
fn running_into_the_gap_falls_and_respawns() {
    let mut session = start(PlatformerConfig::default());
    steps(&mut session, 400, hold([1, 0], 0));
    assert!(session.state().falls >= 1);
}

#[test]
fn touching_a_coin_collects_it_and_the_run_replays_identically() {
    let config = PlatformerConfig {
        start: [9, 1],
        ..PlatformerConfig::default()
    };
    let mut a = start(config.clone());
    let mut b = start(config);
    steps(&mut a, 30, hold([1, 0], buttons::ACTION));
    steps(&mut b, 30, hold([1, 0], buttons::ACTION));
    assert_eq!(a.state().coins, 0b100);
    assert_eq!(a.hash(), b.hash());
}

#[test]
fn a_start_inside_a_solid_is_refused() {
    let config = PlatformerConfig {
        start: [-6, 0],
        ..PlatformerConfig::default()
    };
    let error = Session::<Platformer>::new(config, 1, 60).err().unwrap();
    assert!(error.to_string().contains("start"));
}
