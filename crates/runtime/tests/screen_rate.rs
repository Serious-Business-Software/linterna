//! What the runner knows about a phone's screen, and when it tells the window how fast it is drawn.

use runtime::pacer::{Pace, PhoneScreen, ScreenWatch, Told, pace};

const SECOND: u64 = 1_000_000_000;

#[test]
fn a_screen_that_slows_down_to_the_game_paces_it_from_then_on() {
    let fast = PhoneScreen::from_rates(Some((120, 120)));
    let mut watch = ScreenWatch::new(fast);
    let paced = |s: PhoneScreen| pace(60, s.now_hz, s.link);
    assert_eq!(paced(watch.screen()), Pace::Clock(60));
    let mut asked = 0;
    for _ in 0..59 {
        watch.advance(SECOND / 60, || {
            asked += 1;
            fast
        });
    }
    assert_eq!(asked, 0, "not asked every frame");
    // Android followed the request.
    let slowed = watch.advance(SECOND, || PhoneScreen::from_rates(Some((60, 120))));
    assert_eq!(paced(slowed), Pace::Screen);
    assert_eq!(slowed.fastest_hz, 120, "it can go back up");
}

#[test]
fn a_screen_that_says_nothing_is_paced_by_the_clock() {
    let silent = PhoneScreen::from_rates(None);
    assert_eq!((silent.now_hz, silent.fastest_hz), (None, 60));
    assert_eq!(pace(60, silent.now_hz, silent.link), Pace::Clock(60));
}

#[test]
fn a_window_hears_each_rate_once_and_a_new_window_hears_it_again() {
    let mut told = Told::default();
    let heard = [60, 60, 120, 120, 60].map(|hz| told.tell(hz));
    assert_eq!(heard, [true, false, true, false, true]);
    told.new_window();
    assert!(told.tell(60));
}
