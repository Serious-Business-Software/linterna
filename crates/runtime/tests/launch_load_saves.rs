//! LS-2: a live host loads saves of launch games: the save's context comes back, the game adopts the host's
//! profile, a save without a context is refused with a reason, and restarts at rest follow the saved date.
use game::launch::{Capabilities, HostProfile, LaunchContext, LocalDate};
use game::save::{SaveError, SaveFile, SaveGame};
use game::session::Session;
use game::{
    ConfigError, DrawList, Fx, Game, Inputs, StateHasher, TickCtx, View, WorldPos, buttons,
};
use runtime::game_saves::{SaveAction, toast_lines};
use runtime::launch::{LaunchDriver, LiveSession, MemoryProfile, ScriptedClock, SeedPolicy};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// ACTION adds a visit to the profile and saves it; SECONDARY toggles a run (not restartable while it lasts). Ten
/// ticks a second.
#[derive(Clone, Serialize, Deserialize)]
struct VisitState {
    day: u32,
    visits: u64,
    running: bool,
    ticks: u32,
}

fn start(l: &LaunchContext) -> VisitState {
    VisitState {
        day: l.date.map_or(0, LocalDate::yyyymmdd),
        visits: l.profile.as_ref().and_then(|p| p.as_u64()).unwrap_or(0),
        running: false,
        ticks: 0,
    }
}

fn step(state: &mut VisitState, inputs: &Inputs, ctx: &mut TickCtx) {
    let pressed = inputs.players[0].buttons;
    state.ticks += 1;
    if pressed & buttons::SECONDARY != 0 {
        state.running = !state.running;
    }
    if pressed & buttons::ACTION != 0 {
        state.visits += 1;
        ctx.save_profile();
    }
}

fn hash(state: &VisitState, h: &mut StateHasher) {
    for v in [state.day, state.visits as u32, state.ticks] {
        h.write_u32(v);
    }
    h.write_u32(u32::from(state.running));
}

/// The game: with `KEEP` it takes the host's profile when a save is loaded, without it keeps the default.
struct Visits<const KEEP: bool>;
type Kept = Visits<true>;
type Plain = Visits<false>;

impl<const KEEP: bool> Game for Visits<KEEP> {
    type Config = u32;
    type State = VisitState;
    const NAME: &'static str = "visits";
    const TICK_RATE: u32 = 10;
    const LAUNCH_CONTEXT: bool = true;
    fn init(_: &u32, _: u32) -> Result<VisitState, ConfigError> {
        Ok(start(&LaunchContext::default()))
    }
    fn init_launched(_: &u32, _: u32, l: &LaunchContext) -> Result<VisitState, ConfigError> {
        Ok(start(l))
    }
    fn tick(state: &mut VisitState, inputs: &Inputs, ctx: &mut TickCtx) {
        step(state, inputs, ctx)
    }
    fn hash(state: &VisitState, h: &mut StateHasher) {
        hash(state, h)
    }
    fn draw(_: &VisitState, _: &mut DrawList) {}
    fn view(_: &VisitState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
    fn profile(state: &VisitState) -> Option<serde_json::Value> {
        Some(json!(state.visits))
    }
    fn restartable(state: &VisitState) -> bool {
        !state.running
    }
    fn adopt_profile(state: &mut VisitState, host: HostProfile<'_>) -> Result<(), String> {
        if !KEEP {
            return <Refuser as Game>::adopt_profile(state, host);
        }
        match host {
            HostProfile::Latest(p) => state.visits = p.as_u64().unwrap_or(0),
            HostProfile::Empty => state.visits = 0,
            HostProfile::Unknown => {}
        }
        Ok(())
    }
}

impl<const KEEP: bool> SaveGame for Visits<KEEP> {}

/// A launch game that keeps every default, for the default `adopt_profile`.
struct Refuser;
impl Game for Refuser {
    type Config = u32;
    type State = VisitState;
    const NAME: &'static str = "refuser";
    const TICK_RATE: u32 = 10;
    const LAUNCH_CONTEXT: bool = true;
    fn init(_: &u32, _: u32) -> Result<VisitState, ConfigError> {
        Ok(start(&LaunchContext::default()))
    }
    fn tick(state: &mut VisitState, inputs: &Inputs, ctx: &mut TickCtx) {
        step(state, inputs, ctx)
    }
    fn hash(state: &VisitState, h: &mut StateHasher) {
        hash(state, h)
    }
    fn draw(_: &VisitState, _: &mut DrawList) {}
    fn view(_: &VisitState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
}

fn day(d: u8) -> Option<LocalDate> {
    LocalDate::new(2026, 12, d)
}

fn live<G: Game>(
    profile: MemoryProfile,
    today: u8,
) -> LiveSession<G, MemoryProfile, ScriptedClock> {
    let clock = ScriptedClock {
        today: day(today),
        wall: 10_000,
        next_entropy: 100,
    };
    let (driver, _) = LaunchDriver::live::<G>(
        Some(profile),
        clock,
        Capabilities::none(),
        SeedPolicy::Fixed(3),
    );
    LiveSession::live(json!(1), 3, Some(driver), 10).unwrap()
}

fn stored(profile: u64) -> MemoryProfile {
    MemoryProfile {
        text: Some(profile.to_string().into_bytes()),
        ..MemoryProfile::default()
    }
}

fn press(button: u16) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].buttons = button;
    inputs
}

fn idle<G: Game>(live: &mut LiveSession<G, MemoryProfile, ScriptedClock>, ticks: u32) {
    for _ in 0..ticks {
        live.step(&Inputs::default());
    }
}

/// A save of a session launched on `on` with `visits` in its profile, after `inputs`, read back as a session.
fn saved<G: SaveGame>(on: u8, visits: u64, inputs: &[Inputs]) -> Session<G> {
    let launch = LaunchContext {
        date: day(on),
        profile: Some(json!(visits)),
        ..LaunchContext::default()
    };
    let mut session = Session::<G>::from_json_launched(json!(1), 3, Some(launch), 10).unwrap();
    for i in inputs {
        session.step(i);
    }
    let text = SaveFile::of(&session, 0).unwrap().to_json();
    SaveFile::from_json(&text)
        .unwrap()
        .into_session(10)
        .unwrap()
}

fn text<G: Game>(live: &LiveSession<G, MemoryProfile, ScriptedClock>) -> Option<String> {
    let store = live.driver().unwrap().store().unwrap();
    store
        .text
        .as_ref()
        .map(|t| String::from_utf8_lossy(t).into_owned())
}

#[test]
fn a_loaded_save_takes_the_hosts_newer_profile_and_saves_from_it() {
    let mut live = live::<Kept>(stored(10), 13);
    let save = saved::<Kept>(13, 2, &[press(buttons::ACTION); 3]);
    assert_eq!(save.state().visits, 5);
    live.load(save).unwrap();
    assert!(live.take_cycled());
    assert_eq!(live.session().launch().unwrap().date, day(13));
    assert_eq!(live.session().state().visits, 10);
    live.step(&press(buttons::ACTION));
    assert_eq!(text(&live).as_deref(), Some("11"));
}

#[test]
fn the_default_hook_refuses_and_nothing_is_written() {
    let mut live = live::<Plain>(stored(10), 13);
    let before = live.session().state().ticks;
    idle(&mut live, 2);
    let save = saved::<Plain>(13, 2, &[press(buttons::ACTION)]);
    let why = live.load(save).unwrap_err().to_string();
    assert!(why.contains("adopt_profile"), "{why}");
    assert!(!live.take_cycled());
    assert_eq!(live.session().state().ticks, before + 2);
    idle(&mut live, 1);
    assert_eq!(text(&live).as_deref(), Some("10"));
    assert_eq!(live.driver().unwrap().store().unwrap().writes, 0);
}

#[test]
fn a_save_without_a_context_is_refused_with_its_reason() {
    let mut live = live::<Kept>(stored(10), 13);
    let mut old = Session::<Kept>::from_json(json!(1), 3, 10).unwrap();
    old.step(&Inputs::default());
    let text = SaveFile::of(&old, 0).unwrap().to_json();
    let old = SaveFile::from_json(&text)
        .unwrap()
        .into_session::<Kept>(10)
        .unwrap();
    let why = live.load(old).unwrap_err().to_string();
    assert!(why.contains("no launch context"), "{why}");
    idle(&mut live, 3);
    assert_eq!(live.session().tick_index(), 3);
    let shown = toast_lines(
        SaveAction::Load("quick"),
        Err(&SaveError::Refused(why.clone())),
    );
    assert_eq!(shown[0], "Not loaded");
    assert!(shown[1].contains("no launch context"), "{shown:?}");
}

#[test]
fn an_unreadable_store_leaves_the_records_unknown_and_writes_nothing() {
    let failing = MemoryProfile {
        text: Some(b"7".to_vec()),
        fail_load: true,
        ..MemoryProfile::default()
    };
    let mut live = live::<Kept>(failing, 13);
    live.load(saved::<Kept>(13, 4, &[])).unwrap();
    assert_eq!(live.session().state().visits, 4);
    live.step(&press(buttons::ACTION));
    let store = live.driver().unwrap().store().unwrap();
    assert_eq!((store.writes, store.text.as_deref()), (0, Some(&b"7"[..])));
    assert!(!live.take_warnings().is_empty());
}

#[test]
fn a_save_from_today_plays_on_past_the_restart_checks() {
    let mut live = live::<Kept>(stored(1), 13);
    live.load(saved::<Kept>(13, 1, &[Inputs::default(); 5]))
        .unwrap();
    live.take_cycled();
    idle(&mut live, 35);
    assert!(!live.take_cycled());
    assert_eq!(live.session().tick_index(), 40);
}

#[test]
fn a_mid_run_save_from_yesterday_restarts_once_the_run_ends() {
    let mut live = live::<Kept>(stored(1), 13);
    live.load(saved::<Kept>(12, 1, &[press(buttons::SECONDARY)]))
        .unwrap();
    live.take_cycled();
    idle(&mut live, 30);
    assert!(!live.take_cycled());
    assert_eq!(live.session().state().day, 20_261_212);
    live.step(&press(buttons::SECONDARY));
    idle(&mut live, 10);
    assert!(live.take_cycled());
    assert_eq!(live.session().state().day, 20_261_213);
}

#[test]
fn without_a_driver_any_save_loads_as_before() {
    let mut live =
        LiveSession::<Kept, MemoryProfile, ScriptedClock>::live(json!(1), 3, None, 10).unwrap();
    live.load(saved::<Kept>(12, 1, &[Inputs::default()]))
        .unwrap();
    assert!(live.take_cycled());
    assert_eq!(live.session().tick_index(), 1);
}
