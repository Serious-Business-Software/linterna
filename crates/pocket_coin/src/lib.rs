//! Pocket Coin: a 160x144 deterministic four-shade Game Boy arcade game.
//!
//! Built `#![no_std]` so the identical Rust source runs in a desktop window (`cargo run -p pocket_coin`),
//! headlessly under `Session` and MCP agents, and natively as Sharp SM83 machine code inside a `.gb` cartridge.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::string::String;
use gameboy::prelude::*;
use serde::{Deserialize, Serialize};

pub const ARENA_HALF_W: i32 = 68;
pub const ARENA_HALF_H: i32 = 52;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Config {
    /// Base pixels moved per 60 Hz tick (`1..=8`).
    pub speed: i32,
    /// Round duration in 60 Hz ticks.
    pub round_ticks: u32,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            speed: 2,
            round_ticks: 1800,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    pub player_x: i32,
    pub player_y: i32,
    pub coin_x: i32,
    pub coin_y: i32,
    pub hazard_x: i32,
    pub hazard_y: i32,
    pub hazard_vx: i32,
    pub coins: u32,
    pub best: u32,
    pub stun_ticks: u32,
    pub ticks_left: u32,
    pub speed: i32,
    pub round_ticks: u32,
    /// START or SELECT was down in the last tick, so that holding one saves or loads once.
    pub menu_held: bool,
}

pub struct PocketCoin;

fn format_hud(coins: u32, secs: u32) -> String {
    let c = coins.min(99) as u8;
    let s = secs.min(99) as u8;
    let bytes = [
        b'C',
        b'O',
        b'I',
        b'N',
        b' ',
        b'0' + (c / 10),
        b'0' + (c % 10),
        b' ',
        b' ',
        b'T',
        b'0' + (s / 10),
        b'0' + (s % 10),
    ];
    String::from(core::str::from_utf8(&bytes).unwrap_or("COIN 00  T00"))
}

fn next_coin_pos(ctx: &TickCtx, serial: u32) -> (i32, i32) {
    let span_x = (ARENA_HALF_W * 2 - 16) as u32;
    let span_y = (ARENA_HALF_H * 2 - 16) as u32;
    let rx = (ctx.rand(1, serial) % span_x) as i32 - (ARENA_HALF_W - 8);
    let ry = (ctx.rand(2, serial) % span_y) as i32 - (ARENA_HALF_H - 8);
    (rx, ry)
}

impl Game for PocketCoin {
    type Config = Config;
    type State = State;
    const NAME: &'static str = "pocket_coin";
    const TICK_RATE: u32 = 60;
    const SCREEN: Screen = Screen::new(160, 144);

    fn init(config: &Config, _seed: u32) -> Result<State, ConfigError> {
        ConfigError::range("speed", config.speed, 1, 8)?;
        if config.round_ticks == 0 {
            return Err(ConfigError::Invalid {
                field: "round_ticks".into(),
                problem: "must be positive".into(),
            });
        }
        Ok(State {
            player_x: 0,
            player_y: 0,
            coin_x: 24,
            coin_y: 0,
            hazard_x: -36,
            hazard_y: 20,
            hazard_vx: 1,
            coins: 0,
            best: 0,
            stun_ticks: 0,
            ticks_left: config.round_ticks,
            speed: config.speed,
            round_ticks: config.round_ticks,
            menu_held: false,
        })
    }

    fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx) {
        let raw = inputs.players[0];
        if (raw.buttons & buttons::BACKGROUNDED) != 0 {
            ctx.save_to(0);
            return;
        }
        let gb = GameboyPad::of(inputs);
        let menu_held = core::mem::replace(&mut state.menu_held, gb.start || gb.select);
        if !menu_held && gb.select {
            ctx.load_from(0);
        } else if !menu_held && gb.start && state.ticks_left > 0 {
            ctx.save_to(0);
        }
        if state.ticks_left == 0 {
            if gb.a || gb.start {
                state.player_x = 0;
                state.player_y = 0;
                state.coin_x = 24;
                state.coin_y = 0;
                state.coins = 0;
                state.stun_ticks = 0;
                state.ticks_left = state.round_ticks;
                ctx.emit("start", 0, 1);
            }
            return;
        }

        state.ticks_left -= 1;

        // Move patrolling hazard horizontally across the arena.
        state.hazard_x += state.hazard_vx;
        if state.hazard_x >= ARENA_HALF_W - 6 {
            state.hazard_x = ARENA_HALF_W - 6;
            state.hazard_vx = -1;
            ctx.emit("bounce", 1, 0);
        } else if state.hazard_x <= -(ARENA_HALF_W - 6) {
            state.hazard_x = -(ARENA_HALF_W - 6);
            state.hazard_vx = 1;
            ctx.emit("bounce", 1, 0);
        }

        if state.stun_ticks > 0 {
            state.stun_ticks -= 1;
        } else {
            let dash = if gb.a { 2 } else { 1 };
            let step = state.speed * dash;
            let [dx, dy] = gb.axis();
            state.player_x = (state.player_x + i32::from(dx) * step)
                .clamp(-(ARENA_HALF_W - 4), ARENA_HALF_W - 4);
            state.player_y = (state.player_y + i32::from(dy) * step)
                .clamp(-(ARENA_HALF_H - 4), ARENA_HALF_H - 4);
        }

        // Coin pickup check (8x8 AABB overlap).
        if (state.player_x - state.coin_x).abs() <= 7 && (state.player_y - state.coin_y).abs() <= 7
        {
            state.coins += 1;
            if state.coins > state.best {
                state.best = state.coins;
            }
            ctx.emit("coin", 0, state.coins as i32);
            let (nx, ny) = next_coin_pos(ctx, state.coins);
            state.coin_x = nx;
            state.coin_y = ny;
        }

        // Hazard collision check.
        if state.stun_ticks == 0
            && (state.player_x - state.hazard_x).abs() <= 6
            && (state.player_y - state.hazard_y).abs() <= 6
        {
            state.stun_ticks = 18;
            ctx.emit("hit", 1, -1);
        }
    }

    fn hash(state: &State, h: &mut StateHasher) {
        for v in [
            state.player_x,
            state.player_y,
            state.coin_x,
            state.coin_y,
            state.hazard_x,
            state.hazard_y,
            state.hazard_vx,
            state.speed,
        ] {
            h.write_i32(v);
        }
        for v in [
            state.coins,
            state.best,
            state.stun_ticks,
            state.ticks_left,
            state.round_ticks,
        ] {
            h.write_u32(v);
        }
        h.write_u32(u32::from(state.menu_held));
    }

    fn view(_state: &State) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(72),
        }
    }

    fn background(_state: &State) -> Option<Color> {
        Some(Color::Dim)
    }

    fn draw(state: &State, out: &mut DrawList) {
        // Dark arena backdrop
        out.push_in(
            Space::Screen,
            1,
            false,
            DrawItem::Fill {
                center: WorldPos::from_units(Fx::from_int(80), Fx::from_int(72)),
                half: Vec2Fx::new(Fx::from_int(80), Fx::from_int(72)),
                shape: FillShape::Rect,
                color: Color::Dim.rgba(),
                layer: -10,
            },
        );

        // Top HUD row
        let secs = state.ticks_left.div_ceil(60);
        out.push_in(
            Space::Screen,
            2,
            false,
            DrawItem::Text {
                pos: WorldPos::from_units(Fx::from_int(8), Fx::from_int(4)),
                text: format_hud(state.coins, secs),
                font: FontId::DEFAULT,
                px: 8,
                color: Color::White,
                align: Align::Left,
                max_width: None,
                layer: 10,
            },
        );

        // Coin sprite (OAM)
        out.push(
            10,
            false,
            DrawItem::Circle {
                center: WorldPos::from_units(
                    Fx::from_int(state.coin_x),
                    Fx::from_int(state.coin_y),
                ),
                radius: Fx::from_int(4),
                color: Color::Yellow,
            },
        );

        // Patrolling hazard sprite (OAM)
        out.push(
            11,
            false,
            DrawItem::Rect {
                center: WorldPos::from_units(
                    Fx::from_int(state.hazard_x),
                    Fx::from_int(state.hazard_y),
                ),
                half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
                color: Color::Gray,
            },
        );

        // Player sprite (OAM)
        let player_color = if state.stun_ticks > 0 {
            Color::Gray
        } else {
            Color::White
        };
        out.push(
            12,
            false,
            DrawItem::Rect {
                center: WorldPos::from_units(
                    Fx::from_int(state.player_x),
                    Fx::from_int(state.player_y),
                ),
                half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
                color: player_color,
            },
        );
    }
}

impl SaveGame for PocketCoin {
    const SLOTS: &'static [&'static str] = &["pocket"];
}

/// Constructs a ready-to-step Game Boy [`Runner`] for `PocketCoin`.
pub fn runner(seed: u32) -> Result<Runner<PocketCoin>, StartError> {
    Ok(Runner::new(Config::default(), seed)?.with_saves())
}
