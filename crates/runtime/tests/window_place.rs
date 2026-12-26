//! Resize and fold contract: which changes of a window move the game's frame, and the insets of a phone that UIKit
//! has not caught up with.

use game::{Screen, ScreenSetup};
use runtime::platform::settle_insets;
use runtime::window::{WindowChange, WindowPlace};

fn on(screen: Screen, insets: [u32; 4]) -> ScreenSetup {
    ScreenSetup {
        screen,
        insets,
        phone: true,
    }
}

const PLAIN: [u32; 4] = [0; 4];
const WIDE: [u32; 2] = [2853, 2007];
const STRIP: [i32; 4] = [1366, 0, 1487, 2007];

#[test]
fn another_size_moves_the_frame_and_the_same_window_changes_nothing() {
    let mut place = WindowPlace::default();
    assert_eq!((place.size(), place.view()), (None, None));
    let game = on(Screen::LANDSCAPE, PLAIN);
    assert_eq!(place.update(game, [1398, 2034], None), WindowChange::Moved);
    assert_eq!(place.update(game, [1398, 2034], None), WindowChange::None);
    assert_eq!(place.update(game, WIDE, None), WindowChange::Moved);
    assert_eq!(place.view(), Some(game.window(WIDE, None)));
    assert_eq!(place.size(), Some(WIDE));
}

#[test]
fn a_half_turn_and_a_fold_that_bends_only_draw_again() {
    let mut place = WindowPlace::default();
    // A landscape frame does not follow the insets; the notch goes from one end to the other.
    place.update(on(Screen::LANDSCAPE, [186, 0, 186, 63]), [2622, 1206], None);
    let turned = on(Screen::LANDSCAPE, [0, 0, 186, 63]);
    assert_eq!(
        place.update(turned, [2622, 1206], None),
        WindowChange::Redraw
    );
    assert_eq!(place.safe_area(), turned.place([2622, 1206]).safe);

    let game = on(Screen::LANDSCAPE, PLAIN);
    place.update(game, WIDE, Some((STRIP, false)));
    let bent = Some((STRIP, true));
    assert_eq!(place.update(game, WIDE, bent), WindowChange::Redraw);
    assert!(place.view().unwrap().fold.unwrap().bent);
    assert_eq!(place.update(game, WIDE, bent), WindowChange::None);
    // A portrait frame is fitted to the safe part, so its insets do move it.
    let tall = [1206, 2622];
    place.update(on(Screen::PORTRAIT, PLAIN), tall, None);
    let notched = on(Screen::PORTRAIT, [0, 186, 0, 102]);
    assert_eq!(place.update(notched, tall, None), WindowChange::Moved);
}

#[test]
fn a_window_with_no_area_keeps_the_last_place() {
    let mut place = WindowPlace::default();
    let game = on(Screen::LANDSCAPE, PLAIN);
    assert_eq!(place.update(game, [0, 0], None), WindowChange::None);
    assert_eq!(place.size(), None);
    place.update(game, WIDE, None);
    assert_eq!(place.update(game, [0, 2007], None), WindowChange::None);
    assert_eq!(place.size(), Some(WIDE));
    assert_eq!(place.update(game, WIDE, None), WindowChange::None);
}

#[test]
fn a_new_surface_is_placed_at_the_size_it_had() {
    let mut place = WindowPlace::default();
    let game = on(Screen::PORTRAIT, [0, 186, 0, 102]);
    place.update(game, [1206, 2622], None);
    place.forget();
    assert_eq!(place.update(game, [1206, 2622], None), WindowChange::Moved);
}

#[test]
fn only_a_phone_that_lies_wide_has_its_upright_insets_turned() {
    let upright = [62.0, 34.0, 0.0, 0.0];
    let turned = [0.0, 21.0, 62.0, 62.0];
    assert_eq!(settle_insets(upright, [874.0, 402.0], true), turned);
    // Upright, right already, and a phone without a notch.
    assert_eq!(settle_insets(upright, [402.0, 874.0], true), upright);
    let right = [0.0, 21.0, 62.0, 62.0];
    assert_eq!(settle_insets(right, [874.0, 402.0], true), right);
    let plain = [20.0, 0.0, 0.0, 0.0];
    assert_eq!(settle_insets(plain, [667.0, 375.0], true), plain);
    // The open Duo upright and on its side, and an iPad's window with its controls along the top.
    let open = [82.0, 34.0, 0.0, 0.0];
    assert_eq!(settle_insets(open, [669.0, 951.0], true), open);
    let side = [0.0, 0.0, 0.0, 84.0];
    assert_eq!(settle_insets(side, [951.0, 669.0], true), side);
    let ipad = [48.0, 20.0, 0.0, 0.0];
    assert_eq!(settle_insets(ipad, [1194.0, 834.0], false), ipad);
}
