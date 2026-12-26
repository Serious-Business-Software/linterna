//! Fast-forward runs as many ticks a second whatever a phone draws, and a stalled frame does not run them all.

use runtime::clock::TickClock;
use runtime::game_runner::{frame_tick_budget, frame_tick_budget_at};

/// The ticks run in ten seconds of a game that ticks `tick_rate` times a second.
fn ticks(tick_rate: u32, hz: u32, scale: u32) -> u32 {
    let mut clock = TickClock::new(tick_rate);
    let (mut now, mut ran) = (0, 0);
    for frame in 1..=u64::from(10 * hz) {
        let at = frame * 1_000_000_000 / u64::from(hz);
        let (due, _) = clock.advance(at - now);
        now = at;
        ran += frame_tick_budget_at(due, scale, tick_rate, hz);
    }
    ran
}

#[test]
fn fast_forward_is_as_fast_at_every_frame_rate() {
    for tick_rate in [30, 60, 120] {
        for scale in [1, 2, 8] {
            for hz in [30, 60, 120] {
                let (ran, wanted) = (ticks(tick_rate, hz, scale), 10 * tick_rate * scale);
                // The first frame may be a hair short of its tick.
                let slack = 2 * scale;
                assert!(
                    ran.abs_diff(wanted) <= slack,
                    "{tick_rate} ticks, {hz} frames, times {scale}: {ran} of {wanted}"
                );
            }
        }
    }
}

#[test]
fn a_stalled_frame_runs_one_frames_worth() {
    assert_eq!(frame_tick_budget_at(8, 8, 60, 60), 8);
    assert_eq!(frame_tick_budget_at(8, 8, 60, 30), 16);
    assert_eq!(frame_tick_budget_at(8, 8, 60, 120), 8);
    assert_eq!(frame_tick_budget_at(0, 8, 60, 30), 0);
    assert_eq!(frame_tick_budget_at(u32::MAX, u32::MAX, 60, 1), u32::MAX);
    // At the game's own rate it is the budget every other platform has.
    for due in 0..9 {
        for scale in [0, 1, 2, 8] {
            let budget = frame_tick_budget(due, scale);
            assert_eq!(frame_tick_budget_at(due, scale, 60, 60), budget);
        }
    }
}
