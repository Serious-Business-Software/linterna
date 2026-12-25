//! OT-3: `Game::retune` and `Game::TOOLS_KEY` with their defaults and their forwarding by `Shell`, and a session put
//! at a tick with a given state.

use game::launch::LaunchContext;
use game::save::{SaveFile, SaveGame};
use game::session::{Session, SessionError};
use game::{
    ConfigError, ContentSet, DrawList, Fx, Game, Inputs, Shell, ShellPhase, StateHasher, TickCtx,
    View, WorldPos, buttons,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// Moves by `speed` a tick. It refuses speed 0, and entry 9 needs a speed over 10. `TUNES` turns `retune` on.
struct Walker<const TUNES: bool>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Walk {
    speed: u32,
    at: u32,
}

impl<const TUNES: bool> Game for Walker<TUNES> {
    type Config = u32;
    type State = Walk;
    const NAME: &'static str = "walker";
    const TICK_RATE: u32 = 60;
    const LAUNCH_CONTEXT: bool = true;
    const TOOLS_KEY: bool = !TUNES;

    fn init(config: &u32, seed: u32) -> Result<Walk, ConfigError> {
        Self::init_launched(config, seed, &LaunchContext::default())
    }

    fn init_launched(speed: &u32, _: u32, l: &LaunchContext) -> Result<Walk, ConfigError> {
        ConfigError::range("speed", *speed, if l.entry == 9 { 11 } else { 1 }, 100)?;
        Ok(Walk {
            speed: *speed,
            at: 0,
        })
    }

    fn retune(state: &mut Walk, speed: &u32) -> bool {
        if TUNES {
            state.speed = *speed;
        }
        TUNES
    }

    fn tick(state: &mut Walk, _: &Inputs, _: &mut TickCtx) {
        state.at += state.speed;
    }

    fn hash(state: &Walk, h: &mut StateHasher) {
        h.write_u32(state.speed);
        h.write_u32(state.at);
    }

    fn draw(_: &Walk, _: &mut DrawList) {}

    fn view(_: &Walk) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(9),
        }
    }
}

impl SaveGame for Walker<true> {}

/// A game that sets neither.
struct Plain;

impl Game for Plain {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "plain";
    const TICK_RATE: u32 = 60;

    fn init(config: &u32, _: u32) -> Result<u32, ConfigError> {
        Ok(*config)
    }

    fn tick(_: &mut u32, _: &Inputs, _: &mut TickCtx) {}

    fn hash(state: &u32, h: &mut StateHasher) {
        h.write_u32(*state);
    }
}

type Tuned = Walker<true>;
type Fixed = Walker<false>;

fn press(button: u16) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].buttons = button;
    inputs
}

fn tap<G: Game>(session: &mut Session<Shell<G>>, button: u16) {
    session.step(&press(button));
    session.step(&Inputs::default());
}

fn retuned(session: Session<Shell<Tuned>>, speed: u32) -> Session<Shell<Tuned>> {
    let mut state = session.state().clone();
    assert!(Shell::<Tuned>::retune(&mut state, &speed));
    Session::from_json(json!(speed), session.seed(), 60)
        .unwrap()
        .resumed_at(session.tick_index(), state)
}

#[test]
fn a_game_takes_no_tuning_and_leaves_f7_to_the_tools_unless_it_says_so() {
    let mut state = 3;
    assert!(!Plain::retune(&mut state, &5));
    assert_eq!(state, 3);
    const { assert!(Plain::TOOLS_KEY && Shell::<Plain>::TOOLS_KEY) };
    const { assert!(!Tuned::TOOLS_KEY && !Shell::<Tuned>::TOOLS_KEY) };
}

#[test]
fn a_shell_tunes_the_game_inside_it() {
    let mut session = Session::<Shell<Tuned>>::new(2, 7, 60).unwrap();
    tap(&mut session, buttons::START);
    assert_eq!(session.state().phase(), ShellPhase::Playing);
    let at = session.state().inner().at;
    let mut session = retuned(session, 5);
    assert_eq!(session.state().inner(), &Walk { speed: 5, at });
    session.step(&Inputs::default());
    assert_eq!(session.state().inner().at, at + 5);

    let mut fixed = Session::<Shell<Fixed>>::new(2, 7, 60).unwrap();
    fixed.step(&Inputs::default());
    let mut state = fixed.state().clone();
    assert!(!Shell::<Fixed>::retune(&mut state, &5));
}

#[test]
fn a_run_started_again_from_the_title_keeps_the_tuning() {
    let mut session = Session::<Shell<Tuned>>::new(2, 7, 60).unwrap();
    tap(&mut session, buttons::START);
    let mut session = retuned(session, 5);
    tap(&mut session, buttons::BACK);
    assert_eq!(session.state().phase(), ShellPhase::Paused);
    let up = {
        let mut i = Inputs::default();
        i.players[0].axis = [0, 1];
        i
    };
    session.step(&up);
    session.step(&Inputs::default());
    tap(&mut session, buttons::START);
    assert_eq!(session.state().phase(), ShellPhase::Title);
    assert_eq!(session.state().inner(), &Walk { speed: 5, at: 0 });
    assert_eq!(session.state().save().config, json!(5));
}

#[test]
fn a_session_put_at_a_tick_checks_its_config_with_the_launch_context() {
    let launch = LaunchContext {
        entry: 9,
        profile: Some(json!(1)),
        ..LaunchContext::default()
    };
    let open = |speed: u32| {
        let content = ContentSet::empty();
        Session::<Tuned>::from_json_in(json!(speed), 3, Some(launch.clone()), content, 60)
    };
    assert!(matches!(open(5), Err(SessionError::Config(_))));
    let mut played = open(20).unwrap();
    played.step(&Inputs::default());
    let state = Walk { speed: 30, at: 20 };
    let mut session = open(30).unwrap().resumed_at(1, state);
    assert_eq!((session.start_tick(), session.tick_index()), (1, 1));
    assert_eq!(session.launch().unwrap().entry, 9);
    assert_eq!(session.launch().unwrap().profile, None);
    session.step(&Inputs::default());
    assert_eq!(session.state().at, 50);

    let text = SaveFile::of(&session, 0).unwrap().to_json();
    let back = SaveFile::from_json(&text).unwrap();
    let back = back.into_session::<Tuned>(60).unwrap();
    assert_eq!(back.config_json(), &json!(30));
    assert_eq!(back.hash(), session.hash());
}

#[test]
fn a_state_given_at_tick_0_has_no_replay_either() {
    let fresh = Session::<Tuned>::new(2, 3, 60).unwrap();
    assert!(!fresh.is_resumed() && fresh.try_record().is_ok());
    let mut given = fresh.resumed_at(0, Walk { speed: 2, at: 77 });
    assert!(given.is_resumed() && given.clone().is_resumed());
    given.step(&Inputs::default());
    assert!(matches!(
        given.try_record(),
        Err(SessionError::Resumed { start: 0 })
    ));
}
