//! Resize and fold contract: the stick and Action are at the bottom of the window's safe part where that is lower than
//! the frame, and nothing moves on a screen the frame fills or in a mode whose buttons the game draws.

use game::platform::TouchMode;
use game::progress::DrawCtx;
use game::touch_controls::{TouchControl, TouchControls, TouchLayout, controls_view};
use game::{ConfigError, Game, Inputs, Screen, ScreenSetup, StateHasher, TickCtx};

/// Where `control` is on a phone's window of `size` pixels with `insets` (left, top, right, bottom).
fn at(
    mode: TouchMode,
    screen: Screen,
    (size, insets): ([u32; 2], [u32; 4]),
    layout: &TouchLayout,
    control: TouchControl,
) -> [i32; 2] {
    let setup = ScreenSetup {
        screen,
        insets,
        phone: true,
    };
    let view = controls_view(mode, screen, &setup.window(size, None));
    let controls = TouchControls::resolve(mode, screen.size, view, layout);
    controls.spot(control).expect("the mode has it").at
}

/// An iPhone Duo closed, where a landscape frame of 1398 by 786 pixels is in the middle.
const CLOSED: ([u32; 2], [u32; 4]) = ([1398, 2034], [0, 0, 252, 102]);
const IPHONE_WIDE: ([u32; 2], [u32; 4]) = ([2622, 1206], [186, 0, 186, 63]);
const IPHONE_UPRIGHT: ([u32; 2], [u32; 4]) = ([1206, 2622], [0, 186, 0, 102]);

#[test]
fn the_stick_and_action_go_down_to_the_thumbs() {
    let (mode, none) = (TouchMode::Controls, TouchLayout::default());
    let spot = |control| at(mode, Screen::LANDSCAPE, CLOSED, &none, control);
    let setup = ScreenSetup {
        screen: Screen::LANDSCAPE,
        insets: CLOSED.1,
        phone: true,
    };
    let safe = setup.window(CLOSED.0, None).safe;
    let (bottom, right) = (safe.bottom, safe.right);
    assert!(bottom > 1000, "far below the frame's 720: {bottom}");
    assert_eq!(spot(TouchControl::Stick), [180, bottom - 160]);
    assert_eq!(spot(TouchControl::Action), [right - 120, bottom - 120]);
    assert_eq!(spot(TouchControl::Start), [640, 40], "with the frame");
}

#[test]
fn an_ordinary_iphone_and_the_games_own_buttons_stay_as_they_are() {
    let none = TouchLayout::default();
    let stick = |mode, screen, window| at(mode, screen, window, &none, TouchControl::Stick);
    let controls = TouchMode::Controls;
    let (wide, upright) = (Screen::LANDSCAPE, Screen::PORTRAIT);
    assert_eq!(stick(controls, wide, IPHONE_WIDE), [180, 560]);
    assert_eq!(stick(controls, upright, IPHONE_UPRIGHT), [180, 1120]);
    let dual = stick(TouchMode::DualControls, wide, CLOSED);
    assert_eq!(dual, [90, 544]);
}

#[test]
fn a_moved_control_returns_when_the_phone_is_opened_again() {
    let (mode, screen) = (TouchMode::Controls, Screen::LANDSCAPE);
    let mut layout = TouchLayout::default();
    let action = TouchControl::Action;
    layout.move_to(mode, screen.size, screen.frame_view(), action, [1000, 500]);
    let saved = layout;
    assert_eq!(at(mode, screen, IPHONE_WIDE, &layout, action), [1000, 500]);
    // As far from the bottom of the closed phone as it was from the frame's.
    let default = at(mode, screen, CLOSED, &TouchLayout::default(), action);
    let moved = at(mode, screen, CLOSED, &layout, action);
    assert_eq!(moved, [default[0] - 160, default[1] - 100]);
    assert_eq!(at(mode, screen, IPHONE_WIDE, &layout, action), [1000, 500]);
    assert_eq!(layout, saved);
}

struct Stick;

impl Game for Stick {
    type Config = ();
    type State = ();
    const NAME: &'static str = "Stick";
    const TICK_RATE: u32 = 60;
    const TOUCH: TouchMode = TouchMode::Controls;
    fn init(_: &(), _: u32) -> Result<(), ConfigError> {
        Ok(())
    }
    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &(), _: &mut StateHasher) {}
}

#[test]
fn a_game_is_told_the_same_spots_without_a_host_that_has_any() {
    let setup = ScreenSetup {
        screen: Screen::LANDSCAPE,
        insets: CLOSED.1,
        phone: true,
    };
    let ctx = DrawCtx {
        window: Some(setup.window(CLOSED.0, None)),
        ..DrawCtx::plain()
    };
    let stick = TouchControl::Stick;
    let told = ctx.touch_controls::<Stick>().spot(stick).map(|s| s.at);
    let none = TouchLayout::default();
    let real = at(Stick::TOUCH, Screen::LANDSCAPE, CLOSED, &none, stick);
    assert_eq!(told, Some(real));
}
