//! A finger that was down when a `Shell` menu closed is not the game's until it lifts (PH-8), and a game without
//! fingers keeps its hashes.

use game::platform::TouchMode;
use game::replay::{load_game_replay, verify};
use game::session::Session;
use game::{ConfigError, Finger, Game, Inputs, Shell, ShellPhase, StateHasher, TickCtx, buttons};

/// Keeps the fingers it was given last.
struct Hands;

impl Game for Hands {
    type Config = ();
    type State = [Option<Finger>; 5];
    const NAME: &'static str = "hands";
    const TICK_RATE: u32 = 60;
    const TOUCH: TouchMode = TouchMode::Fingers;

    fn init(_: &(), _: u32) -> Result<Self::State, ConfigError> {
        Ok([None; 5])
    }

    fn tick(state: &mut Self::State, inputs: &Inputs, _: &mut TickCtx) {
        *state = inputs.fingers;
    }

    fn hash(state: &Self::State, h: &mut StateHasher) {
        h.write_u32(state.iter().flatten().count() as u32);
    }
}

fn down(places: &[usize]) -> Inputs {
    let mut inputs = Inputs::default();
    for &place in places {
        inputs.fingers[place] = Some(Finger { pos: [10, 20] });
    }
    inputs
}

fn press(button: u16, places: &[usize]) -> Inputs {
    let mut inputs = down(places);
    inputs.players[0].buttons = button;
    inputs
}

fn seen(session: &Session<Shell<Hands>>) -> Vec<usize> {
    let fingers = session.state().inner();
    (0..5).filter(|&place| fingers[place].is_some()).collect()
}

/// A run that is being played, with no finger down.
fn playing() -> Session<Shell<Hands>> {
    let mut session = Session::<Shell<Hands>>::new((), 1, 5).unwrap();
    session.step(&press(buttons::START, &[]));
    session.step(&Inputs::default());
    assert_eq!(session.state().phase(), ShellPhase::Playing);
    session
}

#[test]
fn a_finger_held_when_the_title_closes_waits_until_it_lifts() {
    let mut session = Session::<Shell<Hands>>::new((), 1, 5).unwrap();
    session.step(&press(buttons::START, &[0]));
    assert_eq!(session.state().phase(), ShellPhase::Playing);
    session.step(&down(&[0, 1]));
    assert_eq!(
        seen(&session),
        [1],
        "a finger that landed later is the game's"
    );
    session.step(&down(&[1]));
    session.step(&down(&[0, 1]));
    assert_eq!(seen(&session), [0, 1]);
}

#[test]
fn a_finger_held_through_a_pause_is_lifted_for_the_game() {
    let mut session = playing();
    session.step(&down(&[2]));
    assert_eq!(seen(&session), [2]);
    session.step(&press(buttons::BACK, &[2]));
    assert_eq!(session.state().phase(), ShellPhase::Paused);
    session.step(&down(&[2]));
    session.step(&press(buttons::BACK, &[2]));
    assert_eq!(session.state().phase(), ShellPhase::Playing);
    session.step(&down(&[2]));
    assert!(seen(&session).is_empty());
}

#[test]
fn the_hash_tells_a_hidden_finger_and_nothing_else() {
    let hash_after = |held: &[usize]| {
        let mut session = Session::<Shell<Hands>>::new((), 1, 5).unwrap();
        session.step(&press(buttons::START, held));
        let closed = session.hash();
        session.step(&Inputs::default());
        (closed, session.hash())
    };
    let (none, none_later) = hash_after(&[]);
    let (one, one_later) = hash_after(&[0]);
    let (other, _) = hash_after(&[1]);
    assert_ne!(none, one);
    assert_ne!(one, other);
    assert_eq!(none_later, one_later, "it lifted, so nothing is left of it");
}

#[test]
fn a_run_watched_again_hides_the_same_finger() {
    let mut session = Session::<Shell<Hands>>::new((), 1, 5).unwrap();
    session.step(&press(buttons::START, &[0]));
    session.step(&down(&[0, 3]));
    let replay = load_game_replay(&serde_json::to_string(&session.record()).unwrap()).unwrap();
    assert_eq!(verify::<Shell<Hands>>(&replay).unwrap(), None);
}
