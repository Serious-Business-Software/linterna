//! Resize and fold contract: an iPhone Duo as its simulator was measured (points at 3 pixels each), from UIKit's numbers
//! to what a game sees, while it is opened, bent, turned and closed.

use game::{Screen, ScreenSetup, WindowView};
use runtime::platform::{fold_strip, screen_insets, settle_insets};
use runtime::window::{WindowChange, WindowPlace};

const SCALE: f64 = 3.0;

/// One look at the phone: the window's size, its insets (top, bottom, left, right) and the fold's frame.
#[derive(Clone, Copy)]
struct Pose {
    size: [f64; 2],
    insets: [f64; 4],
    fold: Option<([f64; 4], bool)>,
}

const CLOSED: Pose = Pose {
    size: [466., 678.],
    insets: [0., 34., 0., 84.],
    fold: None,
};
/// Open and on its side, where the fold runs from top to bottom.
const WIDE: Pose = Pose {
    size: [951., 669.],
    insets: [0., 21., 0., 84.],
    fold: Some(([455.5, 0., 40., 669.], false)),
};
const UPRIGHT: Pose = Pose {
    size: [669., 951.],
    insets: [82., 34., 0., 0.],
    fold: Some(([0., 455.5, 669., 40.], false)),
};

fn bent(pose: Pose) -> Pose {
    let fold = pose.fold.map(|(frame, _)| (frame, true));
    Pose { fold, ..pose }
}

/// What the runner does with a pose.
fn look(place: &mut WindowPlace, screen: Screen, pose: Pose) -> (WindowChange, WindowView) {
    let px = |v: f64| (v * SCALE).round() as u32;
    let setup = ScreenSetup {
        screen,
        insets: screen_insets(settle_insets(pose.insets, pose.size, true).map(px)),
        phone: true,
    };
    let fold = pose
        .fold
        .and_then(|(frame, active)| Some((fold_strip(frame, SCALE)?, active)));
    let change = place.update(setup, pose.size.map(px), fold);
    (change, place.view().expect("a window with an area"))
}

#[test]
fn a_landscape_game_is_opened_bent_and_closed() {
    let mut place = WindowPlace::default();
    let game = Screen::LANDSCAPE;
    let (_, closed) = look(&mut place, game, CLOSED);
    assert!(closed.shown.is_upright() && closed.fold.is_none());
    assert_eq!(closed.safe.right, 1049, "84 of 466 points are covered");

    let (change, open) = look(&mut place, game, WIDE);
    assert_eq!(change, WindowChange::Moved);
    assert!(!open.shown.is_upright());
    let fold = open.fold.expect("the open screen's");
    assert!(!fold.bent && fold.is_upright());
    // Centred on the display, not on the part that is clear.
    assert_eq!((fold.area.left + fold.area.right) / 2, 640);

    let (change, book) = look(&mut place, game, bent(WIDE));
    assert_eq!(change, WindowChange::Redraw, "bending lets go of nothing");
    assert!(book.fold.unwrap().bent);
    assert_eq!(book.fold.unwrap().area, fold.area);

    // For half a second the outer display still has the open one's fold.
    let stale = Pose {
        fold: WIDE.fold,
        ..CLOSED
    };
    let (change, view) = look(&mut place, game, stale);
    assert_eq!((change, view), (WindowChange::Moved, closed));
    assert_eq!(look(&mut place, game, CLOSED).0, WindowChange::None);
}

#[test]
fn a_portrait_game_is_turned_in_the_hand() {
    let mut place = WindowPlace::default();
    let game = Screen::PORTRAIT;
    let (_, upright) = look(&mut place, game, bent(UPRIGHT));
    let fold = upright.fold.expect("the open screen's");
    assert!(fold.bent && !fold.is_upright());
    assert_eq!(upright.safe.top, 0, "the camera above it is kept out");
    // For one layout pass the turned window still has the fold it had before.
    let stale = Pose {
        fold: UPRIGHT.fold,
        ..WIDE
    };
    let (change, view) = look(&mut place, game, stale);
    assert_eq!((change, view.fold), (WindowChange::Moved, None));
    let (change, view) = look(&mut place, game, WIDE);
    assert_eq!(change, WindowChange::Redraw);
    assert!(view.fold.is_some_and(|fold| fold.is_upright()));
}

#[test]
fn a_strip_is_never_narrower_than_the_systems() {
    let strip = fold_strip([455.5, 0., 40., 669.], 3.);
    assert_eq!(strip, Some([1366, 0, 1487, 2007]));
    for frame in [
        [0., 0., 0., 669.],
        [0., 0., 40., -1.],
        [f64::NAN, 0., 40., 669.],
        [0., 0., f64::INFINITY, 669.],
    ] {
        assert_eq!(fold_strip(frame, 3.), None, "{frame:?}");
    }
    assert_eq!(
        fold_strip([-1e300, 0., 2e300, 1.], 1.),
        Some([i32::MIN, 0, i32::MAX, 1])
    );
}
