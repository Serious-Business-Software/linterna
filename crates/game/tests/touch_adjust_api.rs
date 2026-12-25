//! Which games let a player adjust the touch controls, and how a game asks for the screen that does it (TC-7).

use game::platform::TouchMode;
use game::session::Session;
use game::shell::Shell;
use game::touch_controls::ADJUST_TOUCH;
use game::{ConfigError, Game, Inputs, StateHasher, TickCtx};

/// A game of touch mode `MODE` (0 `Controls`, 1 `DualControls`), whose player may adjust its controls as by default.
struct Plain<const MODE: u8>;

const fn mode(n: u8) -> TouchMode {
    match n {
        0 => TouchMode::Controls,
        _ => TouchMode::DualControls,
    }
}

impl<const MODE: u8> Game for Plain<MODE> {
    type Config = ();
    type State = u32;
    const NAME: &'static str = "Plain";
    const TICK_RATE: u32 = 60;
    const TOUCH: TouchMode = mode(MODE);
    fn init(_: &(), _: u32) -> Result<u32, ConfigError> {
        Ok(0)
    }
    /// Asks for the screen on the second tick.
    fn tick(state: &mut u32, _: &Inputs, ctx: &mut TickCtx) {
        *state += 1;
        if *state == 2 {
            ctx.adjust_touch_controls();
        }
    }
    fn hash(state: &u32, h: &mut StateHasher) {
        h.write_u32(*state);
    }
}

/// A game that draws its own buttons where the player puts them.
struct Follows;

impl Game for Follows {
    type Config = ();
    type State = ();
    const NAME: &'static str = "Follows";
    const TICK_RATE: u32 = 60;
    const TOUCH: TouchMode = TouchMode::DualControls;
    const TOUCH_ADJUST: bool = true;
    fn init(_: &(), _: u32) -> Result<(), ConfigError> {
        Ok(())
    }
    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &(), _: &mut StateHasher) {}
}

fn adjusts<G: Game>() -> bool {
    G::TOUCH_ADJUST
}

#[test]
fn only_the_engines_own_controls_are_adjustable_by_default() {
    assert!(adjusts::<Plain<0>>());
    assert!(!adjusts::<Plain<1>>(), "its art would stay behind");
    assert!(adjusts::<Follows>());
}

#[test]
fn a_shell_says_what_its_game_says() {
    assert!(adjusts::<Shell<Plain<0>>>());
    assert!(!adjusts::<Shell<Plain<1>>>());
    assert!(adjusts::<Shell<Follows>>());
}

#[test]
fn a_request_is_an_event_of_its_tick_only() {
    let mut session = Session::<Plain<0>>::new((), 1, 60).expect("no config to refuse");
    let mut asked = Vec::new();
    for _ in 0..3 {
        session.step(&Inputs::default());
        let events = session.events();
        asked.push(events.iter().any(|event| event.kind == ADJUST_TOUCH));
    }
    assert_eq!(asked, [false, true, false]);
}
