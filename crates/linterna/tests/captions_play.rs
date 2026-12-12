//! QW-4b: sound captions are off unless a game's `Play` turns them on.

use linterna::prelude::*;

struct Quiet;

impl Game for Quiet {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "quiet";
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
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(10),
        }
    }
}

#[test]
fn captions_are_off_by_default_and_turn_on() {
    assert!(!linterna::play::<Quiet>(0).shows_captions());
    assert!(linterna::play::<Quiet>(0).captions(true).shows_captions());
    assert!(
        !linterna::play::<Quiet>(0)
            .captions(true)
            .captions(false)
            .shows_captions()
    );
}
