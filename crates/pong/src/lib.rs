#![forbid(unsafe_code)]
//! Pong on the game API: a deterministic two-player game, with a scripted bot for either side.

pub mod bot;
#[cfg(feature = "goals")]
pub mod goal_bot;
pub mod rules;
pub mod sounds;

use fixed::{Fx, Vec2Fx, WorldPos};
use game::text::{Align, FontId};
use game::{
    Color, ConfigError, DrawItem, DrawList, Game, Inputs, Netplay, Space, StateHasher, TickCtx,
    View,
};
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
    /// Two players online, one paddle each (slot 0 the left paddle, slot 1 the right).
    const NETPLAY: Netplay = Netplay::players(2, 2);

    /// Online, both paddles are people: each slot's owner moves its own paddle.
    fn online_config(config: PongConfig) -> PongConfig {
        PongConfig {
            p1: Controller::Human,
            p2: Controller::Human,
            ..config
        }
    }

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
        h.write_u32(s.ring_len as u32);
        for v in s.ball_y_oldest_first() {
            h.write_i32(v);
        }
    }

    fn reserves_start(state: &PongState) -> bool {
        matches!(state.phase, Phase::Won { .. })
    }

    fn draw(s: &PongState, out: &mut DrawList) {
        let at = rules::arena_pos;
        let unit = |n: i32| n << 16;
        for (i, x) in [-rules::PADDLE_X, rules::PADDLE_X].into_iter().enumerate() {
            let half = Vec2Fx::new(Fx(rules::PADDLE_HALF[0]), Fx(rules::PADDLE_HALF[1]));
            let rect = DrawItem::Rect {
                center: at(x, s.paddle_y[i]),
                half,
                color: Color::White,
            };
            out.push(1 + i as u32, false, rect);
        }
        let ball = DrawItem::Circle {
            center: at(s.ball[0], s.ball[1]),
            radius: Fx(rules::BALL_R),
            color: Color::Yellow,
        };
        out.push(3, s.ball_snap, ball);
        for k in 0..9 {
            let dash = DrawItem::Rect {
                center: at(0, unit(2 * k - 8)),
                half: Vec2Fx::new(Fx(unit(1) / 10), Fx(unit(1) / 2)),
                color: Color::Gray,
            };
            out.push(10 + k as u32, false, dash);
        }
        // The scores, over the middle of each half on the virtual screen.
        for (i, x) in [440, 840].into_iter().enumerate() {
            let score = DrawItem::Text {
                pos: WorldPos::from_units(Fx::from_int(x), Fx::from_int(32)),
                text: s.scores[i].to_string(),
                font: FontId::DEFAULT,
                px: 48,
                color: Color::White,
                align: Align::Center,
                max_width: None,
                layer: 0,
            };
            out.push_in(Space::Screen, 20 + i as u32, false, score);
        }
    }

    fn ghost(state: &PongState) -> Option<WorldPos> {
        Some(rules::arena_pos(state.ball[0], state.ball[1]))
    }

    fn view(_state: &PongState) -> View {
        View {
            center: rules::arena_pos(0, 0),
            half_height: Fx::from_int(9),
        }
    }
}
