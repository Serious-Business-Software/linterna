//! A window that changed is drawn at once, however slowly the phone draws, and its screen is asked for again.

use runtime::pacer::{Pace, Pacer, PhoneScreen, ScreenWatch, pace};

const MS: u64 = 1_000_000;

#[test]
fn a_changed_window_does_not_wait_for_a_slow_rate() {
    for slow in [Pace::Clock(30), Pace::Link(30)] {
        let mut pacer = Pacer::default();
        pacer.set(slow, 0);
        assert!(pacer.due(0, true));
        pacer.drew(5 * MS);
        assert!(!pacer.due(10 * MS, false), "{slow:?}: a touch");
        pacer.hurry();
        assert_eq!(pacer.sleep_until(), None, "{slow:?}");
        assert!(pacer.due(10 * MS, false), "{slow:?}: a fold");
        pacer.drew(15 * MS);
        assert!(!pacer.lost_link());
        assert!(!pacer.due(16 * MS, false), "{slow:?}: once");
        assert!(
            pacer.due(34 * MS, true),
            "{slow:?}: the pace goes on as it was"
        );
    }
}

#[test]
fn a_change_found_by_a_frame_is_already_drawn() {
    let mut pacer = Pacer::default();
    pacer.set(Pace::Clock(30), 0);
    assert!(pacer.due(0, false));
    pacer.hurry();
    pacer.drew(5 * MS);
    assert!(!pacer.due(6 * MS, false));
}

#[test]
fn a_window_on_another_screen_is_paced_for_that_one() {
    let (outer, inner) = (PhoneScreen::apple(60, true), PhoneScreen::apple(120, true));
    let mut watch = ScreenWatch::new(outer);
    assert_eq!(watch.advance(MS, || inner), outer, "not asked every frame");
    watch.look_again();
    let now = watch.advance(MS, || inner);
    assert_eq!(now, inner);
    assert_eq!(pace(60, now.now_hz, now.link), Pace::Link(60));
    assert_eq!(watch.advance(MS, || outer), inner, "asked once");
}
