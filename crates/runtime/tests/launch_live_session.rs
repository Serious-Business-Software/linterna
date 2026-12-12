//! The live session (E4 rules 9 to 12 and 17): pending ends, restarts at rest, playback and config replacement.

use game::launch::{Capabilities, LaunchContext, LocalDate};
use game::session::Session;
use game::{
    ConfigError, DrawList, Fx, Game, Inputs, StateHasher, TickCtx, View, WorldPos, buttons,
};
use runtime::launch::{LaunchDriver, LiveSession, MemoryProfile, ScriptedClock, SeedPolicy};
use serde::Serialize;
use serde_json::json;

/// ACTION saves (the profile counts saves), START ends the session into entry 4, SECONDARY toggles a run (not
/// restartable while it lasts). Ten ticks a second.
struct Visits;

#[derive(Clone, Serialize)]
struct VisitState {
    config: u32,
    entry: u32,
    day: u32,
    saves: u64,
    running: bool,
    ticks: u32,
}

impl Game for Visits {
    type Config = u32;
    type State = VisitState;
    const NAME: &'static str = "visits";
    const TICK_RATE: u32 = 10;
    const LAUNCH_CONTEXT: bool = true;
    const BACKGROUND_RESTART_SECS: u32 = 100;

    fn init(config: &u32, seed: u32) -> Result<VisitState, ConfigError> {
        Visits::init_launched(config, seed, &LaunchContext::default())
    }

    fn init_launched(config: &u32, _: u32, l: &LaunchContext) -> Result<VisitState, ConfigError> {
        Ok(VisitState {
            config: *config,
            entry: l.entry,
            day: l.date.map_or(0, LocalDate::yyyymmdd),
            saves: l.profile.as_ref().and_then(|p| p.as_u64()).unwrap_or(0),
            running: false,
            ticks: 0,
        })
    }

    fn tick(state: &mut VisitState, inputs: &Inputs, ctx: &mut TickCtx) {
        let pressed = inputs.players[0].buttons;
        state.ticks += 1;
        if pressed & buttons::SECONDARY != 0 {
            state.running = !state.running;
        }
        if pressed & buttons::ACTION != 0 {
            state.saves += 1;
            ctx.save_profile();
        }
        if pressed & buttons::START != 0 {
            ctx.end_session(4);
        }
    }

    fn hash(state: &VisitState, h: &mut StateHasher) {
        for v in [
            state.config,
            state.entry,
            state.day,
            state.saves as u32,
            state.ticks,
        ] {
            h.write_u32(v);
        }
        h.write_u32(u32::from(state.running));
    }

    fn draw(_: &VisitState, _: &mut DrawList) {}

    fn view(_: &VisitState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }

    fn profile(state: &VisitState) -> Option<serde_json::Value> {
        Some(json!(state.saves))
    }

    fn restartable(state: &VisitState) -> bool {
        !state.running
    }
}

type Live = LiveSession<Visits, MemoryProfile, ScriptedClock>;

fn day(d: u8) -> Option<LocalDate> {
    LocalDate::new(2026, 12, d)
}

fn live_with(seeds: SeedPolicy) -> Live {
    let clock = ScriptedClock {
        today: day(12),
        wall: 10_000,
        next_entropy: 100,
    };
    let (driver, _) = LaunchDriver::live::<Visits>(
        Some(MemoryProfile::default()),
        clock,
        Capabilities::none(),
        seeds,
    );
    Live::live(json!(1), 7, Some(driver), 10).unwrap()
}

fn press(button: u16) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].buttons = button;
    inputs
}

fn idle(live: &mut Live, ticks: u32) {
    for _ in 0..ticks {
        live.step(&Inputs::default());
    }
}

fn set_clock(live: &mut Live, today: Option<LocalDate>, wall: i64) {
    let clock = live.driver_mut().unwrap().clock_mut();
    (clock.today, clock.wall) = (today, wall);
}

fn stored(live: &Live) -> Option<Vec<u8>> {
    live.driver().unwrap().store().unwrap().text.clone()
}

#[test]
fn an_end_saves_first_then_the_next_tick_runs_a_new_session() {
    let mut live = live_with(SeedPolicy::Entropy);
    assert_eq!(live.session().launch().unwrap().date, day(12));
    assert_eq!(live.session().state().entry, 0);
    let first_seed = live.session().record().seed;
    live.step(&press(buttons::ACTION | buttons::START));
    assert_eq!(stored(&live), Some(b"1".to_vec()));
    assert_eq!(live.session().events().len(), 2);
    assert_eq!(live.session().tick_index(), 1);
    assert!(!live.take_cycled());
    assert!(live.begin_tick());
    assert!(!live.begin_tick());
    assert!(live.take_cycled());
    assert!(!live.take_cycled());
    assert_eq!(live.session().tick_index(), 0);
    let state = live.session().state();
    assert_eq!((state.entry, state.saves), (4, 1));
    assert_ne!(live.session().record().seed, first_seed);
    live.step(&Inputs::default());
    assert_eq!(live.session().tick_index(), 1);
}

#[test]
fn a_fixed_seed_policy_keeps_the_seed_across_sessions() {
    let mut live = live_with(SeedPolicy::Fixed(3));
    live.step(&press(buttons::START));
    live.step(&Inputs::default());
    assert_eq!(live.session().state().entry, 4);
    assert_eq!(live.session().record().seed, 3);
}

#[test]
fn a_date_change_restarts_only_at_rest() {
    let mut live = live_with(SeedPolicy::Fixed(1));
    live.step(&press(buttons::SECONDARY));
    set_clock(&mut live, day(13), 10_000);
    idle(&mut live, 30);
    assert_eq!(live.session().state().day, 20_261_212);
    assert!(!live.take_cycled());
    live.step(&press(buttons::SECONDARY));
    idle(&mut live, 10);
    assert!(live.take_cycled());
    let state = live.session().state();
    assert_eq!((state.day, state.entry), (20_261_213, 0));
    idle(&mut live, 30);
    assert!(!live.take_cycled());
}

#[test]
fn an_unknown_date_never_restarts_until_one_is_known() {
    let mut live = live_with(SeedPolicy::Fixed(1));
    set_clock(&mut live, None, 10_000);
    live.step(&press(buttons::START));
    idle(&mut live, 25);
    assert!(live.take_cycled());
    assert_eq!(live.session().launch().unwrap().date, None);
    idle(&mut live, 25);
    assert!(!live.take_cycled());
    set_clock(&mut live, day(14), 10_000);
    idle(&mut live, 11);
    assert!(live.take_cycled());
    assert_eq!(live.session().state().day, 20_261_214);
}

#[test]
fn a_long_background_counts_sleep_and_waits_for_the_run_to_end() {
    let mut live = live_with(SeedPolicy::Fixed(1));
    live.backgrounded();
    set_clock(&mut live, day(12), 10_050);
    live.foregrounded(1);
    idle(&mut live, 25);
    assert!(!live.take_cycled(), "50 seconds is short");

    live.backgrounded();
    live.backgrounded();
    set_clock(&mut live, day(12), 10_200);
    live.foregrounded(0);
    live.step(&Inputs::default());
    assert!(
        live.take_cycled(),
        "the wall clock counted 150 seconds of sleep"
    );

    live.step(&press(buttons::SECONDARY));
    live.backgrounded();
    set_clock(&mut live, day(12), 5_000);
    live.foregrounded(120);
    idle(&mut live, 30);
    assert!(!live.take_cycled(), "a run is never cut short");
    live.step(&press(buttons::SECONDARY));
    idle(&mut live, 10);
    assert!(
        live.take_cycled(),
        "120 monotonic seconds, wall clock set back"
    );
    live.foregrounded(1_000);
    idle(&mut live, 20);
    assert!(
        !live.take_cycled(),
        "a foreground without a background does nothing"
    );
}

#[test]
fn playback_never_writes_ends_or_restarts() {
    let mut recorder = live_with(SeedPolicy::Fixed(2));
    for b in [buttons::ACTION, buttons::START, 0, buttons::ACTION] {
        recorder.step(&press(b));
    }
    let replay = recorder.session().record();
    let mut live = Live::playback(Session::from_replay(&replay, 10).unwrap());
    for (t, inputs) in replay.inputs.iter().enumerate() {
        assert!(!live.begin_tick());
        assert_eq!(live.step(inputs).to_hex(), replay.hashes[t]);
    }
    live.backgrounded();
    live.foregrounded(10_000);
    idle(&mut live, 30);
    assert!(!live.take_cycled());
    assert!(live.driver().is_none());
    assert!(live.replace_config(json!(5)).is_err());
}

#[test]
fn replacing_the_config_relaunches_with_the_latest_profile() {
    let mut live = live_with(SeedPolicy::Fixed(1));
    live.step(&press(buttons::ACTION));
    live.step(&press(buttons::START));
    live.replace_config(json!(9)).unwrap();
    assert!(live.take_cycled());
    let state = live.session().state();
    assert_eq!((state.config, state.saves, state.entry), (9, 1, 0));
    live.step(&Inputs::default());
    assert_eq!(
        live.session().state().entry,
        0,
        "the replacement dropped the pending end"
    );
    assert!(live.replace_config(json!("nine")).is_err());
    assert_eq!(live.session().state().config, 9);
}

#[test]
fn without_a_driver_a_session_steps_as_before() {
    let mut live = Live::live(json!(1), 7, None, 10).unwrap();
    let mut bare = Session::<Visits>::from_json(json!(1), 7, 10).unwrap();
    for b in [buttons::ACTION, buttons::START, 0, buttons::SECONDARY] {
        assert_eq!(live.step(&press(b)), bare.step(&press(b)));
    }
    assert!(!live.begin_tick());
    assert_eq!(live.session().record(), bare.record());
    assert!(live.session().launch().is_none());
}
