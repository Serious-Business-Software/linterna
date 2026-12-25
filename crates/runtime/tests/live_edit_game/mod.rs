//! The scratch game of the live edit tests: it walks by its config's speed, counts a profile's wins, ends its session
//! at a distance, reads a pack and hears a service.

use game::content::{ContentSet, Limits, Pack};
use game::launch::{Capabilities, HostProfile, LaunchContext, LocalDate};
use game::save::SaveGame;
use game::session::Session;
use game::{ConfigError, Game, Inputs, SignalKind, StateHasher, TickCtx, buttons};
use runtime::launch::{LaunchDriver, LiveSession, MemoryProfile, ScriptedClock, SeedPolicy};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::cell::Cell;

/// `[speed, end]`: the speed a tick, 1 to 100 (over 50 only with the `fast` pack, over 10 at entry 9), and the
/// distance that ends the session into entry 4 (0 for never). ACTION wins and saves the profile, START ends the
/// session. With `TUNES` it retunes; without, `retune` spoils the state it is given and says `false`.
pub struct Walker<const TUNES: bool>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Walk {
    pub speed: u32,
    pub end: u32,
    pub at: u32,
    pub noise: u32,
    pub wins: u64,
    pub day: u32,
    pub entry: u32,
    pub fast: bool,
    pub heard: u32,
}

pub const NEWS: SignalKind = SignalKind::status("radio.status");

thread_local! {
    /// How many times this test opened a session.
    pub static INITS: Cell<u32> = const { Cell::new(0) };
}

impl<const TUNES: bool> Game for Walker<TUNES> {
    type Config = [u32; 2];
    type State = Walk;
    const NAME: &'static str = "walker";
    const TICK_RATE: u32 = 60;
    const LAUNCH_CONTEXT: bool = true;

    fn init(config: &[u32; 2], seed: u32) -> Result<Walk, ConfigError> {
        Self::init_content(config, seed, None, ContentSet::empty_ref())
    }

    fn init_content(
        &[speed, end]: &[u32; 2],
        _: u32,
        launch: Option<&LaunchContext>,
        content: &ContentSet,
    ) -> Result<Walk, ConfigError> {
        INITS.set(INITS.get() + 1);
        let fast = content.file("fast.txt").is_some();
        let launch = launch.cloned().unwrap_or_default();
        let min = if launch.entry == 9 { 11 } else { 1 };
        ConfigError::range("speed", speed, min, if fast { 100 } else { 50 })?;
        Ok(Walk {
            speed,
            end,
            at: 0,
            noise: 0,
            wins: launch.profile.and_then(|p| p.as_u64()).unwrap_or(0),
            day: launch.date.map_or(0, LocalDate::yyyymmdd),
            entry: launch.entry,
            fast,
            heard: 0,
        })
    }

    fn retune(state: &mut Walk, &[speed, end]: &[u32; 2]) -> bool {
        (state.speed, state.end) = (speed, end);
        if !TUNES {
            state.at = 9999;
        }
        TUNES
    }

    fn tick(state: &mut Walk, inputs: &Inputs, ctx: &mut TickCtx) {
        let player = inputs.players[0];
        let before = state.at;
        state.at += state.speed * u32::from(player.axis[0] > 0);
        state.noise ^= ctx.rand(1, 0).rotate_left(state.at % 32);
        state.heard += u32::from(inputs.signal.is_some());
        if player.buttons & buttons::ACTION != 0 {
            state.wins += 1;
            ctx.save_profile();
        }
        let arrived = state.end > 0 && before < state.end && state.at >= state.end;
        if arrived || player.buttons & buttons::START != 0 {
            ctx.end_session(4);
        }
    }

    fn hash(state: &Walk, h: &mut StateHasher) {
        for v in [state.speed, state.end, state.at, state.noise, state.day] {
            h.write_u32(v);
        }
        for v in [state.wins as u32, state.entry, state.heard] {
            h.write_u32(v);
        }
    }

    fn profile(state: &Walk) -> Option<Value> {
        Some(json!(state.wins))
    }

    fn adopt_profile(state: &mut Walk, host: HostProfile<'_>) -> Result<(), String> {
        if let HostProfile::Latest(profile) = host {
            state.wins = profile.as_u64().unwrap_or(0);
        }
        Ok(())
    }
}

impl<const TUNES: bool> SaveGame for Walker<TUNES> {}

pub type Live<const TUNES: bool> = LiveSession<Walker<TUNES>, MemoryProfile, ScriptedClock>;

pub const SEED: u32 = 77;

/// The pack that allows speeds over 50.
pub fn packs() -> ContentSet {
    let json = br#"{"format":1,"id":"fast","version":"1.0.0","game":"walker","title":"Fast"}"#;
    let files = vec![("fast.txt".to_string(), b"yes".to_vec())];
    let pack = Pack::from_files("fast", json, files, &Limits::DEFAULT).unwrap();
    ContentSet::new("walker", vec![pack], &Limits::DEFAULT).unwrap()
}

/// 11 December, entry `entry`, a profile of 5 wins.
pub fn context(entry: u32) -> LaunchContext {
    LaunchContext {
        date: LocalDate::new(2026, 12, 11),
        entry,
        profile: Some(json!(5)),
        ..LaunchContext::default()
    }
}

/// A session at tick 0 on `config` with the pack and `context(entry)`.
pub fn session<const TUNES: bool>(config: [u32; 2], entry: u32) -> Session<Walker<TUNES>> {
    Session::with_content(config, SEED, Some(context(entry)), packs(), 60).unwrap()
}

/// `session` being played, by a host that keeps no profile.
pub fn plain<const TUNES: bool>(config: [u32; 2]) -> Live<TUNES> {
    Live::from_session(session(config, 2), None, 60).unwrap()
}

/// A driver on 12 December whose stored profile has 5 wins and whose sessions get other seeds than `SEED`.
pub fn driver<const TUNES: bool>() -> LaunchDriver<MemoryProfile, ScriptedClock> {
    let clock = ScriptedClock {
        today: LocalDate::new(2026, 12, 12),
        wall: 10_000,
        next_entropy: 100,
    };
    let store = MemoryProfile {
        text: Some(b"5".to_vec()),
        ..MemoryProfile::default()
    };
    let none = Capabilities::none();
    LaunchDriver::live::<Walker<TUNES>>(Some(store), clock, none, SeedPolicy::Entropy).0
}

/// A session from `driver`, without packs.
pub fn launched<const TUNES: bool>(config: [u32; 2]) -> Live<TUNES> {
    Live::live(json!(config), 1, Some(driver::<TUNES>()), 60).unwrap()
}

/// Walks right two ticks of three, and wins at every `win`th tick (0 for never).
pub fn input(tick: u32, win: u32) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].axis = [i8::from(!tick.is_multiple_of(3)), 0];
    if win > 0 && tick % win == win - 1 {
        inputs.players[0].buttons = buttons::ACTION;
    }
    inputs
}

pub fn press(button: u16) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].buttons = button;
    inputs
}

pub fn play<const TUNES: bool>(live: &mut Live<TUNES>, ticks: u32, win: u32) {
    for _ in 0..ticks {
        live.step(&input(live.session().tick_index(), win));
    }
}

/// `session`'s replay, re-run from its start, reaches the same hashes.
pub fn verifies<const TUNES: bool>(session: &Session<Walker<TUNES>>) {
    let replay = session.try_record().unwrap();
    let launch = replay.launch.clone();
    let config = replay.config.clone();
    let content = session.content().clone();
    let mut again =
        Session::<Walker<TUNES>>::from_json_in(config, replay.seed, launch, content, 60).unwrap();
    for (inputs, hash) in replay.inputs.iter().zip(&replay.hashes) {
        assert_eq!(&again.step(inputs).to_hex(), hash);
    }
}
