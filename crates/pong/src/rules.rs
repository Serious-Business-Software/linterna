//! Pong's state and rules. Positions are raw Q16.16 units relative to the arena centre; y is up.

use fixed::{Fx, WorldPos};
use game::{Inputs, TickCtx};
use serde::Serialize;

const fn u(n: i32) -> i32 {
    n << 16
}

/// Fixed ticks per second; `Pong::TICK_RATE` is this.
pub const TICK_RATE: u32 = 60;
pub const HALF_W: i32 = u(16);
pub const HALF_H: i32 = u(9);
/// Paddle centres are at `x = -PADDLE_X` (player 1) and `+PADDLE_X` (player 2).
pub const PADDLE_X: i32 = u(15);
pub const PADDLE_HALF: [i32; 2] = [1 << 14, u(3) / 2];
pub const BALL_R: i32 = 19661;
const PADDLE_LIMIT: i32 = HALF_H - PADDLE_HALF[1];

/// The arena centre is chunk `[0, 0]`, local (512, 512) units; `x` and `y` are raw offsets from it.
pub fn arena_pos(x: i32, y: i32) -> WorldPos {
    WorldPos {
        chunk: [0, 0],
        local: [Fx(u(512).wrapping_add(x)), Fx(u(512).wrapping_add(y))],
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Phase {
    Serving { ticks_left: u32 },
    Playing,
    Won { winner: u8 },
}

/// The validated config, in per-tick and raw units, carried in the state because `tick` sees no config.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Params {
    pub paddle_step: i32,
    pub ball_speed: i32,
    pub ball_speed_step: i32,
    pub ball_speed_max: i32,
    pub serve_delay: u32,
    pub win_score: u32,
    pub bot: [bool; 2],
    pub bot_reaction: u32,
    pub bot_step: i32,
}

#[derive(Clone, Debug, Serialize)]
pub struct PongState {
    pub params: Params,
    pub paddle_y: [i32; 2],
    pub ball: [i32; 2],
    /// A unit vector (raw), or zero while the ball waits to be served.
    pub dir: [i32; 2],
    /// Ball speed in units per second, raw.
    pub speed: i32,
    pub scores: [u32; 2],
    pub phase: Phase,
    /// Which way the next serve goes: -1 toward player 1, +1 toward player 2.
    pub serve_toward: i32,
    pub serves: u32,
    /// True for the tick after a ball reset, so the renderer does not smear it across the arena.
    pub ball_snap: bool,
}

impl PongState {
    pub fn new(params: Params) -> PongState {
        PongState {
            paddle_y: [0, 0],
            ball: [0, 0],
            dir: [0, 0],
            speed: params.ball_speed,
            scores: [0, 0],
            phase: Phase::Serving {
                ticks_left: params.serve_delay,
            },
            serve_toward: 1,
            serves: 0,
            ball_snap: true,
            params,
        }
    }
}

pub fn step(s: &mut PongState, inputs: &Inputs, _ctx: &mut TickCtx) {
    s.ball_snap = false;
    move_paddles(s, inputs);
    if let Phase::Serving { ticks_left } = s.phase {
        s.phase = Phase::Serving {
            ticks_left: ticks_left.saturating_sub(1),
        };
    }
}

fn move_paddles(s: &mut PongState, inputs: &Inputs) {
    for i in 0..2 {
        let axis = i32::from(inputs.players[i].axis[1].clamp(-1, 1));
        let delta = axis.wrapping_mul(s.params.paddle_step);
        let y = s.paddle_y[i].wrapping_add(delta);
        s.paddle_y[i] = y.clamp(-PADDLE_LIMIT, PADDLE_LIMIT);
    }
}
