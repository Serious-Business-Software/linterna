//! What a phone hears about its screen during a speed test: on once, off once, and nothing in between. A game that keeps
//! the screen on anyway never loses it.

use game::Event;
use game::speed_test::{DONE, SECTION};
use runtime::speed_test::{KeepAwake, SpeedLog, SpeedTest};

/// The ticks after which the phone hears something, and what.
fn heard(game: bool) -> Vec<(usize, bool)> {
    let event = |kind, id| Event { kind, id, value: 0 };
    let mut log = SpeedLog::new(SpeedTest {
        sections: &["plain", "lights"],
        file: None,
    });
    let ticks: [&[Event]; 7] = [
        &[],
        &[event(SECTION, 0)],
        &[],
        &[event(SECTION, 1)],
        &[],
        &[event(DONE, 0)],
        &[],
    ];
    let mut awake = KeepAwake::new(game);
    let mut heard = Vec::new();
    for (tick, events) in ticks.iter().enumerate() {
        log.events(events);
        if awake.measure(log.measuring()) {
            heard.push((tick, awake.on()));
        }
    }
    assert_eq!(awake.on(), game, "as the game wants it at the end");
    heard
}

#[test]
fn the_screen_is_kept_on_once_and_let_go_once() {
    assert_eq!(heard(false), [(1, true), (5, false)]);
}

#[test]
fn a_game_played_without_touches_stays_on_after_the_test() {
    assert_eq!(heard(true), []);
}

#[test]
fn coming_back_in_the_middle_of_a_section_keeps_the_screen_on() {
    let mut awake = KeepAwake::new(false);
    assert!(!awake.on());
    awake.measure(true);
    assert!(awake.on());
}
