//! `Game::in_play`: a game says when it is on a screen of its own, and `Shell` when it is on one of its.

use game::session::Session;
use game::{ConfigError, Game, Inputs, Shell, ShellPhase, StateHasher, TickCtx, buttons};

/// Its own menu is open while the first player holds the action button.
struct Menu;

impl Game for Menu {
    type Config = u32;
    type State = bool;
    const NAME: &'static str = "Menu";
    const TICK_RATE: u32 = 60;

    fn init(_: &u32, _: u32) -> Result<bool, ConfigError> {
        Ok(false)
    }

    fn tick(open: &mut bool, inputs: &Inputs, _: &mut TickCtx) {
        *open = inputs.players[0].buttons & buttons::ACTION != 0;
    }

    fn hash(open: &bool, h: &mut StateHasher) {
        h.write_u32(u32::from(*open));
    }

    fn in_play(open: &bool) -> bool {
        !open
    }
}

/// Says nothing about its screens.
struct Plain;

impl Game for Plain {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "Plain";
    const TICK_RATE: u32 = 60;

    fn init(_: &u32, _: u32) -> Result<u32, ConfigError> {
        Ok(0)
    }

    fn tick(ticks: &mut u32, _: &Inputs, _: &mut TickCtx) {
        *ticks += 1;
    }

    fn hash(ticks: &u32, h: &mut StateHasher) {
        h.write_u32(*ticks);
    }
}

fn hold(buttons: u16) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].buttons = buttons;
    inputs
}

#[test]
fn a_game_that_says_nothing_is_always_in_play() {
    assert!(Plain::in_play(&0));
}

#[test]
fn a_shell_is_in_play_only_while_its_game_is() {
    let mut shell = Session::<Shell<Menu>>::new(0, 1, 60).unwrap();
    let in_play = |s: &Session<Shell<Menu>>| Shell::<Menu>::in_play(s.state());
    assert_eq!(shell.state().phase(), ShellPhase::Title);
    assert!(!in_play(&shell), "the title screen is not play");
    shell.step(&hold(buttons::START));
    shell.step(&Inputs::default());
    assert_eq!(shell.state().phase(), ShellPhase::Playing);
    assert!(in_play(&shell));
    shell.step(&hold(buttons::ACTION));
    assert!(!in_play(&shell), "the game's own menu is not play");
    shell.step(&Inputs::default());
    assert!(in_play(&shell));
    shell.step(&hold(buttons::START));
    assert_eq!(shell.state().phase(), ShellPhase::Paused);
    assert!(!in_play(&shell), "a pause is not play");
}
