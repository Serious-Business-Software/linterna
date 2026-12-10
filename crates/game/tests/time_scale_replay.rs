//! A game that uses hit stop and slow motion stays deterministic: the same inputs give the same hashes, a replay
//! verifies, a seek lands on the same state, and a frozen state draws the same frame every tick.

use fixed::{Fx, StateHash, WorldPos};
use game::replay::{load_game_replay, verify};
use game::session::Session;
use game::{
    ButtonEdges, Color, ConfigError, DrawItem, DrawList, Game, Inputs, StateHasher, TickCtx,
    TimeScale, View, buttons,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, JsonSchema)]
struct FeelConfig {
    freeze: u32,
}

#[derive(Clone, Serialize)]
struct FeelState {
    freeze: u32,
    edges: ButtonEdges,
    time: TimeScale,
    /// Moves one unit each update.
    x: i32,
    /// Counts every tick, frozen or not.
    ticks: u32,
}

struct Feel;

impl Game for Feel {
    type Config = FeelConfig;
    type State = FeelState;
    const NAME: &'static str = "feel";
    const TICK_RATE: u32 = 60;

    fn init(config: &FeelConfig, _seed: u32) -> Result<FeelState, ConfigError> {
        Ok(FeelState {
            freeze: config.freeze,
            edges: ButtonEdges::default(),
            time: TimeScale::default(),
            x: 0,
            ticks: 0,
        })
    }

    fn tick(state: &mut FeelState, inputs: &Inputs, _ctx: &mut TickCtx) {
        state.edges.update(inputs);
        state.ticks += 1;
        if state.time.tick() {
            state.x += 1;
            // A heavy hit freezes from the next tick; START slows the next 12 ticks to a third.
            if state.edges.pressed(0, buttons::ACTION) {
                state.time.hit_stop(state.freeze);
            }
            if state.edges.pressed(0, buttons::START) {
                state.time.slow_every(3, 12);
            }
        }
    }

    fn hash(state: &FeelState, h: &mut StateHasher) {
        state.edges.hash_into(h);
        h.write(&state.time);
        h.write_u32(state.x as u32);
        h.write_u32(state.ticks);
    }

    fn draw(state: &FeelState, out: &mut DrawList) {
        out.push(
            0,
            false,
            DrawItem::Circle {
                center: WorldPos::from_units(Fx::from_int(state.x), Fx::ZERO),
                radius: Fx::ONE,
                color: Color::White,
            },
        );
    }

    fn view(_state: &FeelState) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(9),
        }
    }
}

/// ACTION goes down on tick 3 and 30, START on tick 50; nothing else.
fn input_at(t: u32) -> Inputs {
    let mut i = Inputs::default();
    i.players[0].buttons = match t {
        3 | 30 => buttons::ACTION,
        50 => buttons::START,
        _ => 0,
    };
    i
}

fn run(freeze: u32, n: u32) -> (Session<Feel>, Vec<StateHash>) {
    let mut s = Session::<Feel>::new(FeelConfig { freeze }, 5, 16).unwrap();
    let hashes = (0..n).map(|t| s.step(&input_at(t))).collect();
    (s, hashes)
}

#[test]
fn freeze_and_slow_motion_land_on_exact_ticks() {
    let (s, _) = run(6, 80);
    let state = s.state();
    assert_eq!(state.ticks, 80);
    // 80 ticks, two hit stops of 6 frozen ticks, and 12 slowed ticks of which 4 run.
    assert_eq!(state.x, 80 - 12 - 8);
    assert_eq!(state.time.updates(), 60);
    assert!(!state.time.frozen());
}

#[test]
fn the_same_inputs_give_the_same_hashes_and_the_replay_verifies() {
    let (a, ha) = run(6, 80);
    let (_, hb) = run(6, 80);
    assert_eq!(ha, hb);
    // A different hit stop length changes the state, so the time scale is really in the hash.
    let (_, hc) = run(7, 80);
    assert_ne!(ha.last(), hc.last());
    assert_eq!(ha[..3], hc[..3]);

    let replay = a.record();
    assert_eq!(verify::<Feel>(&replay).unwrap(), None);
    let json = serde_json::to_string(&replay).unwrap();
    let back = load_game_replay(&json).unwrap();
    assert_eq!(verify::<Feel>(&back).unwrap(), None);
}

#[test]
fn a_seek_into_a_hit_stop_reproduces_it() {
    let (mut s, hashes) = run(6, 80);
    // Tick 3's update starts the freeze, so ticks 4 to 9 are frozen.
    assert_eq!(s.seek(6).unwrap(), hashes[5]);
    assert!(s.state().time.frozen());
    assert_eq!(s.state().time.hit_stop_left(), 4);
    for t in 6..80 {
        assert_eq!(s.step(&input_at(t)), hashes[t as usize]);
    }
}

#[test]
fn a_frozen_state_draws_the_same_frame_every_tick() {
    let mut s = Session::<Feel>::new(FeelConfig { freeze: 6 }, 5, 16).unwrap();
    for t in 0..4 {
        s.step(&input_at(t));
    }
    let mut first = DrawList::default();
    Feel::draw(s.state(), &mut first);
    for t in 4..10 {
        assert!(s.state().time.frozen(), "tick {t}");
        s.step(&input_at(t));
        let mut list = DrawList::default();
        Feel::draw(s.state(), &mut list);
        assert_eq!(list, first, "tick {t}");
    }
    s.step(&input_at(10));
    let mut moved = DrawList::default();
    Feel::draw(s.state(), &mut moved);
    assert_ne!(moved, first);
}
