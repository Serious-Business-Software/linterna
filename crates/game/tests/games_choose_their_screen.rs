//! E5: `Game::SCREEN` defaults to the landscape screen, `Shell` forwards it, and a plain draw context knows no view.

use game::progress::DrawCtx;
use game::{
    ConfigError, DrawList, Fx, Game, Inputs, Screen, Shell, StateHasher, TickCtx, View, WorldPos,
};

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
fn the_default_screen_is_landscape() {
    assert_eq!(Plain::SCREEN, Screen::LANDSCAPE);
    assert_eq!(<Shell<Plain> as Game>::SCREEN, Screen::LANDSCAPE);
}

#[test]
fn shell_forwards_a_chosen_screen() {
    assert_eq!(Upright::SCREEN, Screen::PORTRAIT);
    assert_eq!(<Shell<Upright> as Game>::SCREEN, Screen::PORTRAIT);
}

#[test]
fn a_plain_context_knows_no_screen_view() {
    assert_eq!(DrawCtx::plain().screen, None);
}
