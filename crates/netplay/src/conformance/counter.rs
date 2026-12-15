//! Conformance test games: `Counter` (with `SaveGame`), `PlainCounter` (without) and `CounterDrift`.

use fixed::{Fx, WorldPos, mix32};
use game::save::SaveGame;
use game::{ConfigError, DrawList, Game, Inputs, Netplay, PlayerInput, StateHasher, TickCtx, View};
use serde::{Deserialize, Serialize};

/// Default tick on which [`CounterDrift`] adds 1 to its state (conformance test 24).
pub const DEFAULT_DRIFT_TICK: u32 = 500;

/// Shared state for [`Counter`] and [`CounterDrift`]: a running hash of inputs, tick and `connected`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CounterState {
    pub tick: u32,
    pub hash_a: u32,
    pub hash_b: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drift_at: Option<u32>,
}

/// State for [`PlainCounter`] (deliberately omits `Deserialize` and [`SaveGame`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct PlainCounterState(pub CounterState);

fn init_counter(seed: u32, drift_at: Option<u32>) -> CounterState {
    CounterState {
        tick: 0,
        hash_a: mix32(seed ^ 0x9E37_79B9),
        hash_b: mix32(seed ^ 0x85EB_CA6B),
        drift_at,
    }
}

fn step_counter(state: &mut CounterState, inputs: &Inputs, ctx: &mut TickCtx) {
    let mut h = StateHasher::new();
    h.write(&state.hash_a);
    h.write(&state.hash_b);
    h.write(&ctx.tick());
    for slot in 0..4 {
        h.write(&inputs.connected(slot));
        let p = inputs.players[slot];
        h.write(&p.axis);
        h.write(&p.buttons);
        h.write(&inputs.aim[slot]);
        let ptr = inputs.pointer(slot);
        h.write(&ptr.map(|m| (m.pos, m.buttons, m.wheel)));
        if p != PlayerInput::default() || inputs.aim[slot].is_some() || ptr.is_some() {
            let val = i32::from(p.buttons)
                | ((i32::from(p.axis[0]) & 0xff) << 16)
                | ((i32::from(p.axis[1]) & 0xff) << 24);
            ctx.emit("slot_input", slot as u32, val);
        }
    }
    h.write(&(inputs.ui.is_some(), inputs.ui_player() as u8));
    let next = h.finish();
    state.hash_a = next.a;
    state.hash_b = next.b;
    if state.drift_at == Some(ctx.tick()) {
        state.hash_a = state.hash_a.wrapping_add(1);
    }
    state.tick += 1;
}

fn hash_counter(state: &CounterState, h: &mut StateHasher) {
    h.write(&state.tick);
    h.write(&state.hash_a);
    h.write(&state.hash_b);
}

fn default_view() -> View {
    View {
        center: WorldPos::default(),
        half_height: Fx::ONE,
    }
}

/// Deterministic test game whose state is a running hash of inputs, tick and `connected`, with [`SaveGame`].
pub struct Counter;

impl Game for Counter {
    type Config = Option<u32>;
    type State = CounterState;
    const NAME: &'static str = "counter";
    const TICK_RATE: u32 = 60;
    const NETPLAY: Netplay = Netplay::players(1, 4).drop_in(true);

    fn init(_config: &Option<u32>, seed: u32) -> Result<CounterState, ConfigError> {
        Ok(init_counter(seed, None))
    }

    fn tick(state: &mut CounterState, inputs: &Inputs, ctx: &mut TickCtx) {
        step_counter(state, inputs, ctx);
    }

    fn hash(state: &CounterState, h: &mut StateHasher) {
        hash_counter(state, h);
    }

    fn draw(_state: &CounterState, _out: &mut DrawList) {}

    fn view(_state: &CounterState) -> View {
        default_view()
    }
}

impl SaveGame for Counter {}

/// Identical rules to [`Counter`], without [`SaveGame`], for testing input-only late join catch-up.
pub struct PlainCounter;

impl Game for PlainCounter {
    type Config = Option<u32>;
    type State = PlainCounterState;
    const NAME: &'static str = "counter";
    const TICK_RATE: u32 = 60;
    const NETPLAY: Netplay = Netplay::players(1, 4).drop_in(true);

    fn init(_config: &Option<u32>, seed: u32) -> Result<PlainCounterState, ConfigError> {
        Ok(PlainCounterState(init_counter(seed, None)))
    }

    fn tick(state: &mut PlainCounterState, inputs: &Inputs, ctx: &mut TickCtx) {
        step_counter(&mut state.0, inputs, ctx);
    }

    fn hash(state: &PlainCounterState, h: &mut StateHasher) {
        hash_counter(&state.0, h);
    }

    fn draw(_state: &PlainCounterState, _out: &mut DrawList) {}

    fn view(_state: &PlainCounterState) -> View {
        default_view()
    }
}

/// Same name and rules as [`Counter`], adding 1 to its state at the configured drift tick (default 500).
pub struct CounterDrift;

impl Game for CounterDrift {
    type Config = Option<u32>;
    type State = CounterState;
    const NAME: &'static str = "counter";
    const TICK_RATE: u32 = 60;
    const NETPLAY: Netplay = Netplay::players(1, 4).drop_in(true);

    fn init(config: &Option<u32>, seed: u32) -> Result<CounterState, ConfigError> {
        Ok(init_counter(
            seed,
            Some(config.unwrap_or(DEFAULT_DRIFT_TICK)),
        ))
    }

    fn tick(state: &mut CounterState, inputs: &Inputs, ctx: &mut TickCtx) {
        step_counter(state, inputs, ctx);
    }

    fn hash(state: &CounterState, h: &mut StateHasher) {
        hash_counter(state, h);
    }

    fn draw(_state: &CounterState, _out: &mut DrawList) {}

    fn view(_state: &CounterState) -> View {
        default_view()
    }
}
