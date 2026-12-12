//! E5-5b through the runner's pure helpers only (never a window): the window's size and minimum for a portrait and a
//! landscape game, `screen_setup` from a drawable and the runner's (top, bottom, left, right) insets, and
//! `shell_screen_check` refusing a portrait game with its reason while a landscape game passes.

use game::{
    ConfigError, DrawList, Fx, Game, Inputs, Screen, ScreenSetup, StateHasher, TickCtx, View,
    WorldPos,
};
use runtime::game_runner::{screen_setup, shell_screen_check};
use runtime::platform::{window_min_size, window_size};

struct Plain;

impl Game for Plain {
    type Config = ();
    type State = ();
    const NAME: &'static str = "plain";
    const TICK_RATE: u32 = 60;
    fn init(_: &(), _: u32) -> Result<(), ConfigError> {
        Ok(())
    }
    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &(), _: &mut StateHasher) {}
    fn draw(_: &(), _: &mut DrawList) {}
    fn view(_: &()) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
}

struct Upright;

impl Game for Upright {
    type Config = ();
    type State = ();
    const NAME: &'static str = "upright";
    const TICK_RATE: u32 = 60;
    const SCREEN: Screen = Screen::PORTRAIT;
    fn init(_: &(), _: u32) -> Result<(), ConfigError> {
        Ok(())
    }
    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &(), _: &mut StateHasher) {}
    fn draw(_: &(), _: &mut DrawList) {}
    fn view(_: &()) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
}

#[test]
fn windows_open_at_the_screens_size() {
    assert_eq!(window_size(Upright::SCREEN), [405, 720]);
    assert_eq!(window_min_size(Upright::SCREEN), [320, 568]);
    assert_eq!(window_size(Plain::SCREEN), [1280, 720]);
    assert_eq!(window_min_size(Plain::SCREEN), [568, 320]);
}

#[test]
fn the_setup_reorders_and_clamps_the_insets() {
    // An iPhone at 3x: 177 pixels at the top, 102 at the bottom, read as (top, bottom, left, right).
    let setup = screen_setup::<Upright>([1179, 2556], [177, 102, 0, 0], true);
    assert_eq!(
        setup,
        ScreenSetup {
            screen: Screen::PORTRAIT,
            insets: [0, 177, 0, 102],
            phone: true
        }
    );
    assert_eq!(setup.place([1179, 2556]).rect, [0, 358, 1179, 2096]);
    let desk = screen_setup::<Upright>([1280, 720], [0; 4], false);
    assert_eq!(desk.place([1280, 720]).rect, [437, 0, 405, 720]);
    let huge = screen_setup::<Upright>([100, 50], [900, 900, 900, 900], true);
    assert_eq!(huge.insets, [100, 50, 100, 50]);
    let plain = screen_setup::<Plain>([1280, 720], [0; 4], false);
    assert_eq!(
        plain,
        ScreenSetup::default(),
        "a landscape game on the desktop is the default setup"
    );
}

#[test]
fn the_shell_refuses_screens_other_than_landscape() {
    assert_eq!(shell_screen_check::<Plain>(), Ok(()));
    let err = shell_screen_check::<Upright>().unwrap_err();
    assert!(
        err.contains("upright") && err.contains("720 by 1280") && err.contains("--shell"),
        "{err}"
    );
}
