//! LS-1: a save keeps the launch context its session started with (format version 2), without the profile, and
//! a loaded launched session plays on exactly as the original run.
use game::launch::{Capabilities, HostProfile, LaunchContext, LocalDate};
use game::replay::verify;
use game::save::{SAVE_FORMAT_VERSION, SaveError, SaveFile, SaveGame};
use game::session::Session;
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View, buttons};
use serde::{Deserialize, Serialize};

/// A launch game that keeps its profile (a count) in its state and saves it when asked.
struct Daily;

#[derive(Clone, Serialize, Deserialize)]
struct DailyState {
    day: u32,
    entry: u32,
    saves: u32,
    ticks: u32,
}

impl Game for Daily {
    type Config = u32;
    type State = DailyState;
    const NAME: &'static str = "daily";
    const TICK_RATE: u32 = 60;
    const LAUNCH_CONTEXT: bool = true;

    fn init(config: &u32, seed: u32) -> Result<DailyState, ConfigError> {
        Daily::init_launched(config, seed, &LaunchContext::default())
    }

    fn init_launched(_: &u32, _: u32, launch: &LaunchContext) -> Result<DailyState, ConfigError> {
        // Entry 99 is only ever launched with a profile, so a start from the saved context (which has none) shows.
        assert!(
            launch.entry != 99 || launch.profile.is_some(),
            "init_launched ran with the saved context"
        );
        let saves = launch.profile_as::<u32>().ok().flatten().unwrap_or(0);
        Ok(DailyState {
            day: launch.date.map_or(0, LocalDate::yyyymmdd),
            entry: launch.entry,
            saves,
            ticks: 0,
        })
    }

    fn tick(state: &mut DailyState, inputs: &Inputs, ctx: &mut TickCtx) {
        state.ticks += 1 + ctx.rand(0, 0) % 3;
        if inputs.players[0].buttons & buttons::ACTION != 0 {
            state.saves += 1;
            ctx.save_profile();
        }
    }

    fn hash(state: &DailyState, h: &mut StateHasher) {
        for v in [state.day, state.entry, state.saves, state.ticks] {
            h.write_u32(v);
        }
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
}

impl SaveGame for Daily {}

fn context() -> LaunchContext {
    LaunchContext {
        date: LocalDate::new(2026, 12, 13),
        capabilities: Capabilities::none(),
        entry: 99,
        profile: Some(serde_json::json!(4)),
        saves: Vec::new(),
    }
}

fn input_at(t: u32) -> Inputs {
    let mut inputs = Inputs::default();
    if t % 7 == 3 {
        inputs.players[0].buttons = buttons::ACTION;
    }
    inputs
}

fn played(launch: Option<LaunchContext>, ticks: u32) -> Session<Daily> {
    let mut session =
        Session::<Daily>::from_json_launched(serde_json::json!(1), 5, launch, 8).unwrap();
    for t in 0..ticks {
        session.step(&input_at(t));
    }
    session
}

#[test]
fn a_launched_save_keeps_its_context_without_the_profile_and_plays_on_identically() {
    let original = played(Some(context()), 40);
    let hashes: Vec<String> = original.record().hashes;
    assert!(verify::<Daily>(&original.record()).is_ok());
    let mut at = played(Some(context()), 0);
    for t in 0..15 {
        at.step(&input_at(t));
    }
    let file = SaveFile::of(&at, 0).unwrap();
    assert_eq!(file.format_version, 2);
    assert_eq!(SAVE_FORMAT_VERSION, 2);
    let without = LaunchContext {
        profile: None,
        ..context()
    };
    assert_eq!(file.launch.as_ref(), Some(&without));
    let text = file.to_json();
    assert!(text.contains("\"profile\":null"), "{text}");
    let mut loaded = SaveFile::from_json(&text)
        .unwrap()
        .into_session::<Daily>(8)
        .unwrap();
    assert_eq!(loaded.launch(), Some(&without));
    for t in 15..40 {
        assert_eq!(
            loaded.step(&input_at(t)).to_hex(),
            hashes[t as usize],
            "tick {t}"
        );
    }
}

#[test]
fn a_save_without_a_context_is_version_2_with_no_launch_key() {
    let file = SaveFile::of(&played(None, 10), 0).unwrap();
    assert_eq!(file.format_version, 2);
    assert!(file.launch.is_none());
    assert!(!file.to_json().contains("\"launch\""));
    let loaded = SaveFile::from_json(&file.to_json())
        .unwrap()
        .into_session::<Daily>(8)
        .unwrap();
    assert!(loaded.launch().is_none());
}

#[test]
fn version_1_saves_load_but_never_carry_a_context() {
    let mut old = SaveFile::of(&played(None, 10), 0).unwrap();
    old.format_version = 1;
    let loaded = SaveFile::from_json(&old.to_json()).unwrap();
    assert!(loaded.into_session::<Daily>(8).is_ok());
    let mut odd = SaveFile::of(&played(Some(context()), 10), 0).unwrap();
    odd.format_version = 1;
    assert!(matches!(
        SaveFile::from_json(&odd.to_json()),
        Err(SaveError::Corrupt(_))
    ));
}

#[test]
fn by_default_a_launch_game_refuses_to_adopt_a_profile() {
    let mut state = played(Some(context()), 3).state().clone();
    for host in [
        HostProfile::Latest(&serde_json::json!(9)),
        HostProfile::Empty,
        HostProfile::Unknown,
    ] {
        let why = Daily::adopt_profile(&mut state, host).unwrap_err();
        assert!(why.contains("adopt_profile"), "{why}");
    }
    let refused = SaveError::Refused("no".into()).to_string();
    assert!(refused.contains("cannot be loaded here"), "{refused}");
}
