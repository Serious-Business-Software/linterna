use linterna::bindings::{Action, InputSource};
use linterna::game::{Shell, ShellPhase};
use linterna::prelude::*;

struct Demo<const MODE: u8>;

impl<const MODE: u8> Game for Demo<MODE> {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "shell-demo";
    const TICK_RATE: u32 = 60;
    const SCREEN: Screen = match MODE {
        1 => Screen::PORTRAIT,
        2 => Screen::LANDSCAPE.bleed(true),
        _ => Screen::LANDSCAPE,
    };

    fn init(config: &u32, seed: u32) -> Result<u32, ConfigError> {
        Ok(config + seed)
    }

    fn tick(state: &mut u32, _: &Inputs, _: &mut TickCtx) {
        *state += 1;
    }

    fn hash(state: &u32, hash: &mut StateHasher) {
        hash.write_u32(*state);
    }

    fn draw(_: &u32, _: &mut DrawList) {}
}

#[test]
fn the_facade_builder_starts_in_the_shell_and_keeps_custom_bindings() {
    let play: linterna::Play<Shell<Demo<0>>> = linterna::play_shell::<Demo<0>>(7)
        .unwrap()
        .seed(13)
        .bind(0, Action::Back, "key:KeyQ");
    let bindings = play.action_map().unwrap();
    for key in ["key:Backspace", "key:KeyQ", "key:Escape"] {
        assert!(
            bindings
                .sources(0, Action::Back)
                .contains(&InputSource::parse(key).unwrap())
        );
    }

    let mut session = play.session().unwrap();
    assert_eq!(session.state().phase(), ShellPhase::Title);
    assert_eq!(*session.state().inner(), 20);

    let mut inputs = Inputs::default();
    inputs.players[0].buttons = buttons::START;
    session.step(&inputs);
    assert_eq!(session.state().phase(), ShellPhase::Playing);
    session.step(&Inputs::default());
    assert_eq!(*session.state().inner(), 21);

    inputs.players[0].buttons = buttons::BACK;
    session.step(&inputs);
    assert_eq!(session.state().phase(), ShellPhase::Paused);
    assert_eq!(*session.state().inner(), 21);
}

#[test]
fn the_facade_rejects_a_portrait_shell_before_startup() {
    let Err(error) = linterna::play_shell::<Demo<1>>(7) else {
        panic!("portrait games cannot use the Shell builder");
    };
    let text = error.to_string();
    assert!(text.contains("shell-demo"), "{text}");
    assert!(text.contains("1280 by 720"), "{text}");
}

#[test]
fn a_custom_landscape_screen_error_names_the_required_screen_and_rust_alternative() {
    let Err(error) = linterna::play_shell::<Demo<2>>(7) else {
        panic!("the shell requires the default landscape screen");
    };
    let text = error.to_string();
    assert!(text.contains("Screen::LANDSCAPE"), "{text}");
    assert!(text.contains("linterna::play"), "{text}");
}
