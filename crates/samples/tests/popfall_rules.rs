//! Popfall's run: clearing a board advances to a new generated level, the ceiling drops every few shots, a
//! ball past the danger line ends the run, and Action starts the run again from level 1.

use linterna::prelude::*;
use samples::popfall::{
    CLEAR_POINTS, DANGER_ROW, LevelParams, Popfall, PopfallConfig, ROW_HEIGHT, ceiling, generate,
};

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

/// Fires straight up and waits for the shot to land.
fn fire_up(session: &mut Session<Popfall>) {
    session.step(&hold([0, 0], buttons::ACTION));
    for _ in 0..200 {
        if session.state().shot.is_none() {
            break;
        }
        session.step(&hold([0, 0], 0));
    }
    assert!(session.state().shot.is_none());
}

#[test]
fn clearing_the_board_advances_to_a_generated_level() {
    let mut session = Session::<Popfall>::new(layout(&["...11..."]), 4, 60).unwrap();
    fire_up(&mut session);
    let state = session.state();
    assert_eq!(state.level, 2);
    assert_eq!(state.grid, generate(4, 2));
    assert_eq!(state.score, 30 + CLEAR_POINTS);
    assert_eq!((state.presses, state.since_press), (0, 0));
    let colors = state.grid.colors();
    assert!(colors.contains(&state.current) && colors.contains(&state.next));
}

#[test]
fn the_ceiling_drops_one_row_after_the_level_interval() {
    let mut session = Session::<Popfall>::new(PopfallConfig::default(), 3, 60).unwrap();
    let every = LevelParams::for_level(1).press_every;
    for _ in 0..every - 1 {
        fire_up(&mut session);
    }
    assert_eq!(session.state().presses, 0);
    assert_eq!(session.state().since_press, every - 1);
    fire_up(&mut session);
    let state = session.state();
    assert_eq!(state.level, 1);
    assert!(!state.over);
    assert_eq!((state.presses, state.since_press), (1, 0));
    assert_eq!(ceiling(state.presses), Fx::ZERO - ROW_HEIGHT);
}

#[test]
fn a_ball_past_the_danger_line_ends_the_run_and_action_restarts() {
    let seed = 9;
    let mut session = Session::<Popfall>::new(PopfallConfig::default(), seed, 60).unwrap();
    for _ in 0..400 {
        if session.state().over {
            break;
        }
        fire_up(&mut session);
        let state = session.state();
        let colors = state.grid.colors();
        if !state.over && !colors.is_empty() {
            assert!(colors.contains(&state.current) && colors.contains(&state.next));
        }
    }
    let state = session.state().clone();
    assert!(state.over);
    let lowest = state.grid.lowest_row().unwrap() as u32;
    assert!(lowest + state.presses >= DANGER_ROW);

    // Nothing moves while the run is over, until Action is pressed again.
    for _ in 0..30 {
        session.step(&hold([-1, 0], 0));
    }
    assert_eq!(session.state().aim, state.aim);
    assert!(session.state().over);
    session.step(&hold([0, 0], buttons::ACTION));
    let fresh = session.state();
    assert!(!fresh.over);
    assert_eq!(fresh.level, 1);
    assert_eq!(fresh.score, 0);
    assert_eq!(fresh.presses, 0);
    assert_eq!(fresh.grid, generate(seed, 1));
    assert!(fresh.shot.is_none());
}
