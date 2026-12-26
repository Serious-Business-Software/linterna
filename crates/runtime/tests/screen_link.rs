//! How an iPhone or iPad is asked for its frame rate.

use game::drawing::FrameRate;
use runtime::drawing::Governor;
use runtime::pacer::{Pace, PhoneScreen, link_range, pace};
use runtime::power::{Heat, PowerState};

/// How a game that asks for `rate` is paced on `screen` in `heat`.
fn paced(screen: PhoneScreen, rate: FrameRate, heat: Heat) -> Pace {
    let mut governor = Governor::default();
    let saving = false;
    governor.advance(PowerState { heat, saving }, 1_000_000_000);
    let hz = governor.hz(rate, screen.fastest_hz);
    pace(hz, screen.now_hz, screen.link)
}

#[test]
fn an_iphone_app_that_did_not_ask_is_drawn_as_before() {
    let screen = PhoneScreen::apple(120, false);
    let rate = |rate, heat| paced(screen, rate, heat);
    assert_eq!(rate(FrameRate::Standard, Heat::Cool), Pace::Screen);
    assert_eq!(rate(FrameRate::Fastest, Heat::Cool), Pace::Screen);
    assert_eq!(rate(FrameRate::Standard, Heat::Critical), Pace::Link(30));
}

#[test]
fn one_that_asked_gets_the_fast_rate_only_while_cool_and_only_for_a_game_that_wants_it() {
    let screen = PhoneScreen::apple(120, true);
    let rate = |rate, heat| paced(screen, rate, heat);
    assert_eq!(rate(FrameRate::Fastest, Heat::Warm), Pace::Link(120));
    assert_eq!(rate(FrameRate::Fastest, Heat::Hot), Pace::Link(60));
    assert_eq!(rate(FrameRate::Fastest, Heat::Critical), Pace::Link(30));
    // Left alone, this screen could run at 120, so it is held to 60.
    assert_eq!(rate(FrameRate::Standard, Heat::Cool), Pace::Link(60));
    let plain = PhoneScreen::apple(60, true);
    assert_eq!(paced(plain, FrameRate::Fastest, Heat::Cool), Pace::Screen);
}

#[test]
fn a_fast_rate_is_asked_for_from_eighty_up_and_the_others_exactly() {
    assert_eq!(link_range(120), [80.0, 120.0, 120.0]);
    assert_eq!(link_range(60), [60.0, 60.0, 60.0]);
    assert_eq!(link_range(30), [30.0, 30.0, 30.0]);
}
