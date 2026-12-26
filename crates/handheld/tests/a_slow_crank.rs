//! What a player does with the crank reaches the game whole: a turn too slow for one notch a frame still counts, and the
//! handle points where it points.

use fixed::Fx;
use game::crank::Notches;
use handheld::pad::Pad;
use handheld::{Buttons, CrankReading};

fn at(angle: i32) -> Option<CrankReading> {
    Some(CrankReading {
        angle: angle.rem_euclid(36_000) as u32,
        docked: false,
    })
}

/// The notches of turning by `step` hundredths of a degree with each refresh, over all of `turn`, for a game that ticks
/// once in `refreshes`.
fn notches(step: i32, turn: i32, refreshes: i32) -> i32 {
    let (mut pad, mut notches) = (Pad::default(), Notches::new(24));
    pad.read(Buttons::default(), at(0));
    let mut heard = notches.step(pad.take().crank);
    let (mut angle, mut read) = (0, 0);
    while angle != turn {
        angle += if (turn - angle).abs() < step.abs() {
            turn - angle
        } else {
            step
        };
        pad.read(Buttons::default(), at(angle));
        read += 1;
        if read % refreshes == 0 {
            heard += notches.step(pad.take().crank);
        }
    }
    heard + notches.step(pad.take().crank)
}

/// A notch is 15 degrees here. Turns of 7 degrees and less were lost one by one in the first Playdate runtime.
#[test]
fn a_slow_turn_has_every_notch() {
    for step in [700, 100, 30, 1] {
        for refreshes in [1, 2, 5] {
            assert_eq!(notches(step, 36_000, refreshes), 24, "{step}, {refreshes}");
            assert_eq!(
                notches(-step, -36_000, refreshes),
                -24,
                "{step}, {refreshes}"
            );
        }
    }
    assert_eq!(notches(700, 1_400, 1), 0);
    assert_eq!(notches(700, 1_500, 1), 1);
}

#[test]
fn the_handle_aims_where_it_points() {
    for (degrees, way) in [(0, [0, 1]), (90, [1, 0]), (180, [0, -1]), (270, [-1, 0])] {
        let mut pad = Pad::default();
        pad.read(Buttons::default(), at(degrees * 100));
        let aim = pad.take().crank.unwrap().direction();
        for (part, exact) in [(aim.x, way[0]), (aim.y, way[1])] {
            let off = part - Fx::from_int(exact);
            assert!(
                off < Fx::ratio(1, 100) && off > Fx::ratio(-1, 100),
                "{degrees} degrees: {part:?}"
            );
        }
    }
}
