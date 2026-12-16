//! Profile scopes in `tick` and `draw`: nested recording, per-tick cap, determinism with and
//! without a time source, `Shell<G>` forwarding, backward-clock clamping, and panic recovery.

use fixed::{Fx, WorldPos};
use game::profile::{MAX_SCOPES_PER_TICK, ProfileClock, ScopeRecorder, ScopeSample};
use game::session::Session;
use game::{
    Color, ConfigError, DrawItem, DrawList, Game, Inputs, Shell, StateHasher, TickCtx, View,
    buttons,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

struct StepClock {
    now: AtomicU64,
    step: u64,
}

impl StepClock {
    fn new(start: u64, step: u64) -> Arc<Self> {
        Arc::new(Self {
            now: AtomicU64::new(start),
            step,
        })
    }
}

impl ProfileClock for StepClock {
    fn now_ns(&self) -> u64 {
        self.now.fetch_add(self.step, Ordering::Relaxed)
    }
}

struct ScriptedClock {
    times: Vec<u64>,
    index: AtomicU64,
}

impl ScriptedClock {
    fn new(times: Vec<u64>) -> Arc<Self> {
        Arc::new(Self {
            times,
            index: AtomicU64::new(0),
        })
    }
}

impl ProfileClock for ScriptedClock {
    fn now_ns(&self) -> u64 {
        let i = self.index.fetch_add(1, Ordering::Relaxed) as usize;
        self.times
            .get(i)
            .copied()
            .unwrap_or_else(|| self.times.last().copied().unwrap_or(0))
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
struct ToyConfig {
    extra_scopes: usize,
}

#[derive(Clone, Debug, Default, Serialize)]
struct ToyState {
    x: i32,
    ticks: u32,
    extra_scopes: usize,
}

struct ToyGame;

impl Game for ToyGame {
    type Config = ToyConfig;
    type State = ToyState;
    const NAME: &'static str = "toy-profile";
    const TICK_RATE: u32 = 60;

    fn init(config: &Self::Config, _seed: u32) -> Result<Self::State, ConfigError> {
        Ok(ToyState {
            x: 0,
            ticks: 0,
            extra_scopes: config.extra_scopes,
        })
    }

    fn tick(state: &mut Self::State, inputs: &Inputs, ctx: &mut TickCtx) {
        let moved = ctx.scope("physics", |ctx| {
            let delta = ctx.scope("broadphase", |ctx| {
                let r = (ctx.rand(1, state.ticks) % 5) as i32;
                let axis = i32::from(inputs.players[0].axis[0]);
                axis + r
            });
            ctx.emit("moved", state.ticks, delta);
            delta
        });
        ctx.scope("ai", |ctx| {
            state.x = state.x.wrapping_add(moved);
            for _ in 0..state.extra_scopes {
                ctx.scope("unit", |_| {});
            }
        });
        state.ticks += 1;
    }

    fn hash(state: &Self::State, h: &mut StateHasher) {
        h.write_i32(state.x);
        h.write_u32(state.ticks);
    }

    fn draw(state: &Self::State, out: &mut DrawList) {
        out.scope("world", |out| {
            out.scope("sprites", |out| {
                out.push(
                    1,
                    false,
                    DrawItem::Circle {
                        center: WorldPos::from_units(Fx::from_int(state.x), Fx::ZERO),
                        radius: Fx::ONE,
                        color: Color::White,
                    },
                );
            });
        });
    }

    fn view(_state: &Self::State) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(10),
        }
    }
}

#[test]
fn nested_scopes_record_in_tick_and_draw() {
    let clock = StepClock::new(1_000, 100);
    let mut recorder = ScopeRecorder::new(clock);
    let mut session = Session::<ToyGame>::new(ToyConfig::default(), 7, 60).unwrap();

    session.step_profiled(&Inputs::default(), &mut recorder);
    let tick_profile = recorder.take_profile();
    assert_eq!(tick_profile.dropped, 0);
    assert_eq!(
        tick_profile.scopes,
        vec![
            // physics enters at 1000, broadphase 1100..1200, physics exits at 1300
            ScopeSample {
                name: "physics",
                parent: None,
                depth: 0,
                start_ns: 1_000,
                duration_ns: 300,
            },
            ScopeSample {
                name: "broadphase",
                parent: Some(0),
                depth: 1,
                start_ns: 1_100,
                duration_ns: 100,
            },
            // ai enters at 1400, exits at 1500
            ScopeSample {
                name: "ai",
                parent: None,
                depth: 0,
                start_ns: 1_400,
                duration_ns: 100,
            },
        ]
    );

    let mut list = DrawList::default();
    list.with_profiler(&mut recorder, |out| ToyGame::draw(session.state(), out));
    let draw_profile = recorder.take_profile();
    assert_eq!(draw_profile.dropped, 0);
    assert_eq!(
        draw_profile.scopes,
        vec![
            ScopeSample {
                name: "world",
                parent: None,
                depth: 0,
                start_ns: 1_600,
                duration_ns: 300,
            },
            ScopeSample {
                name: "sprites",
                parent: Some(0),
                depth: 1,
                start_ns: 1_700,
                duration_ns: 100,
            },
        ]
    );
    assert_eq!(list.items().len(), 1);
}

#[test]
fn scopes_in_shell_game_record_through_at_seed_tick() {
    let clock = StepClock::new(0, 50);
    let mut recorder = ScopeRecorder::new(clock);
    let mut session = Session::<Shell<ToyGame>>::new(ToyConfig::default(), 1, 60).unwrap();

    // Press Start to enter ShellPhase::Playing.
    let mut start = Inputs::default();
    start.players[0].buttons = buttons::START;
    session.step_profiled(&start, &mut recorder);
    recorder.reset();

    session.step_profiled(&Inputs::default(), &mut recorder);
    let names: Vec<&str> = recorder.profile().scopes.iter().map(|s| s.name).collect();
    assert_eq!(names, vec!["physics", "broadphase", "ai"]);
}

#[test]
fn scope_cap_counts_extra_scopes_without_storing() {
    let clock = StepClock::new(0, 10);
    let mut recorder = ScopeRecorder::new(clock);
    // ToyGame enters 3 base scopes ("physics", "broadphase", "ai") plus extra_scopes "unit" scopes.
    let extra = MAX_SCOPES_PER_TICK + 4;
    let mut session = Session::<ToyGame>::new(
        ToyConfig {
            extra_scopes: extra,
        },
        1,
        60,
    )
    .unwrap();

    session.step_profiled(&Inputs::default(), &mut recorder);
    let profile = recorder.take_profile();
    assert_eq!(profile.scopes.len(), MAX_SCOPES_PER_TICK);
    assert_eq!(profile.dropped, 7);
    // The outer "ai" scope (index 2) was stored before the cap and still closed properly.
    assert_eq!(profile.scopes[2].name, "ai");
    assert!(profile.scopes[2].duration_ns > 0);
}

#[test]
fn profiling_never_changes_hashes_events_draw_lists_or_replays() {
    let mut plain = Session::<ToyGame>::new(ToyConfig { extra_scopes: 5 }, 42, 10).unwrap();
    let mut profiled = Session::<ToyGame>::new(ToyConfig { extra_scopes: 5 }, 42, 10).unwrap();
    let mut recorder = ScopeRecorder::new(StepClock::new(100, 17));

    for tick in 0..60u32 {
        let mut inputs = Inputs::default();
        inputs.players[0].axis[0] = ((tick % 3) as i8) - 1;
        let h_plain = plain.step(&inputs);
        recorder.reset();
        let h_prof = profiled.step_profiled(&inputs, &mut recorder);
        assert_eq!(h_plain, h_prof, "hash must match at tick {tick}");
        assert_eq!(plain.events(), profiled.events());

        let mut list_plain = DrawList::default();
        ToyGame::draw(plain.state(), &mut list_plain);
        let mut list_prof = DrawList::default();
        list_prof.with_profiler(&mut recorder, |out| ToyGame::draw(profiled.state(), out));
        assert_eq!(list_plain, list_prof);
        assert!(!recorder.profile().scopes.is_empty());
    }

    assert_eq!(plain.record(), profiled.record());
}

#[test]
fn backward_clock_clamps_duration_to_zero() {
    let clock = ScriptedClock::new(vec![500, 300]);
    let mut recorder = ScopeRecorder::new(clock);
    recorder.scope("backwards", |_| {});
    assert_eq!(recorder.profile().scopes.len(), 1);
    assert_eq!(recorder.profile().scopes[0].duration_ns, 0);
}

#[test]
fn panic_inside_scope_restores_recorder_and_balances_stack() {
    let clock = StepClock::new(100, 25);
    let mut recorder = ScopeRecorder::new(clock);
    let mut list = DrawList::default();
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        list.with_profiler(&mut recorder, |out| {
            out.scope("outer", |out| {
                out.scope("inner", |_| {
                    panic!("simulated draw panic");
                });
            });
        });
    }));
    assert!(caught.is_err());

    // Both outer and inner scopes unwound cleanly, and recorder is restored and usable.
    let profile = recorder.take_profile();
    assert_eq!(profile.scopes.len(), 2);
    assert_eq!(profile.scopes[0].name, "outer");
    assert_eq!(profile.scopes[1].name, "inner");
    assert!(profile.scopes[0].duration_ns > 0);

    // Subsequent recording starts at depth 0 again.
    recorder.scope("after", |_| {});
    assert_eq!(recorder.profile().scopes.len(), 1);
    assert_eq!(recorder.profile().scopes[0].depth, 0);
    assert_eq!(recorder.profile().scopes[0].parent, None);
}
