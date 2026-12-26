//! The phone sample shows the window it is in: its edge, its safe part and where it folds, on an iPhone Duo's two
//! screens and nowhere in the state.

use linterna::game::progress::DrawCtx;
use linterna::game::{ScreenSetup, WindowView};
use linterna::prelude::*;
use linterna::screenshot::Screenshots;
use samples::phone::{Phone, PhoneConfig};

fn session() -> Session<Phone> {
    Session::new(PhoneConfig::default(), 1, 1).unwrap()
}

/// The line of words about the window.
fn words(session: &Session<Phone>, window: Option<WindowView>) -> String {
    let ctx = DrawCtx {
        window,
        ..DrawCtx::plain()
    };
    let mut list = DrawList::default();
    Phone::draw_with(session.state(), &ctx, &mut list);
    assert!(list.duplicate_ids().is_empty());
    let text = |item: &DrawItem| match item {
        DrawItem::Text { text, .. } => Some(text.clone()),
        _ => None,
    };
    let mut all = list.items().iter().filter_map(|(_, _, item)| text(item));
    all.next().expect("it says what the window is")
}

/// The Duo open on its side, with the camera's strip on the right.
const OPEN: ([u32; 2], [u32; 4]) = ([2853, 2007], [0, 0, 252, 63]);
const FOLD: [i32; 4] = [1366, 0, 1487, 2007];

#[test]
fn it_says_what_the_window_is() {
    let s = session();
    let setup = ScreenSetup {
        screen: Phone::SCREEN,
        insets: OPEN.1,
        phone: true,
    };
    let frame = "Window 1280 x 720, safe 1280 x 720, fold none";
    assert_eq!(words(&s, None), frame);
    let flat = words(&s, Some(setup.window(OPEN.0, Some((FOLD, false)))));
    let bent = words(&s, Some(setup.window(OPEN.0, Some((FOLD, true)))));
    assert!(flat.ends_with("fold flat") && bent.ends_with("fold bent"));
    assert!(!flat.starts_with("Window 1280 x 720,"), "{flat}");
}

#[test]
fn the_edge_the_safe_part_and_the_fold_are_on_the_picture() {
    let s = session();
    let mut shots = Screenshots::new().unwrap();
    shots.set_device(OPEN.1, true);
    shots.set_fold(Some((FOLD, true)));
    let image = shots.image(&s, OPEN.0).unwrap();
    let is = |x: u32, y: u32, [r, g, b]: [u8; 3]| {
        let at = image.pixel(x, y);
        (0..3).all(|i| at[i].abs_diff([r, g, b][i]) <= 2)
    };
    let (blue, green) = ([94, 160, 255], [76, 201, 164]);
    // Below the frame, which ends where the bars start.
    assert!(
        is(5, 1900, blue) && is(2848, 1900, blue),
        "the window's edge"
    );
    assert!(is(2596, 1900, green), "the safe part ends by the camera");
    assert_ne!(image.pixel(1426, 1900), image.pixel(1300, 1900), "the fold");
}
