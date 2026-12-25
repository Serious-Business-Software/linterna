//! A game that announces its own achievements turns the runners' toast off with `Game::ACHIEVEMENT_TOASTS`, and other
//! messages still show.

use game::progress::Achievement;
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use runtime::toast::Toasts;

static FIRST: Achievement = Achievement::new("first", "First", "Do it once.");

/// A game that leaves the setting alone.
struct Plain;

impl Game for Plain {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "toasts";
    const TICK_RATE: u32 = 60;

    fn init(config: &u32, _seed: u32) -> Result<u32, ConfigError> {
        Ok(*config)
    }
    fn tick(_: &mut u32, _: &Inputs, _: &mut TickCtx) {}
    fn hash(state: &u32, h: &mut StateHasher) {
        h.write_u32(*state);
    }
    fn draw(_: &u32, _: &mut DrawList) {}
    fn view(_: &u32) -> View {
        View {
            center: fixed::WorldPos::default(),
            half_height: fixed::Fx::ONE,
        }
    }
}

/// A game that draws its own banner.
struct OwnBanner;

impl Game for OwnBanner {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "toasts";
    const TICK_RATE: u32 = 60;
    const ACHIEVEMENT_TOASTS: bool = false;

    fn init(config: &u32, _seed: u32) -> Result<u32, ConfigError> {
        Ok(*config)
    }
    fn tick(_: &mut u32, _: &Inputs, _: &mut TickCtx) {}
    fn hash(state: &u32, h: &mut StateHasher) {
        h.write_u32(*state);
    }
    fn draw(_: &u32, _: &mut DrawList) {}
    fn view(_: &u32) -> View {
        View {
            center: fixed::WorldPos::default(),
            half_height: fixed::Fx::ONE,
        }
    }
}

#[test]
fn a_game_with_its_own_banner_gets_no_achievement_toast() {
    let mut toasts = Toasts::default();
    toasts.push_unlocked::<OwnBanner>([&FIRST]);
    assert!(!toasts.is_shown());
    toasts.push_message("Saved", "Slot 1");
    assert!(toasts.is_shown());

    let mut toasts = Toasts::default();
    toasts.push_unlocked::<Plain>([&FIRST]);
    assert_eq!(toasts.current().map(|a| a.id), Some("first"));
}
