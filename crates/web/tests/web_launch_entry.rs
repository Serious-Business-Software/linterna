//! A page can start a game at one of its declared launch entries (a "daily run" link): the name is checked against
//! `Game::LAUNCH_ENTRIES` with a clear error for any other, and the first session's launch context, and so its
//! replay, records the entry, as on the desktop.

use fixed::Fx;
use game::launch::{Capabilities, LaunchContext, entry_named};
use game::session::Session;
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View, WorldPos};
use runtime::launch::{LaunchDriver, LiveSession, MemoryProfile, ScriptedClock, SeedPolicy};
use serde::{Deserialize, Serialize};
use web::{GameEntry, launch_entry, register};

const DAILY: u32 = 1;
const PRACTICE: u32 = 7;

#[derive(Clone, Serialize, Deserialize)]
struct Run {
    entry: u32,
    ticks: u32,
}

struct Tide;

impl Game for Tide {
    type Config = ();
    type State = Run;
    const NAME: &'static str = "entry-tide";
    const TICK_RATE: u32 = 60;
    const LAUNCH_CONTEXT: bool = true;
    const LAUNCH_ENTRIES: &'static [(&'static str, u32)] =
        &[("daily", DAILY), ("practice", PRACTICE)];

    fn init(config: &(), seed: u32) -> Result<Run, ConfigError> {
        Tide::init_launched(config, seed, &LaunchContext::default())
    }

    fn init_launched(_: &(), _: u32, launch: &LaunchContext) -> Result<Run, ConfigError> {
        Ok(Run {
            entry: launch.entry,
            ticks: 0,
        })
    }

    fn tick(state: &mut Run, _inputs: &Inputs, _ctx: &mut TickCtx) {
        state.ticks += 1;
    }

    fn hash(state: &Run, h: &mut StateHasher) {
        h.write_u32(state.entry);
        h.write_u32(state.ticks);
    }

    fn draw(_state: &Run, _out: &mut DrawList) {}

    fn view(_state: &Run) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(9),
        }
    }
}

/// The same game without launch contexts.
struct Plain;

impl Game for Plain {
    type Config = ();
    type State = Run;
    const NAME: &'static str = "entry-plain";
    const TICK_RATE: u32 = 60;
    const LAUNCH_ENTRIES: &'static [(&'static str, u32)] = &[("daily", DAILY)];

    fn init(config: &(), seed: u32) -> Result<Run, ConfigError> {
        Tide::init(config, seed)
    }

    fn tick(state: &mut Run, inputs: &Inputs, ctx: &mut TickCtx) {
        Tide::tick(state, inputs, ctx);
    }

    fn hash(state: &Run, h: &mut StateHasher) {
        Tide::hash(state, h);
    }

    fn draw(_state: &Run, _out: &mut DrawList) {}

    fn view(state: &Run) -> View {
        Tide::view(state)
    }
}

type Live = LiveSession<Tide, MemoryProfile, ScriptedClock>;

fn driver() -> LaunchDriver<MemoryProfile, ScriptedClock> {
    let clock = ScriptedClock::default();
    let caps = Capabilities::none();
    let (driver, _) = LaunchDriver::live::<Tide>(
        Some(MemoryProfile::default()),
        clock,
        caps,
        SeedPolicy::Fixed(3),
    );
    driver
}

#[test]
fn a_declared_entry_name_starts_there_and_any_other_is_refused_with_the_valid_names() {
    assert_eq!(entry_named::<Tide>("daily"), Ok(DAILY));
    assert_eq!(entry_named::<Tide>("practice"), Ok(PRACTICE));
    let unknown = entry_named::<Tide>("weekly").unwrap_err();
    assert!(unknown.contains("\"weekly\""), "{unknown}");
    assert!(
        unknown.contains("valid entries: daily, practice"),
        "{unknown}"
    );
    let plain = entry_named::<Plain>("daily").unwrap_err();
    assert!(plain.contains("no launch context"), "{plain}");

    register(GameEntry::new::<Tide>("entry-tide", "null"));
    assert_eq!(launch_entry("entry-tide", "practice"), Ok(PRACTICE));
    assert!(launch_entry("entry-tide", "").is_err());
    let game = launch_entry("entry-no-such-game", "daily").unwrap_err();
    assert!(game.contains("unknown game"), "{game}");
}

#[test]
fn the_first_session_records_the_entry_in_its_launch_context_and_replay() {
    let session = Session::<Tide>::new((), 9, 60).unwrap();
    let mut live = Live::from_session_at(session, Some(driver()), 60, DAILY).unwrap();
    assert_eq!(live.session().state().entry, DAILY);
    assert_eq!(live.session().launch().map(|l| l.entry), Some(DAILY));
    live.step(&Inputs::default());
    let replay = live.session().record();
    assert_eq!(replay.launch.as_ref().map(|l| l.entry), Some(DAILY));
    let replayed = Session::<Tide>::from_replay(&replay, 60).unwrap();
    assert_eq!(replayed.state().entry, DAILY);

    let session = Session::<Tide>::new((), 9, 60).unwrap();
    let normal = Live::from_session_at(session, Some(driver()), 60, 0).unwrap();
    assert_eq!(normal.session().state().entry, 0);
}

#[test]
fn an_entry_without_launch_contexts_is_refused() {
    let session = Session::<Tide>::new((), 9, 60).unwrap();
    assert!(Live::from_session_at(session, None, 60, DAILY).is_err());
}
