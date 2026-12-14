//! A tiny complete game to grow from: move with the arrows or a stick, collect coins before the clock runs
//! out, press the action button to play again. Everything the engine needs is here: a config checked at start,
//! a state that changes only in `tick`, a hash of that state, and drawing.

#![forbid(unsafe_code)]

use linterna::prelude::*;
use serde::{Deserialize, Serialize};

/// The numbers a designer tunes. `cargo run` keeps them in `starter.json`, reloaded on save.
#[derive(Serialize, Deserialize, schemars::JsonSchema)]
pub struct Config {
    /// Quarter units moved per tick.
    pub speed: i32,
    /// Length of a round, in ticks (60 a second).
    pub round_ticks: u32,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            speed: 2,
            round_ticks: 1800,
        }
    }
}

/// Half the arena's width and height, in units.
pub const HALF_W: i32 = 15;
pub const HALF_H: i32 = 8;

#[derive(Clone, Serialize, Deserialize)]
pub struct State {
    #[serde(with = "linterna::game::serde_pos")]
    pub player: WorldPos,
    #[serde(with = "linterna::game::serde_pos")]
    pub coin: WorldPos,
    pub coins: u32,
    pub ticks_left: u32,
    pub speed: i32,
    pub round_ticks: u32,
}

pub struct Starter;

/// A coin spot inside the arena, from the tick's deterministic random numbers.
fn coin_spot(ctx: &TickCtx, n: u32) -> WorldPos {
    let x = (ctx.rand(1, n) % (2 * HALF_W as u32 - 2)) as i32 - (HALF_W - 1);
    let y = (ctx.rand(2, n) % (2 * HALF_H as u32 - 2)) as i32 - (HALF_H - 1);
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn clamp(v: Fx, half: i32) -> Fx {
    let limit = Fx::from_int(half);
    if v > limit {
        limit
    } else if v < limit.neg() {
        limit.neg()
    } else {
        v
    }
}

impl Game for Starter {
    type Config = Config;
    type State = State;
    const NAME: &'static str = "starter";
    const TICK_RATE: u32 = 60;

    fn init(config: &Config, _seed: u32) -> Result<State, ConfigError> {
        if !(1..=40).contains(&config.speed) {
            return Err(ConfigError::Invalid {
                field: "speed".into(),
                problem: "must be 1 to 40".into(),
            });
        }
        if config.round_ticks == 0 {
            return Err(ConfigError::Invalid {
                field: "round_ticks".into(),
                problem: "must be positive".into(),
            });
        }
        Ok(State {
            player: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            coin: WorldPos::from_units(Fx::from_int(6), Fx::from_int(3)),
            coins: 0,
            ticks_left: config.round_ticks,
            speed: config.speed,
            round_ticks: config.round_ticks,
        })
    }

    fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx) {
        let input = inputs.players[0];
        if state.ticks_left == 0 {
            if input.buttons & buttons::ACTION != 0 {
                state.coins = 0;
                state.ticks_left = state.round_ticks;
                state.player = WorldPos::from_units(Fx::ZERO, Fx::ZERO);
            }
            return;
        }
        state.ticks_left -= 1;
        let [x, y] = input.axis;
        let step = Fx(Fx::ONE.raw() / 4 * state.speed);
        let moved =
            state.player + Vec2Fx::new(Fx::from_int(x.into()), Fx::from_int(y.into())) * step;
        let local = moved - WorldPos::from_units(Fx::ZERO, Fx::ZERO);
        state.player = WorldPos::from_units(clamp(local.x, HALF_W), clamp(local.y, HALF_H));
        let gap = state.coin - state.player;
        if gap.length_raw() < Fx::ONE.raw() as u32 {
            state.coins += 1;
            ctx.emit_at("coin", 0, state.coins as i32, state.coin);
            state.coin = coin_spot(ctx, state.coins);
        }
    }

    fn hash(state: &State, h: &mut StateHasher) {
        h.write_pos(state.player);
        h.write_pos(state.coin);
        h.write_u32(state.coins);
        h.write_u32(state.ticks_left);
    }

    fn draw(state: &State, out: &mut DrawList) {
        let origin = WorldPos::from_units(Fx::ZERO, Fx::ZERO);
        let arena = Vec2Fx::new(Fx::from_int(HALF_W), Fx::from_int(HALF_H));
        out.push(
            0,
            false,
            DrawItem::Rect {
                center: origin,
                half: arena,
                color: Color::Dim,
            },
        );
        let coin = Fx(Fx::ONE.raw() / 2);
        out.push(
            1,
            false,
            DrawItem::Circle {
                center: state.coin,
                radius: coin,
                color: Color::Yellow,
            },
        );
        let body = if state.ticks_left == 0 {
            Color::Gray
        } else {
            Color::Cyan
        };
        let half = Vec2Fx::new(Fx(Fx::ONE.raw() / 2), Fx(Fx::ONE.raw() / 2));
        out.push(
            2,
            false,
            DrawItem::Rect {
                center: state.player,
                half,
                color: body,
            },
        );
        let digits = Fx::from_int(1);
        let top = Fx::from_int(HALF_H + 1);
        let score_at = WorldPos::from_units(Fx::from_int(-HALF_W), top);
        out.push(
            3,
            false,
            DrawItem::Number {
                pos: score_at,
                value: state.coins,
                digit_height: digits,
                color: Color::Yellow,
            },
        );
        let clock_at = WorldPos::from_units(Fx::from_int(HALF_W - 3), top);
        let seconds = state.ticks_left.div_ceil(Self::TICK_RATE);
        out.push(
            3,
            false,
            DrawItem::Number {
                pos: clock_at,
                value: seconds,
                digit_height: digits,
                color: Color::White,
            },
        );
    }

    fn view(_state: &State) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ONE),
            half_height: Fx::from_int(HALF_H + 2),
        }
    }
}

/// Saves: F5 saves and F8 loads in the window (see "Saves" in docs/GUIDE.md).
impl linterna::saves::SaveGame for Starter {
    const GAME_VERSION: &'static str = env!("CARGO_PKG_VERSION");

    fn label(state: &State) -> String {
        format!("{} coins", state.coins)
    }
}

/// Starts the game window (shared by desktop `main`, iOS and Android).
#[cfg(feature = "window")]
pub fn play() -> anyhow::Result<()> {
    let builder = linterna::play::<Starter>(Config::default());
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    let builder = builder.config_file(concat!(env!("CARGO_MANIFEST_DIR"), "/starter.json"));
    builder.saves().run()
}
