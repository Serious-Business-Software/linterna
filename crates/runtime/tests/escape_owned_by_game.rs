//! A game can own Escape: with `Game::ESCAPE` set to `EscapeKey::Back`, the desktop window does not quit on
//! Escape but presses player one's Back button, so the game can pause or go back. Games that leave the default
//! keep quitting on Escape, and the shell keeps using Escape as Back.

use fixed::{Fx, WorldPos};
use game::session::Session;
use game::{
    ConfigError, DrawList, EscapeKey, Game, Inputs, Shell, StateHasher, TickCtx, View, buttons,
};
use pong::Pong;
use render::draw_list::camera_for_view;
use runtime::bindings::{Action, ActionMap, InputSource};
use runtime::game_runner::{escape_quits, window_bindings};
use runtime::input_state::InputState;
use winit::keyboard::KeyCode;

/// Toggles `paused` each tick Back goes down.
struct Pauser;

#[derive(Clone, serde::Serialize)]
struct PauserState {
    paused: bool,
    back_was_down: bool,
}

impl Game for Pauser {
    type Config = u32;
    type State = PauserState;
    const NAME: &'static str = "pauser";
    const TICK_RATE: u32 = 60;
    const ESCAPE: EscapeKey = EscapeKey::Back;

    fn init(_: &u32, _: u32) -> Result<PauserState, ConfigError> {
        Ok(PauserState {
            paused: false,
            back_was_down: false,
        })
    }

    fn tick(state: &mut PauserState, inputs: &Inputs, _: &mut TickCtx) {
        let down = inputs.players[0].buttons & buttons::BACK != 0;
        if down && !state.back_was_down {
            state.paused = !state.paused;
        }
        state.back_was_down = down;
    }

    fn hash(state: &PauserState, h: &mut StateHasher) {
        h.write_u32(u32::from(state.paused));
    }

    fn draw(_: &PauserState, _: &mut DrawList) {}

    fn view(_: &PauserState) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(10),
        }
    }
}

fn escape() -> InputSource {
    InputSource::Key(KeyCode::Escape)
}

#[test]
fn games_quit_on_escape_unless_they_own_it() {
    assert_eq!(<Pong as Game>::ESCAPE, EscapeKey::Quits);
    assert!(escape_quits::<Pong>());
    assert!(!escape_quits::<Pauser>());
    assert!(!escape_quits::<Shell<Pong>>(), "the shell pauses on Escape");
}

#[test]
fn owning_escape_adds_it_to_player_one_back_and_nothing_else() {
    let defaults = ActionMap::default();
    assert_eq!(window_bindings::<Pong>(defaults.clone()).unwrap(), defaults);
    let owned = window_bindings::<Pauser>(defaults.clone()).unwrap();
    assert!(owned.sources(0, Action::Back).contains(&escape()));
    for source in defaults.sources(0, Action::Back) {
        assert!(owned.sources(0, Action::Back).contains(source));
    }
    assert!(!owned.sources(1, Action::Back).contains(&escape()));
    assert_eq!(
        window_bindings::<Pauser>(owned.clone()).unwrap(),
        owned,
        "adding it twice changes nothing"
    );
}

#[test]
fn escape_reaches_a_game_that_owns_it_as_back() {
    let mut session = Session::<Pauser>::new(0, 1, 10).unwrap();
    let mut keys = InputState::new(window_bindings::<Pauser>(ActionMap::default()).unwrap());
    let camera = camera_for_view(&Pauser::view(session.state()), 16.0 / 9.0);
    let mut press = |down: bool, session: &mut Session<Pauser>| {
        keys.set_key(KeyCode::Escape, down);
        let inputs = keys.take_tick_inputs_in(&camera, [1280, 720], game::Space::World);
        session.step(&inputs);
    };
    press(true, &mut session);
    assert!(session.state().paused, "Escape pauses");
    press(false, &mut session);
    press(true, &mut session);
    assert!(!session.state().paused, "and Escape again resumes");
}
