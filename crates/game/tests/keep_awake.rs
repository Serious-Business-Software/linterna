//! `Game::KEEP_AWAKE`: a phone's screen stays on for a game that is played without touching it.

use game::{ConfigError, DrawList, Fx, Game, Inputs, Shell, StateHasher, TickCtx, View, WorldPos};

struct Played<const MOTION: bool, const FACE: bool>;

impl<const MOTION: bool, const FACE: bool> Game for Played<MOTION, FACE> {
    type Config = ();
    type State = ();
    const NAME: &'static str = "played";
    const TICK_RATE: u32 = 60;
    const MOTION: bool = MOTION;
    const FACE: bool = FACE;
    fn init(_: &(), _: u32) -> Result<(), ConfigError> {
        Ok(())
    }
    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &(), _: &mut StateHasher) {}
    fn draw(_: &(), _: &mut DrawList) {}
    fn view(_: &()) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(10),
        }
    }
}

#[test]
fn a_game_played_without_touches_keeps_the_screen_on() {
    type Touched = Played<false, false>;
    type Tilted = Played<true, false>;
    type Watched = Played<false, true>;
    let kept = [Touched::KEEP_AWAKE, Tilted::KEEP_AWAKE, Watched::KEEP_AWAKE];
    assert_eq!(kept, [false, true, true]);
    let in_a_shell = [
        Shell::<Touched>::KEEP_AWAKE,
        Shell::<Tilted>::KEEP_AWAKE,
        Shell::<Watched>::KEEP_AWAKE,
    ];
    assert_eq!(in_a_shell, kept);
}
