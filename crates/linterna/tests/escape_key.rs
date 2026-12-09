//! A game built on the facade owns Escape with one line, `const ESCAPE: EscapeKey = EscapeKey::Back;`, and the
//! bindings `linterna::play` reports then carry Escape on player one's Back.

use linterna::bindings::{Action, ActionMap, InputSource};
use linterna::prelude::*;

struct Paused;

impl Game for Paused {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "paused";
    const TICK_RATE: u32 = 60;
    const ESCAPE: EscapeKey = EscapeKey::Back;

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
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(10),
        }
    }
}

#[test]
fn a_game_that_owns_escape_plays_with_escape_as_back() {
    let escape = InputSource::parse("key:Escape").unwrap();
    let map = linterna::play::<Paused>(0).action_map().unwrap();
    assert!(map.sources(0, Action::Back).contains(&escape));
    let backspace = InputSource::parse("key:Backspace").unwrap();
    assert!(map.sources(0, Action::Back).contains(&backspace));
}

#[test]
fn custom_bindings_keep_escape_as_back_too() {
    let escape = InputSource::parse("key:Escape").unwrap();
    let mut custom = ActionMap::default();
    custom
        .rebind(
            0,
            Action::Back,
            vec![InputSource::parse("key:KeyQ").unwrap()],
        )
        .unwrap();
    let map = linterna::play::<Paused>(0)
        .bindings(custom)
        .action_map()
        .unwrap();
    assert_eq!(
        map.sources(0, Action::Back),
        [InputSource::parse("key:KeyQ").unwrap(), escape]
    );
}
