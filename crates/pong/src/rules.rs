//! Pong's state and rules. Positions are raw Q16.16 units relative to the arena centre; y is up.

use crate::bot;
use fixed::{Aabb, Fx, Vec2Fx, WorldPos, circle_vs_aabb};
use game::{Inputs, TickCtx, buttons};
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
/// No substep moves the ball further than this: 0.25 units, which is below the ball radius (0.3), so a substep cannot
/// skip over a paddle edge or a wall.
const MAX_STEP: i32 = 1 << 14;
/// tan(60 degrees) and tan(30 degrees) in Q16.16.
const TAN60: Fx = Fx(113_512);
const TAN30: Fx = Fx(37_837);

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
    /// A ring buffer of the ball's recent y positions for the bots' reaction delay: `bot_reaction + 1` slots, the
    /// oldest at `ring_head`, `ring_len` of them filled.
    pub ball_y_ring: Vec<i32>,
    pub ring_head: usize,
    pub ring_len: usize,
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
            ball_y_ring: vec![0; params.bot_reaction as usize + 1],
            ring_head: 0,
            ring_len: 0,
            params,
        }
    }

    fn push_ball_y(&mut self) {
        let cap = self.ball_y_ring.len();
        if self.ring_len < cap {
            self.ball_y_ring[(self.ring_head + self.ring_len) % cap] = self.ball[1];
            self.ring_len += 1;
        } else {
            self.ball_y_ring[self.ring_head] = self.ball[1];
            self.ring_head = (self.ring_head + 1) % cap;
        }
    }

    /// The recorded ball y values, oldest first.
    pub fn ball_y_oldest_first(&self) -> impl Iterator<Item = i32> + '_ {
        let cap = self.ball_y_ring.len();
        (0..self.ring_len).map(move |i| self.ball_y_ring[(self.ring_head + i) % cap])
    }

    fn reset_ball(&mut self) {
        self.ball = [0, 0];
        self.dir = [0, 0];
        self.speed = self.params.ball_speed;
        self.ball_snap = true;
    }
}

pub fn step(s: &mut PongState, inputs: &Inputs, ctx: &mut TickCtx) {
    s.ball_snap = false;
    move_paddles(s, inputs);
    match s.phase {
        Phase::Won { .. } => {
            if inputs
                .players
                .iter()
                .any(|p| p.buttons & buttons::START != 0)
            {
                s.scores = [0, 0];
                s.serve_toward = 1;
                s.phase = Phase::Serving {
                    ticks_left: s.params.serve_delay,
                };
                s.reset_ball();
            }
        }
        Phase::Serving { ticks_left } if ticks_left <= 1 => serve(s, ctx),
        Phase::Serving { ticks_left } => {
            s.phase = Phase::Serving {
                ticks_left: ticks_left - 1,
            }
        }
        Phase::Playing => move_ball(s, ctx),
    }
    s.push_ball_y();
}

fn move_paddles(s: &mut PongState, inputs: &Inputs) {
    for i in 0..2 {
        let delta = if s.params.bot[i] {
            bot::paddle_delta(
                s.ball_y_oldest_first().next(),
                s.paddle_y[i],
                s.params.bot_step,
            )
        } else {
            let axis = i32::from(inputs.players[i].axis[1].clamp(-1, 1));
            axis.wrapping_mul(s.params.paddle_step)
        };
        let y = s.paddle_y[i].wrapping_add(delta);
        s.paddle_y[i] = y.clamp(-PADDLE_LIMIT, PADDLE_LIMIT);
    }
}

/// Launches the ball toward `serve_toward` at an angle within 30 degrees, from the tick's random stream.
fn serve(s: &mut PongState, ctx: &TickCtx) {
    let r = ctx.rand(0, s.serves);
    s.serves = s.serves.wrapping_add(1);
    let offset = Fx(((r >> 16) as i32).wrapping_sub(32768).wrapping_mul(2));
    let d = Vec2Fx::new(Fx::from_int(s.serve_toward), offset.mul(TAN30)).normalize_or_zero();
    s.dir = [d.x.0, d.y.0];
    s.phase = Phase::Playing;
}

fn move_ball(s: &mut PongState, ctx: &mut TickCtx) {
    let per_tick = Fx(s.speed).div(Fx::from_int(TICK_RATE as i32));
    let n = (per_tick.0.wrapping_add(MAX_STEP - 1) / MAX_STEP).max(1);
    let per_sub = per_tick.div(Fx::from_int(n));
    // A paddle that moved this tick may now overlap the ball: resolve that once before the first substep.
    for side in 0..2 {
        if let Some(c) = contact(s, side) {
            push_out(s, &c);
        }
    }
    for _ in 0..n {
        s.ball[0] = Fx(s.ball[0]).add(Fx(s.dir[0]).mul(per_sub)).0;
        s.ball[1] = Fx(s.ball[1]).add(Fx(s.dir[1]).mul(per_sub)).0;
        let limit = HALF_H - BALL_R;
        if s.ball[1] > limit {
            s.ball[1] = limit;
            s.dir[1] = s.dir[1].wrapping_abs().wrapping_neg();
        } else if s.ball[1] < -limit {
            s.ball[1] = -limit;
            s.dir[1] = s.dir[1].wrapping_abs();
        }
        for side in 0..2 {
            paddle_hit(s, side, ctx);
        }
        if s.ball[0].wrapping_abs() > HALF_W {
            goal(s, ctx);
            return;
        }
    }
}

fn contact(s: &PongState, side: usize) -> Option<fixed::Contact> {
    let px = if side == 0 { -PADDLE_X } else { PADDLE_X };
    let paddle = Aabb::from_center(
        Vec2Fx::new(Fx(px), Fx(s.paddle_y[side])),
        Vec2Fx::new(Fx(PADDLE_HALF[0]), Fx(PADDLE_HALF[1])),
    );
    circle_vs_aabb(
        Vec2Fx::new(Fx(s.ball[0]), Fx(s.ball[1])),
        Fx(BALL_R),
        &paddle,
    )
}

fn push_out(s: &mut PongState, c: &fixed::Contact) {
    s.ball[0] = Fx(s.ball[0]).add(c.normal.x.mul(c.depth)).0;
    s.ball[1] = Fx(s.ball[1]).add(c.normal.y.mul(c.depth)).0;
}

/// Pushes the ball out of paddle `side` along the contact normal first, then, if it was moving into the paddle,
/// sends it away with an angle set by where it hit. A ball that hits the paddle from behind keeps going that way.
fn paddle_hit(s: &mut PongState, side: usize, ctx: &mut TickCtx) {
    let Some(c) = contact(s, side) else {
        return;
    };
    push_out(s, &c);
    let into = Fx(s.dir[0])
        .mul(c.normal.x)
        .add(Fx(s.dir[1]).mul(c.normal.y));
    if into.0 > 0 {
        return;
    }
    let toward_centre = if side == 0 { 1 } else { -1 };
    let away = match c.normal.x.0.signum() {
        0 => toward_centre,
        sign => sign,
    };
    let reach = Fx(PADDLE_HALF[1] + BALL_R);
    let offset = Fx(s.ball[1]).sub(Fx(s.paddle_y[side])).div(reach);
    let offset = Fx(offset.0.clamp(-(1 << 16), 1 << 16));
    let d = Vec2Fx::new(Fx::from_int(away), offset.mul(TAN60)).normalize_or_zero();
    s.dir = [d.x.0, d.y.0];
    // Raise the speed by the step, but never past the maximum (compared first so the sum cannot wrap).
    let room = s
        .params
        .ball_speed_max
        .wrapping_sub(s.params.ball_speed_step);
    s.speed = if s.speed >= room {
        s.params.ball_speed_max
    } else {
        Fx(s.speed).add(Fx(s.params.ball_speed_step)).0
    };
    ctx.emit("paddle_hit", side as u32, s.speed);
}

fn goal(s: &mut PongState, ctx: &mut TickCtx) {
    // Past the left line player 2 scores and the ball is served toward the conceding player 1.
    let scorer = usize::from(s.ball[0] < 0);
    s.serve_toward = if scorer == 1 { -1 } else { 1 };
    s.scores[scorer] = s.scores[scorer].wrapping_add(1);
    ctx.emit("score", scorer as u32, s.scores[scorer] as i32);
    s.reset_ball();
    if s.scores[scorer] >= s.params.win_score {
        s.phase = Phase::Won {
            winner: scorer as u8,
        };
        ctx.emit("win", scorer as u32, s.scores[scorer] as i32);
    } else {
        s.phase = Phase::Serving {
            ticks_left: s.params.serve_delay,
        };
    }
}
