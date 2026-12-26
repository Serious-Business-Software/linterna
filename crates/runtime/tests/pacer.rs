//! Frames come at the rate asked for however often the event loop wakes, and a stall is never made up for.

use runtime::pacer::{Pace, Pacer, pace};

const MS: u64 = 1_000_000;
const SECOND: u64 = 1_000 * MS;

/// The frames drawn in `time` by a loop that wakes when the pacer says and also every `wake` for something else.
fn frames(pacer: &mut Pacer, from: u64, time: u64, wake: u64) -> Vec<u64> {
    let (mut now, mut drawn) = (from, Vec::new());
    while now < from + time {
        if pacer.due(now, false) {
            drawn.push(now);
        }
        let other = now + wake;
        now = pacer
            .sleep_until()
            .map_or(other, |at| at.clamp(now + 1, other));
    }
    drawn
}

#[test]
fn the_screen_paces_itself_unless_it_is_too_fast() {
    assert_eq!(pace(60, Some(60), false), Pace::Screen);
    assert_eq!(pace(120, Some(90), false), Pace::Screen);
    assert_eq!(pace(60, Some(120), false), Pace::Clock(60));
    assert_eq!(
        pace(60, None, false),
        Pace::Clock(60),
        "a screen that does not say"
    );
    assert_eq!(pace(30, Some(60), true), Pace::Link(30));
    assert_eq!(
        pace(60, Some(60), true),
        Pace::Screen,
        "as before there was a link"
    );
    assert_eq!(
        pace(120, Some(120), true),
        Pace::Link(120),
        "asks for the fast rate"
    );
    let mut screen = Pacer::default();
    assert!((0..5).all(|now| screen.due(now, false)));
    assert_eq!(screen.sleep_until(), None);
}

#[test]
fn other_wakes_do_not_add_frames() {
    for (hz, wake) in [(60, SECOND), (60, 3 * MS), (30, 5 * MS), (90, MS)] {
        let mut pacer = Pacer::default();
        pacer.set(Pace::Clock(hz), 0);
        let drawn = frames(&mut pacer, 0, 10 * SECOND, wake);
        let wanted = 10 * hz as usize;
        assert!(
            drawn.len().abs_diff(wanted) <= 1,
            "{hz} {wake}: {}",
            drawn.len()
        );
    }
}

#[test]
fn a_stall_is_not_followed_by_a_burst() {
    let mut pacer = Pacer::default();
    pacer.set(Pace::Clock(60), 0);
    let before = frames(&mut pacer, 0, SECOND, MS);
    let back = before.last().unwrap() + 200 * MS;
    let after = frames(&mut pacer, back, SECOND, MS);
    assert_eq!(after[0], back);
    assert!(after.len() <= 61, "{}", after.len());
    // The first gap may be short, to be back on the grid.
    assert!(after.windows(2).skip(1).all(|w| w[1] - w[0] > 14 * MS));
}

#[test]
fn a_link_draws_on_its_pulses_and_the_clock_takes_over_when_it_stops() {
    let mut pacer = Pacer::default();
    pacer.set(Pace::Link(120), 0);
    assert!(!pacer.due(MS, false), "a touch is not a pulse");
    assert!(pacer.due(8 * MS, true));
    assert_eq!(pacer.sleep_until(), Some(33 * MS));
    assert!(!pacer.due(32 * MS, false));
    assert!(!pacer.lost_link());
    let drawn = frames(&mut pacer, 33 * MS, SECOND, MS);
    assert!(pacer.lost_link());
    assert!(drawn.len().abs_diff(120) <= 1, "{}", drawn.len());
    assert!(pacer.due(2 * SECOND, true));
    assert!(!pacer.lost_link(), "a pulse brings the link back");
    assert!(!pacer.due(2 * SECOND + 9 * MS, false));
}

#[test]
fn a_link_that_goes_quiet_costs_two_frames_at_most() {
    for hz in [30, 60, 120] {
        let mut pacer = Pacer::default();
        pacer.set(Pace::Link(hz), 0);
        let period = SECOND / u64::from(hz);
        assert!(pacer.due(period, true));
        let drawn = frames(&mut pacer, period + 1, SECOND, SECOND);
        assert!(drawn[0] - period <= 3 * period + MS, "{hz}: {}", drawn[0]);
        assert!(drawn.windows(2).all(|w| w[1] - w[0] < 2 * period), "{hz}");
    }
}

#[test]
fn coming_back_to_the_screen_owes_nothing_and_gives_the_link_its_time() {
    let mut pacer = Pacer::default();
    pacer.set(Pace::Link(60), 0);
    assert!(pacer.due(MS, true));
    pacer.restart(60 * SECOND);
    assert!(!pacer.due(60 * SECOND + 40 * MS, false));
    assert!(!pacer.lost_link());
    pacer.set(Pace::Clock(30), 60 * SECOND + 100 * MS);
    assert!(pacer.due(60 * SECOND + 100 * MS, false));
    assert!(!pacer.due(60 * SECOND + 101 * MS, false));
}
