//! Corridor: a one-dimensional test game. The player walks right holding the axis; hazards lie at seeded places and
//! must be jumped (Action held) within `window` ticks of reaching them, else the run ends with `died` (value 1 for a pit,
//! 2 for a spike). Reaching `length` emits `cleared`. The death rate falls as `window` grows, which the tests use.

use crate::bot::{Bot, Intent};
use fixed::{Fx, Rng, WorldPos};
use game::{
    ConfigError, DrawList, Game, Inputs, PlayerInput, RunEnd, StateHasher, TickCtx, View, buttons,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Units the player moves per tick while walking.
pub const SPEED: i32 = 2;

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CorridorConfig {
    /// Ticks before a hazard in which a jump clears it, 1 to 120.
    pub window: u32,
    /// The distance to clear, 100 to 100000.
    pub length: i32,
    /// Game seeds whose runs panic at tick 5, to test panic reports.
    #[serde(default)]
    pub panic_seeds: Vec<u32>,
}

impl Default for CorridorConfig {
    fn default() -> CorridorConfig {
        CorridorConfig {
            window: 12,
            length: 1000,
            panic_seeds: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct CorridorState {
    pub x: i32,
    /// `[x, 0]`, for heat maps that read a position from the state.
    pub pos: [i32; 2],
    pub window: u32,
    pub length: i32,
    /// `(place, kind)` of every hazard, kind 1 a pit and 2 a spike.
    pub hazards: Vec<(i32, i32)>,
    pub next: usize,
    /// Whether Action was held in the window of the next hazard.
    pub armed: bool,
    pub jumps: u32,
    pub dead: bool,
    pub cleared: bool,
    pub panics: bool,
}

pub struct Corridor;

impl Game for Corridor {
    type Config = CorridorConfig;
    type State = CorridorState;
    const NAME: &'static str = "corridor";
    const TICK_RATE: u32 = 60;

    fn init(config: &CorridorConfig, seed: u32) -> Result<CorridorState, ConfigError> {
        ConfigError::range("window", config.window, 1, 120)?;
        ConfigError::range("length", config.length, 100, 100_000)?;
        let mut rng = Rng::new(seed);
        let mut hazards = Vec::new();
        let mut place = 60 + rng.range(0, 60);
        while place < config.length {
            hazards.push((place, 1 + rng.range(0, 2)));
            place += 80 + rng.range(0, 121);
        }
        Ok(CorridorState {
            x: 0,
            pos: [0, 0],
            window: config.window,
            length: config.length,
            hazards,
            next: 0,
            armed: false,
            jumps: 0,
            dead: false,
            cleared: false,
            panics: config.panic_seeds.contains(&seed),
        })
    }

    fn tick(state: &mut CorridorState, inputs: &Inputs, ctx: &mut TickCtx) {
        assert!(
            !(state.panics && ctx.tick() == 5),
            "corridor panics on purpose"
        );
        if state.dead || state.cleared {
            return;
        }
        let p = inputs.players[0];
        let pressed = p.buttons & buttons::ACTION != 0;
        if pressed && distance(state).is_some_and(|d| d <= window_units(state)) {
            state.armed = true;
        }
        if p.axis[0] > 0 {
            state.x += SPEED;
            state.pos = [state.x, 0];
        }
        if let Some(&(place, kind)) = state.hazards.get(state.next)
            && state.x >= place
        {
            let at = WorldPos::from_units(Fx::from_int(place), Fx::ZERO);
            if state.armed {
                state.jumps += 1;
                ctx.emit_at("jumped", state.next as u32, kind, at);
                state.next += 1;
                state.armed = false;
            } else {
                state.dead = true;
                ctx.emit_at("died", state.next as u32, kind, at);
                return;
            }
        }
        if state.x >= state.length {
            state.cleared = true;
            ctx.emit("cleared", 0, state.x);
        }
    }

    fn hash(state: &CorridorState, h: &mut StateHasher) {
        h.write_u32(state.x as u32);
        h.write_u32(state.next as u32);
        h.write_u32(u32::from(state.armed));
        h.write_u32(u32::from(state.dead) | u32::from(state.cleared) << 1);
        h.write_u32(state.jumps);
    }

    fn draw(_state: &CorridorState, _out: &mut DrawList) {}

    fn view(state: &CorridorState) -> View {
        View {
            center: WorldPos::from_units(Fx::from_int(state.x), Fx::ZERO),
            half_height: Fx::from_int(100),
        }
    }

    fn run_end(state: &CorridorState) -> Option<RunEnd> {
        (state.dead || state.cleared).then(|| RunEnd {
            title: if state.dead { "dead" } else { "cleared" }.into(),
            details: Vec::new(),
        })
    }
}

/// The distance to the next hazard, if one is ahead.
pub fn distance(state: &CorridorState) -> Option<i32> {
    state
        .hazards
        .get(state.next)
        .map(|(place, _)| place - state.x)
}

fn window_units(state: &CorridorState) -> i32 {
    state.window as i32 * SPEED
}

/// Walks right and holds Action while the next hazard is within the jump window.
pub struct CorridorBot;

impl Bot<Corridor> for CorridorBot {
    fn start(_config: &CorridorConfig, _state: &CorridorState, _slot: u8) -> CorridorBot {
        CorridorBot
    }

    fn intent(&mut self, state: &CorridorState, _tick: u32, _rng: &mut Rng) -> Intent {
        let in_range = distance(state).is_some_and(|d| d > 0 && d <= window_units(state));
        Intent {
            player: PlayerInput {
                axis: [1, 0],
                buttons: if in_range { buttons::ACTION } else { 0 },
            },
            aim: None,
            ..Intent::default()
        }
    }
}
