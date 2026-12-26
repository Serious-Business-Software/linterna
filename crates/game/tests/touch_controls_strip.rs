//! Resize and fold contract: where the device covers a side of the frame, as the camera strip of a closed iPhone Duo on
//! its side does, the stick and Action keep clear of it and Start stays where it is, for left-handed play too.

use game::platform::TouchMode;
use game::touch_controls::{TouchControl, TouchControls, TouchLayout, controls_view};
use game::{Screen, ScreenSetup, ScreenView};

/// A closed iPhone Duo on its side, as the iOS 27.1 simulator gives it (`right`: which side the strip is on).
fn strip(right: bool) -> ScreenSetup {
    let insets = match right {
        true => [0, 0, 252, 102],
        false => [252, 0, 0, 102],
    };
    ScreenSetup {
        screen: Screen::LANDSCAPE,
        insets,
        phone: true,
    }
}

fn controls(setup: &ScreenSetup, layout: &TouchLayout) -> (ScreenView, TouchControls) {
    let window = setup.window([2034, 1398], None);
    let view = controls_view(TouchMode::Controls, setup.screen, &window);
    let size = setup.screen.size;
    (
        window.safe,
        TouchControls::resolve(TouchMode::Controls, size, view, layout),
    )
}

#[test]
fn the_controls_keep_clear_of_the_camera_strip() {
    for right in [true, false] {
        for swapped in [false, true] {
            let mut layout = TouchLayout::default();
            layout.swapped = swapped;
            let (safe, controls) = controls(&strip(right), &layout);
            assert!(safe.right - safe.left < 1280, "the strip is on the frame");
            for control in [
                TouchControl::Stick,
                TouchControl::Action,
                TouchControl::Start,
            ] {
                let spot = controls.spot(control).expect("the mode has it");
                let ends = [spot.at[0] - spot.half[0], spot.at[0] + spot.half[0]];
                assert!(
                    safe.left <= ends[0] && ends[1] <= safe.right,
                    "{control:?} at {ends:?}, safe {safe:?}, swapped {swapped}"
                );
            }
            let start = controls.spot(TouchControl::Start).expect("the mode has it");
            assert_eq!(start.at, [640, 40], "in the middle of the frame");
        }
    }
}

#[test]
fn a_moved_control_does_not_go_under_the_strip() {
    let (mode, action) = (TouchMode::Controls, TouchControl::Action);
    let screen = Screen::LANDSCAPE;
    let mut layout = TouchLayout::default();
    layout.move_to(mode, screen.size, screen.frame_view(), action, [1240, 600]);
    let (safe, controls) = controls(&strip(true), &layout);
    let at = controls.spot(action).expect("the mode has it").at;
    assert_eq!(at[0], safe.right - 40);
}
