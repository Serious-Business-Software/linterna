//! CL-1: `TickCtx::seed` gives a tick the seed its random numbers come from: the session's seed in a plain session,
//! and the run's seed (the one the inner game's `init` received) inside a `Shell`.

use fixed::{Fx, WorldPos};
use game::session::Session;
use game::{ConfigError, DrawList, Game, Inputs, Shell, StateHasher, TickCtx, View, buttons};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
struct SeedConfig {}

#[derive(Clone, Debug, Default, Serialize)]
struct SeedState {
    init_seed: u32,
    seen: Vec<u32>,
    draws_match: bool,
}

struct SeedGame;

impl Game for SeedGame {
    type Config = SeedConfig;
    type State = SeedState;
    const NAME: &'static str = "toy-seed";
    const TICK_RATE: u32 = 60;

    fn init(_config: &Self::Config, seed: u32) -> Result<Self::State, ConfigError> {
        Ok(SeedState {
            init_seed: seed,
            seen: Vec::new(),
            draws_match: true,
        })
    }

    fn tick(state: &mut Self::State, _inputs: &Inputs, ctx: &mut TickCtx) {
        let seed = ctx.seed();
        state.seen.push(seed);
        let same = ctx.rand(7, 3) == fixed::rand(seed, ctx.tick(), 3, 7);
        state.draws_match = state.draws_match && same;
    }

    fn hash(state: &Self::State, h: &mut StateHasher) {
        h.write_u32(state.init_seed);
        h.write_u32(state.seen.len() as u32);
    }

    fn draw(_state: &Self::State, _out: &mut DrawList) {}

    fn view(_state: &Self::State) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(10),
        }
    }
}

#[test]
fn a_new_context_reports_its_seed() {
    let ctx = TickCtx::new(0xDEAD_BEEF, 12);
    assert_eq!(ctx.seed(), 0xDEAD_BEEF);
    assert_eq!(ctx.tick(), 12);
}

#[test]
fn a_session_tick_sees_the_session_seed() {
    let mut s = Session::<SeedGame>::new(SeedConfig::default(), 20_261_220, 60).unwrap();
    for _ in 0..3 {
        s.step(&Inputs::default());
    }
    assert_eq!(s.state().seen, vec![20_261_220; 3]);
    assert_eq!(s.state().init_seed, 20_261_220);
    assert!(
        s.state().draws_match,
        "ctx.rand draws from ctx.seed() and ctx.tick()"
    );
}

#[test]
fn a_shell_run_sees_the_seed_its_init_received() {
    let mut s = Session::<Shell<SeedGame>>::new(SeedConfig::default(), 41, 60).unwrap();
    let mut start = Inputs::default();
    start.players[0].buttons = buttons::START;
    s.step(&start);
    s.step(&Inputs::default());
    s.step(&Inputs::default());
    let shell = s.state();
    let inner = shell.inner();
    assert!(!inner.seen.is_empty(), "the run started: {inner:?}");
    assert!(
        inner.seen.iter().all(|&seed| seed == inner.init_seed),
        "every inner tick sees the seed the inner init got: {inner:?}"
    );
    assert_eq!(inner.init_seed, shell.run_seed());
    assert!(inner.draws_match);
}
