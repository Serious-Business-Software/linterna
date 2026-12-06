//! Popfall played through a `Session`: the launcher turns within its limits, Action fires once per press, shots
//! bounce off the walls and stick, and the same seed and inputs give the same hash (headless, no window).

use linterna::prelude::*;
use samples::popfall::{AIM_MAX, AIM_MIN, AIM_UP, Popfall, PopfallConfig, RADIUS, WIDTH};

fn hold(axis: [i8; 2], buttons: u16) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0] = PlayerInput { axis, buttons };
    inputs
}

fn layout(rows: &[&str]) -> PopfallConfig {
    PopfallConfig {
        layout: rows.iter().map(|r| r.to_string()).collect(),
        ..PopfallConfig::default()
    }
}

fn steps(session: &mut Session<Popfall>, ticks: u32, inputs: Inputs) {
    for _ in 0..ticks {
        session.step(&inputs);
    }
}

#[test]
fn the_launcher_turns_within_its_limits() {
    let mut session = Session::<Popfall>::new(PopfallConfig::default(), 1, 60).unwrap();
    assert_eq!(session.state().aim, AIM_UP);
    steps(&mut session, 10, hold([-1, 0], 0));
    assert_eq!(
        session.state().aim,
        AIM_UP + 10 * PopfallConfig::default().aim_speed
    );
    steps(&mut session, 300, hold([-1, 0], 0));
    assert_eq!(session.state().aim, AIM_MAX);
    steps(&mut session, 300, hold([1, 0], 0));
    assert_eq!(session.state().aim, AIM_MIN);
}

#[test]
fn a_straight_shot_sticks_under_the_ceiling() {
    let mut session = Session::<Popfall>::new(layout(&["1......."]), 1, 60).unwrap();
    assert_eq!(session.state().current, 1);
    session.step(&hold([0, 0], buttons::ACTION));
    assert!(session.state().shot.is_some());
    steps(&mut session, 100, hold([0, 0], 0));
    let state = session.state();
    assert!(state.shot.is_none());
    assert_eq!(state.grid.get(0, 3), 1);
    assert_eq!(state.grid.count(), 2);
}

#[test]
fn holding_action_fires_once() {
    let mut session = Session::<Popfall>::new(layout(&["1......."]), 1, 60).unwrap();
    steps(&mut session, 200, hold([0, 0], buttons::ACTION));
    assert!(session.state().shot.is_none());
    assert_eq!(session.state().grid.count(), 2);
}

#[test]
fn a_shot_bounces_off_the_side_wall() {
    let mut session = Session::<Popfall>::new(layout(&["1......."]), 1, 60).unwrap();
    steps(&mut session, 40, hold([-1, 0], 0));
    session.step(&hold([0, 0], buttons::ACTION));
    let (mut left, mut right_after_left) = (false, false);
    for _ in 0..300 {
        let Some(shot) = session.state().shot.clone() else {
            break;
        };
        assert!(
            shot.pos.x >= RADIUS && shot.pos.x <= WIDTH - RADIUS,
            "{shot:?}"
        );
        left |= shot.vel.x < Fx::ZERO;
        right_after_left |= left && shot.vel.x > Fx::ZERO;
        session.step(&hold([0, 0], 0));
    }
    assert!(left && right_after_left);
    assert!(session.state().shot.is_none());
    assert_eq!(session.state().grid.count(), 2);
}

fn scripted(seed: u32) -> Session<Popfall> {
    let mut session = Session::<Popfall>::new(PopfallConfig::default(), seed, 60).unwrap();
    for t in 0..900u32 {
        let axis = if (t / 50) % 2 == 0 { -1 } else { 1 };
        let fire = if t % 20 == 0 { buttons::ACTION } else { 0 };
        session.step(&hold([axis, 0], fire));
    }
    session
}

#[test]
fn the_same_seed_and_inputs_give_the_same_hash() {
    let (a, b) = (scripted(7), scripted(7));
    assert_eq!(a.hash(), b.hash());
    assert_ne!(a.hash(), scripted(8).hash());
}

#[test]
fn a_bad_config_is_refused() {
    let error = Session::<Popfall>::new(layout(&["x"]), 1, 60)
        .err()
        .unwrap();
    assert!(error.to_string().contains("layout"));
    let floating = layout(&["........", "1......"]);
    assert!(Session::<Popfall>::new(floating, 1, 60).is_err());
    let slow = PopfallConfig {
        aim_speed: 0,
        ..PopfallConfig::default()
    };
    assert!(Session::<Popfall>::new(slow, 1, 60).is_err());
}
