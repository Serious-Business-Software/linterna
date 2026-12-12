//! The launch conformance suite (E4): what every host's profile store and session cycling must do. A host's test
//! implements [`ConformanceHost`] over its real store type and a backing it can inspect and damage, then calls
//! [`all`]. Each check panics with its number and what differed.

use super::{
    LaunchDriver, LiveSession, MAX_PROFILE_BYTES, ProfileStore, ScriptedClock, SeedPolicy,
};
use game::launch::{Capabilities, LaunchContext, LocalDate};
use game::{
    ConfigError, DrawList, Fx, Game, Inputs, StateHasher, TickCtx, View, WorldPos, buttons,
};
use serde_json::{Value, json};

/// A failure a host's backing can be made to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    None,
    /// The store cannot be read at all.
    FailLoad,
    /// Writes fail.
    FailSave,
    /// Moving a save aside fails.
    FailAside,
}

/// A host's store and the backing behind it.
pub trait ConformanceHost {
    type Store: ProfileStore;
    /// A store over the backing for `game`, as the runner opens it. Stores opened in a row share the backing.
    fn open(&mut self, game: &str) -> Self::Store;
    /// Empties the backing and clears any fault.
    fn reset(&mut self);
    /// The saved bytes for `game`, or `None`.
    fn raw(&self, game: &str) -> Option<Vec<u8>>;
    /// Writes these bytes as `game`'s save, bypassing the store.
    fn put_raw(&mut self, game: &str, bytes: &[u8]);
    /// The set-aside copies for `game`, in name order (`-unreadable`, `-unreadable-2`, ...).
    fn asides(&self, game: &str) -> Vec<Vec<u8>>;
    /// Makes the backing fail from now on (`Fault::None` clears it and restores anything moved).
    fn fault(&mut self, fault: Fault);
}

/// The suite's game. ACTION saves, START ends the session into entry 5, SECONDARY starts or ends a run (not
/// restartable meanwhile), RUN makes the profile larger than [`MAX_PROFILE_BYTES`], INTERACT makes it `null`.
/// Its profile is `{"saves": n}`; anything that is not an object is unreadable. Ten ticks a second.
pub struct Counter;

#[derive(Clone, serde::Serialize)]
pub struct CounterState {
    pub entry: u32,
    pub day: u32,
    pub saves: u64,
    pub running: bool,
    big: bool,
    null: bool,
    ticks: u32,
}

impl Game for Counter {
    type Config = u32;
    type State = CounterState;
    const NAME: &'static str = "conformance counter";
    const TICK_RATE: u32 = 10;
    const LAUNCH_CONTEXT: bool = true;
    const BACKGROUND_RESTART_SECS: u32 = 100;

    fn init(config: &u32, seed: u32) -> Result<CounterState, ConfigError> {
        Counter::init_launched(config, seed, &LaunchContext::default())
    }

    fn init_launched(_: &u32, _: u32, l: &LaunchContext) -> Result<CounterState, ConfigError> {
        let saves = l.profile.as_ref().map(|p| &p["saves"]);
        // A profile `read_profile` let through but the game cannot use: `saves` that is there but not a count.
        if saves.is_some_and(|s| !s.is_null() && !s.is_u64()) {
            return Err(ConfigError::Invalid {
                field: "profile".into(),
                problem: "saves is not a count".into(),
            });
        }
        let saves = saves.and_then(Value::as_u64);
        Ok(CounterState {
            entry: l.entry,
            day: l.date.map_or(0, LocalDate::yyyymmdd),
            saves: saves.unwrap_or(0),
            running: false,
            big: false,
            null: false,
            ticks: 0,
        })
    }

    fn tick(state: &mut CounterState, inputs: &Inputs, ctx: &mut TickCtx) {
        let pressed = inputs.players[0].buttons;
        state.ticks += 1;
        state.running ^= pressed & buttons::SECONDARY != 0;
        (state.big, state.null) = (
            pressed & buttons::RUN != 0,
            pressed & buttons::INTERACT != 0,
        );
        if pressed & (buttons::ACTION | buttons::RUN | buttons::INTERACT) != 0 {
            state.saves += 1;
            ctx.save_profile();
        }
        if pressed & buttons::START != 0 {
            ctx.end_session(5);
        }
    }

    fn hash(state: &CounterState, h: &mut StateHasher) {
        for v in [state.entry, state.day, state.saves as u32, state.ticks] {
            h.write_u32(v);
        }
        h.write_u32(u32::from(state.running));
    }

    fn draw(_: &CounterState, _: &mut DrawList) {}

    fn view(_: &CounterState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }

    fn read_profile(saved: Value) -> Result<Value, String> {
        match saved {
            Value::Object(_) => Ok(saved),
            other => Err(format!("{other} is not a counter profile")),
        }
    }

    fn profile(state: &CounterState) -> Option<Value> {
        Some(match (state.null, state.big) {
            (true, _) => Value::Null,
            (_, true) => json!({"saves": state.saves, "pad": "x".repeat(MAX_PROFILE_BYTES)}),
            _ => json!({"saves": state.saves}),
        })
    }

    fn restartable(state: &CounterState) -> bool {
        !state.running
    }
}

impl Counter {
    /// [`Game::NAME`], for host tests that name the game's save without importing the trait.
    pub const NAME_FOR_HOSTS: &'static str = <Counter as Game>::NAME;
}

/// The session type the suite plays.
pub type Live<H> = LiveSession<Counter, <H as ConformanceHost>::Store, ScriptedClock>;

/// The clock every check starts from: 2026-12-12, wall clock at 10,000 seconds.
pub fn start_clock() -> ScriptedClock {
    ScriptedClock {
        today: LocalDate::new(2026, 12, 12),
        wall: 10_000,
        next_entropy: 1,
    }
}

/// Opens the host's store and starts live play of [`Counter`]; returns the session and the load warning.
pub fn launch<H: ConformanceHost>(host: &mut H, seeds: SeedPolicy) -> (Live<H>, Option<String>) {
    let store = host.open(Counter::NAME);
    let (driver, warning) =
        LaunchDriver::live::<Counter>(Some(store), start_clock(), Capabilities::none(), seeds);
    let live = LiveSession::live(json!(0), 0, Some(driver), 10).expect("the counter launches");
    (live, warning)
}

/// Presses `button` for one tick.
pub fn press<S: ProfileStore>(live: &mut LiveSession<Counter, S, ScriptedClock>, button: u16) {
    let mut inputs = Inputs::default();
    inputs.players[0].buttons = button;
    live.begin_tick();
    live.step(&inputs);
}

fn raw<H: ConformanceHost>(host: &H) -> Option<Vec<u8>> {
    host.raw(Counter::NAME)
}

fn saves<S: ProfileStore>(live: &LiveSession<Counter, S, ScriptedClock>) -> u64 {
    live.session().state().saves
}

/// Every check, in order.
pub fn all<H: ConformanceHost>(host: &mut H) {
    check_1_saves_before_step_returns(host);
    check_5_unreadable_saves_are_set_aside(host);
    check_6_failed_loads_and_set_asides_never_write(host);
    check_7_failed_writes_are_retried(host);
    check_8_null_and_oversized_profiles(host);
    check_2_an_end_saves_then_cycles(host);
    check_3_a_date_change_waits_for_rest(host);
    check_4_long_backgrounds_restart_at_rest(host);
    check_9_playback_never_writes(host);
    check_10_config_replacement_relaunches(host);
    check_11_without_a_driver_nothing_changes(host);
    check_12_begin_tick_and_background_calls(host);
    check_13_a_profile_the_game_refuses_is_set_aside(host);
}

/// Check 1: no save means no profile; a `PROFILE` tick is in the store when `step` returns.
pub fn check_1_saves_before_step_returns<H: ConformanceHost>(host: &mut H) {
    host.reset();
    let (mut live, warning) = launch(host, SeedPolicy::Fixed(1));
    assert_eq!(warning, None, "check 1: a first launch warns");
    assert!(
        live.session().launch().is_some_and(|l| l.profile.is_none()),
        "check 1: a profile from nowhere"
    );
    press(&mut live, buttons::ACTION);
    assert_eq!(
        raw(host),
        Some(br#"{"saves":1}"#.to_vec()),
        "check 1: the save after step"
    );
    let (live, _) = launch(host, SeedPolicy::Fixed(1));
    assert_eq!(
        saves(&live),
        1,
        "check 1: a reopened store gives the saved profile"
    );
}

/// Check 5: not text, not JSON and rejected JSON are set aside, each copy kept, and saving goes on.
pub fn check_5_unreadable_saves_are_set_aside<H: ConformanceHost>(host: &mut H) {
    host.reset();
    let broken: [&[u8]; 3] = [b"{oops", b"[1, 2]", &[0xff, 0xfe, b'{']];
    for (n, bytes) in broken.iter().enumerate() {
        host.put_raw(Counter::NAME, bytes);
        let (mut live, warning) = launch(host, SeedPolicy::Fixed(1));
        let warning = warning.unwrap_or_default();
        assert!(
            warning.contains("set aside"),
            "check 5: the warning for save {n} is {warning:?}"
        );
        assert_eq!(
            saves(&live),
            0,
            "check 5: an unreadable save reached the game"
        );
        let asides = host.asides(Counter::NAME);
        assert_eq!(
            asides,
            broken[..=n].to_vec(),
            "check 5: the set-aside copies"
        );
        press(&mut live, buttons::ACTION);
        assert_eq!(
            raw(host),
            Some(br#"{"saves":1}"#.to_vec()),
            "check 5: saving after a set-aside"
        );
    }
}

/// Check 6: a store that cannot be read, or a save that cannot be moved aside, is never written.
pub fn check_6_failed_loads_and_set_asides_never_write<H: ConformanceHost>(host: &mut H) {
    let kept = br#"{"saves":9}"#.to_vec();
    for saved_meanwhile in [false, true] {
        host.reset();
        host.put_raw(Counter::NAME, &kept);
        host.fault(Fault::FailLoad);
        let (mut live, warning) = launch(host, SeedPolicy::Fixed(1));
        assert!(warning.is_some(), "check 6: a failed load is silent");
        assert_eq!(saves(&live), 0, "check 6: a profile from a failed load");
        if saved_meanwhile {
            press(&mut live, buttons::ACTION);
        }
        host.fault(Fault::None);
        press(&mut live, buttons::START);
        live.begin_tick();
        let expected = if saved_meanwhile { 1 } else { 9 };
        assert_eq!(
            saves(&live),
            expected,
            "check 6: the next session after the outage"
        );
        press(&mut live, buttons::ACTION);
        let now = if saved_meanwhile {
            kept.clone()
        } else {
            br#"{"saves":10}"#.to_vec()
        };
        assert_eq!(raw(host), Some(now), "check 6: the save after the outage");
    }
    host.reset();
    host.put_raw(Counter::NAME, b"{bad");
    host.fault(Fault::FailAside);
    let (mut live, _) = launch(host, SeedPolicy::Fixed(1));
    press(&mut live, buttons::ACTION);
    press(&mut live, buttons::ACTION);
    host.fault(Fault::None);
    press(&mut live, buttons::ACTION);
    assert_eq!(
        raw(host),
        Some(b"{bad".to_vec()),
        "check 6: a failed set-aside was overwritten"
    );
}

/// Check 7: a failed write is reported and retried at the next session start with the newest profile.
pub fn check_7_failed_writes_are_retried<H: ConformanceHost>(host: &mut H) {
    host.reset();
    host.fault(Fault::FailSave);
    let (mut live, _) = launch(host, SeedPolicy::Fixed(1));
    press(&mut live, buttons::ACTION);
    let warnings = live.take_warnings();
    assert!(!warnings.is_empty(), "check 7: a failed write is silent");
    assert_eq!(raw(host), None, "check 7: a failed write left bytes");
    host.fault(Fault::None);
    press(&mut live, buttons::START);
    live.begin_tick();
    assert_eq!(
        saves(&live),
        1,
        "check 7: the next session lost the profile"
    );
    assert_eq!(
        raw(host),
        Some(br#"{"saves":1}"#.to_vec()),
        "check 7: the write was not retried"
    );
}

/// Check 8: a `null` profile is never written; one over the limit is not written but reaches the next session.
pub fn check_8_null_and_oversized_profiles<H: ConformanceHost>(host: &mut H) {
    host.reset();
    let (mut live, _) = launch(host, SeedPolicy::Fixed(1));
    press(&mut live, buttons::INTERACT);
    assert_eq!(raw(host), None, "check 8: a null profile was written");
    press(&mut live, buttons::RUN);
    assert_eq!(raw(host), None, "check 8: an oversized profile was written");
    press(&mut live, buttons::START);
    live.begin_tick();
    let profile = live.session().launch().and_then(|l| l.profile.clone());
    let pad = profile
        .as_ref()
        .and_then(|p| p["pad"].as_str())
        .map_or(0, str::len);
    assert_eq!(
        pad, MAX_PROFILE_BYTES,
        "check 8: the oversized profile did not reach the next session"
    );
    host.put_raw(Counter::NAME, b"null");
    let (live, warning) = launch(host, SeedPolicy::Fixed(1));
    assert_eq!(warning, None, "check 8: a null save warned");
    assert!(
        live.session().launch().is_some_and(|l| l.profile.is_none()),
        "check 8: a null save is a profile"
    );
}

fn set_clock<S: ProfileStore>(
    live: &mut LiveSession<Counter, S, ScriptedClock>,
    day: u8,
    wall: i64,
) {
    let clock = live.driver_mut().expect("a launch session").clock_mut();
    (clock.today, clock.wall) = (LocalDate::new(2026, 12, day), wall);
}

fn idle<S: ProfileStore>(live: &mut LiveSession<Counter, S, ScriptedClock>, ticks: u32) {
    for _ in 0..ticks {
        press(live, 0);
    }
}

fn day_of<S: ProfileStore>(live: &LiveSession<Counter, S, ScriptedClock>) -> u32 {
    live.session().state().day
}

/// Check 2: an `END_SESSION` saves that tick's profile, keeps its events, and the next tick runs a new session.
pub fn check_2_an_end_saves_then_cycles<H: ConformanceHost>(host: &mut H) {
    for (seeds, same_seed) in [(SeedPolicy::Entropy, false), (SeedPolicy::Fixed(8), true)] {
        host.reset();
        let (mut live, _) = launch(host, seeds);
        let seed = live.session().record().seed;
        press(&mut live, buttons::ACTION | buttons::START);
        assert_eq!(
            raw(host),
            Some(br#"{"saves":1}"#.to_vec()),
            "check 2: the ending tick's save"
        );
        assert_eq!(
            live.session().events().len(),
            2,
            "check 2: the ending tick's events"
        );
        assert_eq!(
            live.session().tick_index(),
            1,
            "check 2: the session ended inside step"
        );
        assert!(!live.take_cycled(), "check 2: cycled before the next tick");
        press(&mut live, 0);
        assert!(live.take_cycled(), "check 2: no new session");
        assert!(!live.take_cycled(), "check 2: cycled reported twice");
        let state = live.session().state();
        assert_eq!(
            (state.entry, state.saves),
            (5, 1),
            "check 2: the new session's entry and profile"
        );
        assert_eq!(
            live.session().tick_index(),
            1,
            "check 2: the new session did not start at tick 0"
        );
        let new_seed = live.session().record().seed;
        assert_eq!(
            new_seed == seed,
            same_seed,
            "check 2: the new session's seed under {seeds:?}"
        );
    }
}

/// Check 3: a date change starts a new session only once the run in progress has ended.
pub fn check_3_a_date_change_waits_for_rest<H: ConformanceHost>(host: &mut H) {
    host.reset();
    let (mut live, _) = launch(host, SeedPolicy::Fixed(1));
    press(&mut live, buttons::SECONDARY);
    set_clock(&mut live, 13, 10_000);
    idle(&mut live, 30);
    assert_eq!(
        day_of(&live),
        20_261_212,
        "check 3: a run was cut short by a date change"
    );
    press(&mut live, buttons::SECONDARY);
    idle(&mut live, 11);
    assert!(live.take_cycled(), "check 3: no new session after the run");
    assert_eq!(day_of(&live), 20_261_213, "check 3: the new session's date");
    assert_eq!(
        live.session().state().entry,
        0,
        "check 3: the new session's entry"
    );
}

/// Check 4: a background at least the limit long, by either clock, starts a new session at rest; a shorter one,
/// or one during a run, does not (until the run ends).
pub fn check_4_long_backgrounds_restart_at_rest<H: ConformanceHost>(host: &mut H) {
    host.reset();
    let (mut live, _) = launch(host, SeedPolicy::Fixed(1));
    live.backgrounded();
    set_clock(&mut live, 12, 10_050);
    live.foregrounded(2);
    idle(&mut live, 25);
    assert!(!live.take_cycled(), "check 4: a short background restarted");
    live.backgrounded();
    set_clock(&mut live, 12, 10_200);
    live.foregrounded(0);
    press(&mut live, 0);
    assert!(
        live.take_cycled(),
        "check 4: a long background by the wall clock"
    );
    press(&mut live, buttons::SECONDARY);
    live.backgrounded();
    set_clock(&mut live, 12, 9_000);
    live.foregrounded(150);
    idle(&mut live, 25);
    assert!(!live.take_cycled(), "check 4: a background cut a run short");
    press(&mut live, buttons::SECONDARY);
    idle(&mut live, 11);
    assert!(
        live.take_cycled(),
        "check 4: a long background by monotonic time"
    );
}

/// Check 9: playback never writes, ends or restarts, and matches every recorded hash.
pub fn check_9_playback_never_writes<H: ConformanceHost>(host: &mut H) {
    host.reset();
    let (mut recorder, _) = launch(host, SeedPolicy::Fixed(3));
    for b in [buttons::ACTION, buttons::START] {
        press(&mut recorder, b);
    }
    let replay = recorder.session().record();
    host.put_raw(Counter::NAME, br#"{"saves":40}"#);
    let session = game::session::Session::from_replay(&replay, 10).expect("the recording plays");
    let mut live = LiveSession::<Counter, H::Store, ScriptedClock>::playback(session);
    for (t, inputs) in replay.inputs.iter().enumerate() {
        assert!(!live.begin_tick(), "check 9: playback started a session");
        assert_eq!(
            live.step(inputs).to_hex(),
            replay.hashes[t],
            "check 9: tick {t} differs"
        );
    }
    live.backgrounded();
    live.foregrounded(100_000);
    for _ in 0..30 {
        live.step(&Inputs::default());
    }
    assert!(!live.take_cycled(), "check 9: playback restarted");
    assert_eq!(
        raw(host),
        Some(br#"{"saves":40}"#.to_vec()),
        "check 9: playback wrote"
    );
}

/// Check 10: replacing the config relaunches with the latest profile; playback refuses it.
pub fn check_10_config_replacement_relaunches<H: ConformanceHost>(host: &mut H) {
    host.reset();
    let (mut live, _) = launch(host, SeedPolicy::Fixed(1));
    press(&mut live, buttons::ACTION);
    press(&mut live, buttons::ACTION);
    live.replace_config(json!(1))
        .expect("check 10: the replacement");
    assert!(
        live.take_cycled(),
        "check 10: the replacement is not a new session"
    );
    let state = live.session().state();
    assert_eq!(
        (state.saves, state.entry),
        (2, 0),
        "check 10: the replacement's context"
    );
    let replay = live.session().record();
    let session = game::session::Session::from_replay(&replay, 10).expect("the recording plays");
    let mut playback = LiveSession::<Counter, H::Store, ScriptedClock>::playback(session);
    assert!(
        playback.replace_config(json!(2)).is_err(),
        "check 10: playback replaced its session"
    );
}

/// Check 11: without a driver a session steps and records exactly as a bare session, and never opens the store.
pub fn check_11_without_a_driver_nothing_changes<H: ConformanceHost>(host: &mut H) {
    host.reset();
    let mut live = LiveSession::<Counter, H::Store, ScriptedClock>::live(json!(0), 6, None, 10)
        .expect("the counter launches");
    let mut bare = game::session::Session::<Counter>::from_json(json!(0), 6, 10).expect("bare");
    for b in [buttons::ACTION, buttons::START, 0, buttons::SECONDARY] {
        let mut inputs = Inputs::default();
        inputs.players[0].buttons = b;
        live.begin_tick();
        assert_eq!(
            live.step(&inputs),
            bare.step(&inputs),
            "check 11: hashes differ"
        );
    }
    assert_eq!(
        live.session().record(),
        bare.record(),
        "check 11: replays differ"
    );
    assert_eq!(raw(host), None, "check 11: the store was written");
}

/// Check 12: `begin_tick` starts a pending session once; repeated and unpaired background calls are harmless.
pub fn check_12_begin_tick_and_background_calls<H: ConformanceHost>(host: &mut H) {
    host.reset();
    let (mut live, _) = launch(host, SeedPolicy::Fixed(1));
    press(&mut live, buttons::START);
    assert!(
        live.begin_tick(),
        "check 12: begin_tick did not start the pending session"
    );
    assert!(
        !live.begin_tick(),
        "check 12: begin_tick started two sessions"
    );
    assert_eq!(
        live.session().tick_index(),
        0,
        "check 12: the new session ran before its inputs"
    );
    live.take_cycled();
    live.backgrounded();
    set_clock(&mut live, 12, 10_060);
    live.backgrounded();
    set_clock(&mut live, 12, 10_120);
    live.foregrounded(0);
    press(&mut live, 0);
    assert!(
        live.take_cycled(),
        "check 12: a second backgrounded moved the start"
    );
    live.foregrounded(100_000);
    idle(&mut live, 25);
    assert!(
        !live.take_cycled(),
        "check 12: an unpaired foregrounded restarted"
    );
}

/// Check 13: a profile `read_profile` accepts but `init_launched` refuses starts the session without it and is set
/// aside, so the first save never replaces it; if it cannot be set aside, nothing is written.
pub fn check_13_a_profile_the_game_refuses_is_set_aside<H: ConformanceHost>(host: &mut H) {
    let refused = br#"{"saves":"many"}"#;
    host.reset();
    host.put_raw(Counter::NAME, refused);
    let (mut live, _) = launch(host, SeedPolicy::Fixed(1));
    let warnings = live.take_warnings().join("; ");
    assert!(
        warnings.contains("set aside"),
        "check 13: the warning is {warnings:?}"
    );
    assert_eq!(
        saves(&live),
        0,
        "check 13: the refused profile reached the game"
    );
    assert_eq!(
        host.asides(Counter::NAME),
        vec![refused.to_vec()],
        "check 13: the set-aside copy"
    );
    press(&mut live, buttons::ACTION);
    assert_eq!(
        raw(host),
        Some(br#"{"saves":1}"#.to_vec()),
        "check 13: saving after the set-aside"
    );
    host.reset();
    host.put_raw(Counter::NAME, refused);
    host.fault(Fault::FailAside);
    let (mut live, _) = launch(host, SeedPolicy::Fixed(1));
    press(&mut live, buttons::ACTION);
    host.fault(Fault::None);
    press(&mut live, buttons::ACTION);
    assert_eq!(
        raw(host),
        Some(refused.to_vec()),
        "check 13: a profile that was not set aside was overwritten"
    );
}
