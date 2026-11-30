#![forbid(unsafe_code)]
//! Pong on the game API: a deterministic two-player game, with a scripted bot for either side.

pub mod rules;

use fixed::Fx;
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use rules::Params;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use rules::{Phase, PongState};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Controller {
    Human,
    Bot,
}

/// Speeds are decimal strings in units per second (the `fixed` format, for example `"12.5"`).
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct PongConfig {
    pub paddle_speed: String,
    pub ball_speed: String,
    /// Added to the ball speed on every paddle hit, up to `ball_speed_max`.
    pub ball_speed_step: String,
    pub ball_speed_max: String,
    pub serve_delay_ticks: u32,
    pub win_score: u32,
    pub p1: Controller,
    pub p2: Controller,
    /// How many ticks old the ball position is when a bot reads it.
    pub bot_reaction_ticks: u32,
    pub bot_speed: String,
}

impl Default for PongConfig {
    fn default() -> PongConfig {
        let s = |t: &str| t.to_string();
        PongConfig {
            paddle_speed: s("16"),
            ball_speed: s("12"),
            ball_speed_step: s("0.75"),
            ball_speed_max: s("26"),
            serve_delay_ticks: 45,
            win_score: 7,
            p1: Controller::Human,
            p2: Controller::Bot,
            bot_reaction_ticks: 8,
            bot_speed: s("9"),
        }
    }
}

fn invalid(field: &str, problem: impl ToString) -> ConfigError {
    ConfigError::Invalid {
        field: field.into(),
        problem: problem.to_string(),
    }
}

/// Parses a speed that must be above zero, returning units per second as `Fx`.
fn speed(field: &str, text: &str) -> Result<Fx, ConfigError> {
    let v = Fx::parse(text).map_err(|e| invalid(field, e))?;
    if v.0 <= 0 {
        return Err(invalid(field, "must be above 0"));
    }
    Ok(v)
}

/// Longest bot reaction delay, in ticks (ten seconds), so the history stays small.
const MAX_REACTION: u32 = 600;

pub struct Pong;

impl Game for Pong {
    type Config = PongConfig;
    type State = PongState;
    const NAME: &'static str = "pong";
    const TICK_RATE: u32 = rules::TICK_RATE;

    fn init(c: &PongConfig, _seed: u32) -> Result<PongState, ConfigError> {
        let tick = Fx::from_int(Self::TICK_RATE as i32);
        let ball_speed = speed("ball_speed", &c.ball_speed)?;
        let ball_max = speed("ball_speed_max", &c.ball_speed_max)?;
        if ball_max.0 < ball_speed.0 {
            return Err(invalid("ball_speed_max", "must be at least ball_speed"));
        }
        let step = Fx::parse(&c.ball_speed_step).map_err(|e| invalid("ball_speed_step", e))?;
        if step.0 < 0 {
            return Err(invalid("ball_speed_step", "must not be negative"));
        }
        if c.win_score < 1 {
            return Err(invalid("win_score", "must be at least 1"));
        }
        if c.bot_reaction_ticks > MAX_REACTION {
            return Err(invalid("bot_reaction_ticks", "must be at most 600"));
        }
        let per_tick = |field: &str, text: &str| -> Result<i32, ConfigError> {
            let step = speed(field, text)?.div(tick).0;
            if step >= rules::BALL_R {
                let problem = "moves a paddle at least a ball radius (0.3 units) per tick";
                return Err(invalid(field, problem));
            }
            Ok(step)
        };
        Ok(PongState::new(Params {
            paddle_step: per_tick("paddle_speed", &c.paddle_speed)?,
            ball_speed: ball_speed.0,
            ball_speed_step: step.0,
            ball_speed_max: ball_max.0,
            serve_delay: c.serve_delay_ticks,
            win_score: c.win_score,
            bot: [c.p1 == Controller::Bot, c.p2 == Controller::Bot],
            bot_reaction: c.bot_reaction_ticks,
            bot_step: per_tick("bot_speed", &c.bot_speed)?,
        }))
    }

    fn tick(state: &mut PongState, inputs: &Inputs, ctx: &mut TickCtx) {
        rules::step(state, inputs, ctx);
    }

    fn hash(s: &PongState, h: &mut StateHasher) {
        let p = &s.params;
        for v in [
            p.paddle_step,
            p.ball_speed,
            p.ball_speed_step,
            p.ball_speed_max,
            p.bot_step,
        ] {
            h.write_i32(v);
        }
        for v in [p.serve_delay, p.win_score, p.bot_reaction] {
            h.write_u32(v);
        }
        for b in p.bot {
            h.write_u32(u32::from(b));
        }
        for v in s.paddle_y.iter().chain(&s.ball).chain(&s.dir) {
            h.write_i32(*v);
        }
        h.write_i32(s.speed);
        for v in s.scores {
            h.write_u32(v);
        }
        match s.phase {
            Phase::Serving { ticks_left } => {
                h.write_u32(1);
                h.write_u32(ticks_left);
            }
            Phase::Playing => h.write_u32(2),
            Phase::Won { winner } => {
                h.write_u32(3);
                h.write_u32(u32::from(winner));
            }
        }
        h.write_i32(s.serve_toward);
        h.write_u32(s.serves);
        h.write_u32(u32::from(s.ball_snap));
    }

    fn draw(_state: &PongState, _out: &mut DrawList) {}

    fn view(_state: &PongState) -> View {
        View {
            center: rules::arena_pos(0, 0),
            half_height: Fx::from_int(9),
        }
    }
}
