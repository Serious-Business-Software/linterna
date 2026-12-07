//! Popfall pops clusters of three or more of one colour, drops what no longer hangs from the ceiling, scores
//! both, and keeps the launcher loaded with colours still on the board.

use linterna::prelude::*;
use samples::popfall::{Grid, Popfall, PopfallConfig};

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
fn three_of_a_colour_pop_and_what_hung_from_them_falls() {
    let mut grid = Grid::from_rows(&["11......", "2......", "22......"]).unwrap();
    grid.set(0, 2, 1);
    assert_eq!(grid.settle(0, 2), (3, 3));
    assert_eq!(grid.count(), 0);
}

#[test]
fn two_of_a_colour_stay() {
    let mut grid = Grid::from_rows(&["12......"]).unwrap();
    grid.set(0, 2, 1);
    assert_eq!(grid.settle(0, 2), (0, 0));
    assert_eq!(grid.count(), 3);
    let mut grid = Grid::from_rows(&["11......"]).unwrap();
    grid.set(0, 3, 1);
    assert_eq!(grid.settle(0, 3), (0, 0));
}

#[test]
fn a_shot_into_a_pair_pops_it_and_scores() {
    let mut session = Session::<Popfall>::new(layout(&["...11..1"]), 1, 60).unwrap();
    fire_up(&mut session);
    let state = session.state();
    assert_eq!(state.score, 30);
    assert_eq!(state.grid.count(), 1);
    assert_eq!(state.grid.get(0, 7), 1);
}

#[test]
fn popping_the_support_drops_the_cluster_below_it() {
    let rows = ["...11..1", "..2....", "..2....."];
    let seed = (1..200)
        .find(|&seed| {
            let session = Session::<Popfall>::new(layout(&rows), seed, 60).unwrap();
            session.state().current == 1
        })
        .unwrap();
    let mut session = Session::<Popfall>::new(layout(&rows), seed, 60).unwrap();
    fire_up(&mut session);
    let state = session.state();
    assert_eq!(state.grid.count(), 1);
    assert_eq!(state.score, 3 * 10 + 2 * 20);
    assert_eq!(state.grid.colors(), vec![1]);
    assert_eq!((state.current, state.next), (1, 1));
}
