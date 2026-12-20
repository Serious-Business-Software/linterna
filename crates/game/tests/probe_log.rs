//! Replay-queries contract test 7, RQ-4a part, on `Session` directly: probes reach a probed step's filters with their
//! values, a kindless filter sees every kind, only wanted probes run their closures, a plain step runs none, a probe
//! inside a shell's tick is offered, and the per-tick cap and listing switch count without running closures.

use fixed::{Fx, WorldPos};
use game::probe::{MAX_PROBE_FILTERS, MAX_PROBES_PER_TICK, Probe, ProbeLog};
use game::session::Session;
use game::{ConfigError, DrawList, Game, Inputs, Shell, StateHasher, TickCtx, View, buttons};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::cell::Cell;

thread_local! {
    static CALLS: Cell<[u32; 3]> = const { Cell::new([0; 3]) };
}

fn called(kind: usize) {
    CALLS.with(|c| {
        let mut n = c.get();
        n[kind] += 1;
        c.set(n);
    });
}

fn calls() -> [u32; 3] {
    CALLS.with(Cell::get)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
struct ProbeConfig {
    burst: u32,
}

#[derive(Clone, Debug, Default, Serialize)]
struct ProbeState {
    x: i32,
    ticks: u32,
    burst: u32,
}

struct ProbeGame;

impl Game for ProbeGame {
    type Config = ProbeConfig;
    type State = ProbeState;
    const NAME: &'static str = "toy-probe";
    const TICK_RATE: u32 = 60;

    fn init(config: &Self::Config, _seed: u32) -> Result<Self::State, ConfigError> {
        let burst = config.burst;
        Ok(ProbeState {
            burst,
            ..ProbeState::default()
        })
    }

    fn tick(state: &mut Self::State, inputs: &Inputs, ctx: &mut TickCtx) {
        state.x += i32::from(inputs.players[0].axis[0]) + 1;
        let (x, t) = (state.x, state.ticks);
        ctx.probe("a.step", 0, || {
            called(0);
            json!({"x": x})
        });
        ctx.probe("b.look", t % 2, || {
            called(1);
            json!({"tick": t})
        });
        for i in 0..state.burst {
            ctx.probe("c.burst", i, || {
                called(2);
                json!(i)
            });
        }
        state.ticks += 1;
    }

    fn hash(state: &Self::State, h: &mut StateHasher) {
        h.write_i32(state.x);
        h.write_u32(state.ticks);
    }

    fn draw(_state: &Self::State, _out: &mut DrawList) {}

    fn view(_state: &Self::State) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(10),
        }
    }
}

fn session(burst: u32) -> Session<ProbeGame> {
    Session::<ProbeGame>::new(ProbeConfig { burst }, 3, 60).unwrap()
}

#[test]
fn a_probed_step_gives_each_filter_its_probes_with_values() {
    let mut s = session(0);
    let mut log = ProbeLog::new();
    let (a, any, b1) = (
        log.add(Some("a.step"), None).unwrap(),
        log.add(None, None).unwrap(),
        log.add(Some("b.look"), Some(1)).unwrap(),
    );
    s.step_probed(&Inputs::default(), &mut log);
    let seen = log.take();
    let a_step = Probe {
        kind: "a.step",
        id: 0,
        value: json!({"x": 1}),
    };
    let b_look = Probe {
        kind: "b.look",
        id: 0,
        value: json!({"tick": 0}),
    };
    assert_eq!(seen[a].probes, vec![a_step.clone()]);
    assert_eq!(
        seen[any].probes,
        vec![a_step, b_look],
        "a kindless filter sees every kind, in order"
    );
    assert!(seen[b1].probes.is_empty(), "b.look has id 0 on tick 0");
    s.step_probed(&Inputs::default(), &mut log);
    let seen = log.take();
    assert_eq!(seen[b1].probes[0].value, json!({"tick": 1}));
    assert_eq!(
        seen[a].probes[0].value,
        json!({"x": 2}),
        "take empties the filters for the next step"
    );
}

#[test]
fn only_wanted_probes_run_their_closures_and_plain_steps_run_none() {
    let (mut plain, mut probed) = (session(4), session(4));
    let before = calls();
    for _ in 0..50 {
        plain.step(&Inputs::default());
    }
    assert_eq!(calls(), before, "a plain step never runs a probe closure");
    let mut log = ProbeLog::new();
    log.add(Some("a.step"), None).unwrap();
    for _ in 0..50 {
        probed.step_probed(&Inputs::default(), &mut log);
    }
    let after = calls();
    assert_eq!(
        [
            after[0] - before[0],
            after[1] - before[1],
            after[2] - before[2]
        ],
        [50, 0, 0]
    );
    assert_eq!(
        plain.hash(),
        probed.hash(),
        "probing does not change the simulation"
    );
    assert_eq!(plain.record().hashes, probed.record().hashes);
}

#[test]
fn a_probe_inside_a_shell_tick_is_offered() {
    let mut s = Session::<Shell<ProbeGame>>::new(ProbeConfig::default(), 1, 60).unwrap();
    let mut start = Inputs::default();
    start.players[0].buttons = buttons::START;
    let mut log = ProbeLog::new();
    log.add(Some("a.step"), None).unwrap();
    s.step_probed(&start, &mut log);
    log.take();
    s.step_probed(&Inputs::default(), &mut log);
    let seen = log.take();
    assert_eq!(
        seen[0].probes.len(),
        1,
        "the inner game's probe reaches the log: {seen:?}"
    );
    assert_eq!(seen[0].probes[0].kind, "a.step");
}

#[test]
fn the_cap_and_the_listing_switch_count_without_running_closures() {
    let burst = MAX_PROBES_PER_TICK as u32 + 6;
    let mut s = session(burst);
    let mut log = ProbeLog::new();
    let c = log.add(Some("c.burst"), None).unwrap();
    let a = log.add(Some("a.step"), None).unwrap();
    let quiet = log.add(Some("b.look"), None).unwrap();
    log.set_listing(quiet, false);
    let before = calls();
    s.step_probed(&Inputs::default(), &mut log);
    let after = calls();
    let seen = log.take();
    assert_eq!(seen[c].probes.len(), MAX_PROBES_PER_TICK);
    assert_eq!((seen[c].dropped, seen[c].unlisted), (6, 0));
    assert_eq!(
        after[2] - before[2],
        MAX_PROBES_PER_TICK as u32,
        "dropped probes run no closure"
    );
    assert_eq!(
        seen[a].probes.len(),
        1,
        "a busy kind does not crowd out another"
    );
    assert_eq!((seen[quiet].probes.len(), seen[quiet].unlisted), (0, 1));
    assert_eq!(
        after[1], before[1],
        "a filter that is not listing runs no closure"
    );
    let ids: Vec<u32> = seen[c].probes.iter().map(|p| p.id).collect();
    assert_eq!(
        ids,
        (0..MAX_PROBES_PER_TICK as u32).collect::<Vec<_>>(),
        "the first ones are kept"
    );
}

#[test]
fn a_log_holds_at_most_its_filter_limit() {
    let mut log = ProbeLog::new();
    for i in 0..MAX_PROBE_FILTERS {
        assert_eq!(log.add(None, Some(i as u32)), Some(i));
    }
    assert_eq!(log.add(None, None), None);
}
