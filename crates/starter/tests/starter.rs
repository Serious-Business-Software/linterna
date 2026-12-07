//! The starter game plays the same way every time, collects coins and ends its round.

use linterna::prelude::*;
use starter::{Config, Starter};

fn right() -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].axis = [1, 0];
    inputs
}

fn run(ticks: u32) -> Session<Starter> {
    let mut session = Session::<Starter>::new(Config::default(), 7, 60).unwrap();
    for _ in 0..ticks {
        session.step(&right());
    }
    session
}

#[test]
fn the_same_inputs_give_the_same_game() {
    assert_eq!(run(300).hash(), run(300).hash());
}

#[test]
fn walking_into_the_coin_collects_it() {
    let config = Config {
        speed: 4,
        ..Config::default()
    };
    let mut session = Session::<Starter>::new(config, 7, 60).unwrap();
    // The first coin sits at (6, 3): go up three units, then right six.
    let mut up = Inputs::default();
    up.players[0].axis = [0, 1];
    for _ in 0..3 {
        session.step(&up);
    }
    for _ in 0..6 {
        session.step(&right());
    }
    assert_eq!(session.state().coins, 1);
    assert_eq!(session.events()[0].kind, "coin");
}

#[test]
fn the_round_ends_and_the_action_button_restarts_it() {
    let config = Config {
        speed: 2,
        round_ticks: 10,
    };
    let mut session = Session::<Starter>::new(config, 7, 60).unwrap();
    for _ in 0..12 {
        session.step(&right());
    }
    assert_eq!(session.state().ticks_left, 0);
    let mut press = Inputs::default();
    press.players[0].buttons = buttons::ACTION;
    session.step(&press);
    assert_eq!(session.state().ticks_left, 10);
}

#[test]
fn a_bad_speed_is_refused() {
    let config = Config {
        speed: 0,
        round_ticks: 10,
    };
    assert!(Session::<Starter>::new(config, 7, 60).is_err());
}

#[test]
fn the_default_matches_the_json_file() {
    let file: Config = serde_json::from_str(include_str!("../starter.json")).unwrap();
    let default = Config::default();
    assert_eq!(
        (file.speed, file.round_ticks),
        (default.speed, default.round_ticks)
    );
}
