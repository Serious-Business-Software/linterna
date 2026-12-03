use game::session::Session;
use game::{Game, Shell, ShellPhase, buttons};
use pong::{Pong, PongConfig};
use render::draw_list::camera_for_view;
use runtime::bindings::{ActionMap, PadButton};
use runtime::game_runner::shell_bindings;
use runtime::input_state::InputState;
use winit::keyboard::KeyCode;

#[test]
fn keyboard_confirm_starts_and_escape_pauses_shell_play() {
    let mut session = Session::<Shell<Pong>>::new(PongConfig::default(), 1, 10).unwrap();
    let original_bindings = ActionMap::default();
    let mut unwrapped = InputState::new(original_bindings.clone());
    let mut keyboard = InputState::new(shell_bindings(original_bindings).unwrap());
    let camera = camera_for_view(&Shell::<Pong>::view(session.state()), 16.0 / 9.0);
    let take = |input: &mut InputState, session: &Session<Shell<Pong>>| {
        input.take_tick_inputs_in(
            &camera,
            [1280, 720],
            Shell::<Pong>::mouse_space(session.state()),
        )
    };

    keyboard.set_key(KeyCode::Space, true);
    session.step(&take(&mut keyboard, &session));
    assert_eq!(session.state().phase(), ShellPhase::Playing);
    keyboard.set_key(KeyCode::Space, false);
    keyboard.set_key(KeyCode::Escape, true);
    unwrapped.set_key(KeyCode::Escape, true);
    assert_eq!(
        take(&mut unwrapped, &session).players[0].buttons & buttons::BACK,
        0
    );
    session.step(&take(&mut keyboard, &session));
    assert_eq!(session.state().phase(), ShellPhase::Paused);

    keyboard.set_key(KeyCode::Escape, false);
    keyboard.set_key(KeyCode::KeyS, true);
    session.step(&take(&mut keyboard, &session));
    keyboard.set_key(KeyCode::KeyS, false);
    keyboard.set_key(KeyCode::Space, true);
    session.step(&take(&mut keyboard, &session));
    assert_eq!(session.state().phase(), ShellPhase::Settings);
    keyboard.set_key(KeyCode::Escape, true);
    session.step(&take(&mut keyboard, &session));
    assert_eq!(session.state().phase(), ShellPhase::Paused);
}

#[test]
fn gamepad_start_activates_play_and_pauses_on_its_next_press() {
    let mut session = Session::<Shell<Pong>>::new(PongConfig::default(), 1, 10).unwrap();
    let mut pad = InputState::new(shell_bindings(ActionMap::default()).unwrap());
    let camera = camera_for_view(&Shell::<Pong>::view(session.state()), 16.0 / 9.0);

    for (down, phase) in [
        (true, ShellPhase::Playing),
        (false, ShellPhase::Playing),
        (true, ShellPhase::Paused),
    ] {
        pad.set_pad_button(0, PadButton::Start, down);
        let inputs = pad.take_tick_inputs_in(
            &camera,
            [1280, 720],
            Shell::<Pong>::mouse_space(session.state()),
        );
        session.step(&inputs);
        assert_eq!(session.state().phase(), phase);
    }
}
