//! Rewind review fixes (ML-10a): seeking keeps the session's pending end as the tick seeked to left it, and Shift
//! follows the window's modifier state rather than key releases that may go elsewhere.

use game::launch::{Capabilities, LaunchContext, LocalDate};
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

use runtime::input::KeyCode;
use runtime::rewind::{REWIND_KEY, Rewind};

type Live = LiveSession<Visits, MemoryProfile, ScriptedClock>;

fn live() -> Live {
    let clock = ScriptedClock {
        today: LocalDate::new(2026, 12, 12),
        wall: 10_000,
        next_entropy: 100,
    };
    let (driver, _) = LaunchDriver::live::<Visits>(
        Some(MemoryProfile::default()),
        clock,
        Capabilities::none(),
        SeedPolicy::Entropy,
    );
    Live::live(json!(1), 7, Some(driver), 10).unwrap()
}

fn press(button: u16) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].buttons = button;
    inputs
}

#[test]
fn a_rewind_that_comes_back_to_an_end_keeps_it() {
    let mut l = live();
    for _ in 0..20 {
        l.step(&Inputs::default());
    }
    l.step(&press(buttons::START));
    assert_eq!(l.session().tick_index(), 21);
    let mut r = Rewind::<Visits>::new();
    assert!(r.handle_key(&mut l, REWIND_KEY, true));
    r.handle_key(&mut l, REWIND_KEY, false);
    r.handle_key(&mut l, KeyCode::ArrowLeft, true);
    r.handle_key(&mut l, KeyCode::ArrowRight, true);
    r.handle_key(&mut l, REWIND_KEY, true);
    assert_eq!(l.session().tick_index(), 21);
    assert!(
        l.begin_tick(),
        "the end the last tick asked for still starts the next session"
    );
    assert_eq!(l.session().launch().unwrap().entry, 4);
}

#[test]
fn a_rewind_before_an_end_drops_it_until_a_branch_ends_again() {
    let mut l = live();
    for _ in 0..20 {
        l.step(&Inputs::default());
    }
    l.step(&press(buttons::START));
    l.seek(10).unwrap();
    assert!(!l.begin_tick(), "the tick that ended is undone");
    l.step(&press(buttons::START));
    assert!(l.begin_tick());
}

#[test]
fn shift_follows_the_window_modifiers() {
    let mut l = live();
    for _ in 0..40 {
        l.step(&Inputs::default());
    }
    let mut r = Rewind::<Visits>::new();
    r.handle_key(&mut l, REWIND_KEY, true);
    r.handle_key(&mut l, KeyCode::ShiftLeft, true);
    // The release went to the console or another window; the modifier state says Shift is up.
    r.set_shift(false);
    r.handle_key(&mut l, KeyCode::ArrowLeft, true);
    assert_eq!(l.session().tick_index(), 39);
    r.set_shift(true);
    r.handle_key(&mut l, KeyCode::ArrowLeft, true);
    assert_eq!(l.session().tick_index(), 29);
}
