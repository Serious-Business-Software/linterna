//! `Game::ONE_BIT` is off unless a game asks, and a shell passes its game's on.

use game::one_bit::{OneBit, Tone};
use game::{ConfigError, Game, Inputs, Screen, Shell, StateHasher, TickCtx};

struct Plain;
struct Inky;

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
}

impl Game for Inky {
    type Config = ();
    type State = ();
    const NAME: &'static str = "inky";
    const TICK_RATE: u32 = 30;
    const SCREEN: Screen = Screen::new(400, 240);
    const ONE_BIT: Option<OneBit> = Some(OneBit::PATTERN);
    fn init(_: &(), _: u32) -> Result<(), ConfigError> {
        Ok(())
    }
    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &(), _: &mut StateHasher) {}
}

#[test]
fn a_game_is_in_colour_unless_it_asks() {
    assert_eq!(Plain::ONE_BIT, None);
    assert_eq!(<Shell<Plain> as Game>::ONE_BIT, None);
    assert_eq!(Inky::ONE_BIT, Some(OneBit::PATTERN));
    assert_eq!(<Shell<Inky> as Game>::ONE_BIT, Some(OneBit::PATTERN));
    assert_eq!(OneBit::THRESHOLD.tone, Tone::Threshold(128));
}
