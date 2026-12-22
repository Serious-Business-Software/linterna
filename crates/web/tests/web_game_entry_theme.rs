//! A browser game's entry carries the function that builds its UI theme.

use fixed::Fx;
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View, WorldPos};
use web::GameEntry;

struct DummyGame;

impl Game for DummyGame {
    type Config = ();
    type State = ();
    const NAME: &'static str = "dummy_themed_entry";
    const TICK_RATE: u32 = 30;
    fn init(_: &(), _: u32) -> Result<(), ConfigError> {
        Ok(())
    }
    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &(), _: &mut StateHasher) {}
    fn draw(_: &(), _: &mut DrawList) {}
    fn view(_: &()) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(4),
        }
    }
}

fn theme() -> ui::Theme {
    ui::Theme::default()
}

#[test]
fn a_game_entry_keeps_its_theme_and_has_none_by_default() {
    let plain = GameEntry::new::<DummyGame>("plain", "{}");
    assert!(plain.own_ui_theme().is_none());
    let themed = plain.ui_theme(theme).checkpoint(9).unattended();
    let build = themed.own_ui_theme().expect("the theme stays on the entry");
    assert!(std::ptr::fn_addr_eq(build, theme as fn() -> ui::Theme));
    build();
}
