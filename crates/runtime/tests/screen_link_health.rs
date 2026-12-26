//! A slow frame is no sign that the link to the screen stopped, and the link starts and stops with the pace.

use runtime::pacer::{Pace, Pacer, PhoneScreen, Told, pace};

const MS: u64 = 1_000_000;
const SECOND: u64 = 1_000 * MS;

#[test]
fn a_frame_longer_than_the_wait_does_not_lose_a_healthy_link() {
    for hz in [30, 60, 120] {
        let period = SECOND / u64::from(hz);
        let mut pacer = Pacer::default();
        pacer.set(Pace::Link(hz), 0);
        assert!(pacer.due(period, true));
        let ended = period + 4 * period;
        pacer.drew(ended);
        // The loop looks once before the link is heard again.
        assert!(!pacer.due(ended, false), "{hz}: drawn twice");
        assert!(!pacer.lost_link(), "{hz}");
        assert!(pacer.sleep_until().is_some_and(|at| at > ended + period));
        assert!(pacer.due(ended + period / 2, true));
    }
}

#[test]
fn a_link_that_stops_during_a_slow_frame_is_still_found_out() {
    let mut pacer = Pacer::default();
    pacer.set(Pace::Link(120), 0);
    assert!(pacer.due(8 * MS, true));
    pacer.drew(40 * MS);
    assert_eq!(pacer.sleep_until(), Some(65 * MS));
    assert!(!pacer.due(64 * MS, false));
    assert!(pacer.due(65 * MS, false));
    assert!(pacer.lost_link());
}

#[test]
fn a_screen_paced_game_starts_its_link_at_the_same_rate() {
    let (plain, fast) = (PhoneScreen::apple(60, true), PhoneScreen::apple(120, true));
    let paced = |s: PhoneScreen| pace(60, s.now_hz, s.link);
    assert_eq!([paced(plain), paced(fast)], [Pace::Screen, Pace::Link(60)]);
    let mut told = Told::default();
    let heard = [plain, plain, fast, fast, plain].map(|s| told.tell(paced(s)));
    assert_eq!(heard, [true, false, true, false, true]);
}
