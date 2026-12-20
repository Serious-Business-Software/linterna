use game::launch::{Capabilities, END_SESSION, LaunchContext, LocalDate, Microphone, PROFILE};
use game::replay::{GAME_REPLAY_LAUNCH_VERSION, GAME_REPLAY_VERSION, verify};
use game::session::{Session, SessionError};
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View, buttons};
use serde::Serialize;

/// A game that keeps what its launch context said and counts saves in its profile.
struct Daily;

#[derive(Clone, Serialize)]
struct DailyState {
    launched: bool,
    day: u32,
    entry: u32,
    mic: bool,
    saves: u32,
    ticks: u32,
}

impl Game for Daily {
    type Config = u32;
    type State = DailyState;
    const NAME: &'static str = "daily";
    const TICK_RATE: u32 = 60;
    const LAUNCH_CONTEXT: bool = true;
    const BACKGROUND_RESTART_SECS: u32 = 60;

    fn init(config: &u32, seed: u32) -> Result<DailyState, ConfigError> {
        let mut state = Daily::init_launched(config, seed, &LaunchContext::default())?;
        state.launched = false;
        Ok(state)
    }

    fn init_launched(_: &u32, _: u32, launch: &LaunchContext) -> Result<DailyState, ConfigError> {
        let saves = launch
            .profile_as::<u32>()
            .map_err(|problem| ConfigError::Invalid {
                field: "profile".into(),
                problem,
            })?;
        Ok(DailyState {
            launched: true,
            day: launch.date.map_or(0, LocalDate::yyyymmdd),
            entry: launch.entry,
            mic: launch.capabilities.microphone_usable(),
            saves: saves.unwrap_or(0),
            ticks: 0,
        })
    }

    fn tick(state: &mut DailyState, inputs: &Inputs, ctx: &mut TickCtx) {
        state.ticks += 1;
        if inputs.players[0].buttons & buttons::ACTION != 0 {
            state.saves += 1;
            ctx.save_profile();
        }
        if inputs.players[0].buttons & buttons::START != 0 {
            ctx.end_session(7);
        }
    }

    fn hash(state: &DailyState, h: &mut StateHasher) {
        for v in [state.day, state.entry, state.saves, state.ticks] {
            h.write_u32(v);
        }
        h.write_u32(u32::from(state.mic) | u32::from(state.launched) << 1);
    }

    fn draw(_: &DailyState, _: &mut DrawList) {}

    fn view(_: &DailyState) -> View {
        View {
            center: game::WorldPos::default(),
            half_height: game::Fx::ONE,
        }
    }

    fn profile(state: &DailyState) -> Option<serde_json::Value> {
        Some(serde_json::json!(state.saves))
    }

    fn restartable(state: &DailyState) -> bool {
        state.ticks.is_multiple_of(2)
    }
}

/// A game that implements none of the launch items.
struct Plain;

impl Game for Plain {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "plain";
    const TICK_RATE: u32 = 60;

    fn init(config: &u32, seed: u32) -> Result<u32, ConfigError> {
        Ok(config + seed)
    }

    fn tick(state: &mut u32, _: &Inputs, _: &mut TickCtx) {
        *state += 1;
    }

    fn hash(state: &u32, h: &mut StateHasher) {
        h.write_u32(*state);
    }

    fn draw(_: &u32, _: &mut DrawList) {}

    fn view(_: &u32) -> View {
        View {
            center: game::WorldPos::default(),
            half_height: game::Fx::ONE,
        }
    }
}

fn context() -> LaunchContext {
    LaunchContext {
        date: LocalDate::new(2026, 12, 12),
        capabilities: Capabilities {
            microphone: Microphone::Granted,
            ..Capabilities::none()
        },
        entry: 2,
        profile: Some(serde_json::json!(5)),
        saves: Vec::new(),
    }
}

fn press(button: u16) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].buttons = button;
    inputs
}

#[test]
fn a_launched_session_reads_its_context_and_records_it() {
    let mut session = Session::<Daily>::launched(0, 9, context(), 4).unwrap();
    let state = session.state();
    assert!(state.launched);
    assert_eq!((state.day, state.entry, state.saves), (20_261_212, 2, 5));
    assert!(state.mic);
    assert_eq!(session.launch(), Some(&context()));
    for inputs in [press(0), press(buttons::ACTION), press(buttons::START)] {
        session.step(&inputs);
    }
    let replay = session.record();
    assert_eq!(replay.version, GAME_REPLAY_LAUNCH_VERSION);
    assert_eq!(replay.launch, Some(context()));
    assert_eq!(verify::<Daily>(&replay).unwrap(), None);
    let json = serde_json::to_string(&replay).unwrap();
    let back = game::replay::load_game_replay(&json).unwrap();
    assert_eq!(back, replay);
    let mut rebuilt = Session::<Daily>::from_replay(&back, 4).unwrap();
    assert_eq!(rebuilt.launch(), Some(&context()));
    for inputs in &back.inputs {
        rebuilt.step(inputs);
    }
    assert_eq!(rebuilt.hash(), session.hash());
    let fresh = session.relaunched(None).unwrap();
    assert_eq!((fresh.tick_index(), fresh.launch()), (0, None));
    assert!(!fresh.state().launched);
}

#[test]
fn the_helpers_emit_the_launch_events() {
    let mut session = Session::<Daily>::launched(0, 9, context(), 4).unwrap();
    session.step(&press(buttons::ACTION | buttons::START));
    let kinds: Vec<_> = session.events().iter().map(|e| (e.kind, e.id)).collect();
    assert_eq!(kinds, vec![(PROFILE, 0), (END_SESSION, 7)]);
    assert_eq!(Daily::profile(session.state()), Some(serde_json::json!(6)));
}

#[test]
fn a_session_without_a_context_records_version_1_with_no_launch_key() {
    let mut session = Session::<Daily>::new(0, 9, 4).unwrap();
    session.step(&press(buttons::ACTION));
    assert!(!session.state().launched);
    let replay = session.record();
    assert_eq!(replay.version, GAME_REPLAY_VERSION);
    let json = serde_json::to_value(&replay).unwrap();
    assert!(json.get("launch").is_none(), "{json}");
    assert_eq!(verify::<Daily>(&replay).unwrap(), None);
}

#[test]
fn mismatched_versions_unknown_fields_and_bad_dates_are_refused() {
    let mut session = Session::<Daily>::launched(0, 9, context(), 4).unwrap();
    session.step(&press(0));
    let mut replay = session.record();
    replay.version = GAME_REPLAY_VERSION;
    assert!(matches!(
        verify::<Daily>(&replay),
        Err(SessionError::Version(1))
    ));
    assert!(matches!(
        Session::<Daily>::from_replay(&replay, 4),
        Err(SessionError::Version(1))
    ));
    replay.version = GAME_REPLAY_LAUNCH_VERSION;
    replay.launch = None;
    assert!(matches!(
        verify::<Daily>(&replay),
        Err(SessionError::Version(2))
    ));
    let mut json = serde_json::to_value(session.record()).unwrap();
    json["launch"]["weather"] = serde_json::json!("rain");
    assert!(game::replay::load_game_replay(&json.to_string()).is_err());
    let mut json = serde_json::to_value(session.record()).unwrap();
    json["launch"]["date"]["day"] = serde_json::json!(31);
    json["launch"]["date"]["month"] = serde_json::json!(11);
    assert!(game::replay::load_game_replay(&json.to_string()).is_err());
    let mut other = session.record();
    other.game = "plain".into();
    assert!(matches!(
        Session::<Daily>::from_replay(&other, 4),
        Err(SessionError::WrongGame { .. })
    ));
}

#[test]
fn a_null_profile_is_no_profile() {
    let launch = LaunchContext {
        profile: Some(serde_json::Value::Null),
        ..context()
    };
    let mut session = Session::<Daily>::launched(0, 9, launch, 4).unwrap();
    assert_eq!(session.launch().and_then(|l| l.profile.clone()), None);
    assert_eq!(session.state().saves, 0);
    session.step(&press(0));
    assert_eq!(verify::<Daily>(&session.record()).unwrap(), None);
}

#[test]
fn a_profile_the_game_cannot_read_fails_the_session() {
    let launch = LaunchContext {
        profile: Some(serde_json::json!("five")),
        ..context()
    };
    let json = serde_json::to_value(0u32).unwrap();
    let made = Session::<Daily>::from_json_launched(json, 9, Some(launch), 4);
    assert!(matches!(made, Err(SessionError::Config(_))));
}

#[test]
fn games_without_launch_items_keep_the_defaults() {
    const { assert!(!Plain::LAUNCH_CONTEXT) };
    assert_eq!(Plain::BACKGROUND_RESTART_SECS, 1800);
    let launched = Session::<Plain>::launched(3, 4, context(), 4).unwrap();
    assert_eq!(*launched.state(), 7);
    assert_eq!(Plain::profile(launched.state()), None);
    assert!(!Plain::restartable(launched.state()));
    let saved = serde_json::json!({"any": [1, 2]});
    assert_eq!(Plain::read_profile(saved.clone()), Ok(saved));
}
