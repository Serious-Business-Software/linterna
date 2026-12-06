//! Dodge plays the same way for the same seed and inputs, and its rules hold (headless, no window).

use linterna::prelude::*;
use samples::dodge::{Dodge, DodgeConfig};

fn hold(axis: [i8; 2], buttons: u16) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0] = PlayerInput { axis, buttons };
    inputs
}

fn run(seed: u32, ticks: u32, inputs: Inputs) -> Session<Dodge> {
    let mut session = Session::<Dodge>::new(DodgeConfig::default(), seed, 60).unwrap();
    for _ in 0..ticks {
        session.step(&inputs);
    }
    session
}

#[test]
fn the_same_seed_and_inputs_give_the_same_hash() {
    let a = run(7, 600, hold([1, 1], 0));
    let b = run(7, 600, hold([1, 1], 0));
    assert_eq!(a.hash(), b.hash());
    let c = run(8, 600, hold([1, 1], 0));
    assert_ne!(a.hash(), c.hash());
}

#[test]
fn the_player_stops_at_the_arena_wall() {
    let session = run(1, 400, hold([1, 0], 0));
    let origin = WorldPos::from_units(Fx::ZERO, Fx::ZERO);
    let x = (session.state().player - origin).x;
    let edge = Fx::from_int(DodgeConfig::default().half_width) - Fx::parse("0.5").unwrap();
    assert_eq!(x, edge);
}

#[test]
fn a_still_player_is_caught_and_action_restarts() {
    let mut session = run(3, 3000, hold([0, 0], 0));
    assert!(!session.state().alive);
    let survived = session.state().survived;
    assert!(survived > 0 && survived < 3000);
    session.step(&hold([0, 0], linterna::game::buttons::ACTION));
    assert!(session.state().alive);
    assert_eq!(session.state().survived, 0);
    assert!(session.state().chasers.is_empty());
}

#[test]
fn a_bad_config_is_refused() {
    let config = DodgeConfig {
        spawn_every: 0,
        ..DodgeConfig::default()
    };
    let error = Session::<Dodge>::new(config, 1, 60).err().unwrap();
    assert!(error.to_string().contains("spawn_every"));
}
