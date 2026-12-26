//! A game that sets `Game::SOCIAL` always hears how things stand, even where no platform is; one that does not has
//! no service and records what it always did.

use game::social::Social;
use game::{ConfigError, DrawList, Fx, Game, Inputs, StateHasher, TickCtx, View, WorldPos};
use runtime::services::services_for;

struct Asks<const YES: bool>;

impl<const YES: bool> Game for Asks<YES> {
    type Config = ();
    type State = Social;
    const NAME: &'static str = "asks";
    const TICK_RATE: u32 = 10;
    const SOCIAL: bool = YES;

    fn init(_: &(), _: u32) -> Result<Social, ConfigError> {
        Ok(Social::default())
    }

    fn tick(state: &mut Social, inputs: &Inputs, _: &mut TickCtx) {
        state.update(inputs);
    }

    fn hash(state: &Social, h: &mut StateHasher) {
        state.hash_into(h);
    }

    fn draw(_: &Social, _: &mut DrawList) {}

    fn view(_: &Social) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(9),
        }
    }
}

#[test]
fn only_a_game_that_asks_has_the_service() {
    assert!(services_for::<Asks<false>>(None).unwrap().is_none());
    let mut host = services_for::<Asks<true>>(None).unwrap().unwrap();
    assert!(host.has("social"));
    let mut social = Social::default();
    for now_ms in 0..20 {
        social.update(&Inputs {
            signal: host.next(now_ms),
            ..Inputs::default()
        });
    }
    assert!(social.ready() && !social.available() && !social.signed_in());
}
