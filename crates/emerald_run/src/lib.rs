//! Emerald Run: a deterministic `#![no_std]` `256 x 192` Sega Master System action game built on `sms::prelude::*`.
//!
//! Controls (`SmsPad`):
//! - D-pad: 8-way runner movement across the emerald terrace arena
//! - Button 1 (`Start / 1`): fire pulse bolt (and restart after time expires)
//! - Button 2 (`2`): burst dash with temporary shield
//! - Console `PAUSE` (`NMI` `0x0066` on hardware, `Space` / `Start` on desktop): pause / unpause
//! - Console `RESET` (port `0xDD` bit 4 on hardware, `Backspace` / `Select` on desktop): soft reset
//! - Player 2 Pad: press any direction or Button 1 to join in 2-player co-op

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};
use sms::prelude::*;

pub const ARENA_LEFT: i32 = 8;
pub const ARENA_RIGHT: i32 = 240;
pub const ARENA_TOP: i32 = 20;
pub const ARENA_BOTTOM: i32 = 164;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Config {
    /// Length of a round in seconds (`5..=600`).
    pub round_seconds: u32,
}

impl Default for Config {
    fn default() -> Config {
        Config { round_seconds: 60 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    Playing,
    Over,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bolt {
    pub x: i32,
    pub y: i32,
    pub vx: i32,
    pub vy: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Drone {
    pub x: i32,
    pub y: i32,
    pub vx: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    pub phase: Phase,
    pub paused: bool,
    pub round_seconds: u32,
    pub ticks_left: u32,
    pub score: u32,
    pub best_score: u32,
    pub p1_x: i32,
    pub p1_y: i32,
    pub p1_dir: [i8; 2],
    pub p2_active: bool,
    pub p2_x: i32,
    pub p2_y: i32,
    pub p2_dir: [i8; 2],
    pub dash_ticks: u32,
    pub shield_ticks: u32,
    pub dash_cooldown: u32,
    pub hurt_cooldown: u32,
    pub emeralds: [[i32; 2]; 3],
    pub drones: [Drone; 3],
    pub bolts: Vec<Bolt>,
    pub edges: SmsPadEdges,
    seed: u32,
    rng_draws: u32,
}

impl State {
    fn fresh(round_seconds: u32, seed: u32, best_score: u32, edges: SmsPadEdges) -> State {
        let mut s = State {
            phase: Phase::Playing,
            paused: false,
            round_seconds,
            ticks_left: round_seconds * EmeraldRun::TICK_RATE,
            score: 0,
            best_score,
            p1_x: 40,
            p1_y: 96,
            p1_dir: [1, 0],
            p2_active: false,
            p2_x: 40,
            p2_y: 128,
            p2_dir: [1, 0],
            dash_ticks: 0,
            shield_ticks: 0,
            dash_cooldown: 0,
            hurt_cooldown: 0,
            emeralds: [[64, 96], [120, 56], [184, 136]],
            drones: [
                Drone {
                    x: 152,
                    y: 96,
                    vx: -2,
                },
                Drone {
                    x: 96,
                    y: 52,
                    vx: 2,
                },
                Drone {
                    x: 200,
                    y: 140,
                    vx: -2,
                },
            ],
            bolts: Vec::new(),
            edges,
            seed,
            rng_draws: 0,
        };
        s.emeralds[1] = s.next_emerald_spot();
        s.emeralds[2] = s.next_emerald_spot();
        s
    }

    fn next_emerald_spot(&mut self) -> [i32; 2] {
        let mut rng = Rng::resume(self.seed, 1, self.rng_draws);
        let gx = rng.range(3, 29) * 8;
        let gy = rng.range(4, 20) * 8;
        self.rng_draws = rng.draws();
        [gx, gy]
    }

    fn respawn_drone(&mut self, lane: usize) -> Drone {
        let mut rng = Rng::resume(self.seed, 2, self.rng_draws);
        let from_right = rng.chance(1, 2);
        let speed = rng.range(2, 4);
        let y = [56, 96, 136][lane % 3];
        self.rng_draws = rng.draws();
        Drone {
            x: if from_right { ARENA_RIGHT } else { ARENA_LEFT },
            y,
            vx: if from_right { -speed } else { speed },
        }
    }
}

pub struct EmeraldRun;

impl Game for EmeraldRun {
    type Config = Config;
    type State = State;
    const NAME: &'static str = "emerald_run";
    const TICK_RATE: u32 = 30;
    const ESCAPE: EscapeKey = EscapeKey::Back;
    const SCREEN: Screen = Screen::new(256, 192).fit(ScreenFit::Whole);

    fn init(config: &Config, seed: u32) -> Result<State, ConfigError> {
        ConfigError::range("round_seconds", config.round_seconds, 5, 600)?;
        Ok(State::fresh(
            config.round_seconds,
            seed,
            0,
            SmsPadEdges::default(),
        ))
    }

    fn background(_: &State) -> Option<Color> {
        // Authentic Sega Master System 6-bit Sky Cobalt (0, 85, 170 -> CRAM 0x24).
        Some(Color::Rgba(Rgba::rgb(0, 85, 170)))
    }

    fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx) {
        state.edges.update(inputs);
        let p1 = SmsPad::of(inputs, 0);
        let p2 = SmsPad::of(inputs, 1);
        let just1 = state.edges.pressed(0);
        let just2 = state.edges.pressed(1);

        if just1.reset || p1.reset {
            let best = state.best_score.max(state.score);
            *state = State::fresh(state.round_seconds, state.seed, best, state.edges);
            ctx.emit("reset", 0, 0);
            return;
        }

        if just1.pause {
            state.paused = !state.paused;
            ctx.emit("pause", 0, i32::from(state.paused));
            return;
        }

        if state.paused {
            return;
        }

        if state.phase == Phase::Over {
            if just1.button_1 {
                let best = state.best_score.max(state.score);
                *state = State::fresh(state.round_seconds, state.seed, best, state.edges);
                ctx.emit("reset", 0, 0);
            }
            return;
        }

        // Player 2 joins on any Pad 2 input.
        if !state.p2_active && (just2.button_1 || just2.button_2 || p2.axis() != [0, 0]) {
            state.p2_active = true;
            ctx.emit("pickup", 1, 0);
        }

        // Cooldowns & dash/shield timers.
        state.dash_ticks = state.dash_ticks.saturating_sub(1);
        state.shield_ticks = state.shield_ticks.saturating_sub(1);
        state.dash_cooldown = state.dash_cooldown.saturating_sub(1);
        state.hurt_cooldown = state.hurt_cooldown.saturating_sub(1);

        if just1.button_2 && state.dash_cooldown == 0 {
            state.dash_ticks = 6;
            state.shield_ticks = 24;
            state.dash_cooldown = 30;
            ctx.emit("dash", 0, 0);
        }

        // Player 1 movement (screen Y grows downward, while axis[1] > 0 is Up).
        let [ax1, ay1] = p1.axis();
        if [ax1, ay1] != [0, 0] {
            state.p1_dir = [ax1, -ay1];
        }
        let step1 = if state.dash_ticks > 0 { 6 } else { 3 };
        state.p1_x = (state.p1_x + i32::from(ax1) * step1).clamp(ARENA_LEFT, ARENA_RIGHT);
        state.p1_y = (state.p1_y - i32::from(ay1) * step1).clamp(ARENA_TOP, ARENA_BOTTOM);

        // Player 2 movement.
        if state.p2_active {
            let [ax2, ay2] = p2.axis();
            if [ax2, ay2] != [0, 0] {
                state.p2_dir = [ax2, -ay2];
            }
            state.p2_x = (state.p2_x + i32::from(ax2) * 3).clamp(ARENA_LEFT, ARENA_RIGHT);
            state.p2_y = (state.p2_y - i32::from(ay2) * 3).clamp(ARENA_TOP, ARENA_BOTTOM);
        }

        // Pulse bolt firing on Button 1.
        if just1.button_1 && state.bolts.len() < 6 {
            state.bolts.push(Bolt {
                x: state.p1_x,
                y: state.p1_y,
                vx: i32::from(state.p1_dir[0]) * 8,
                vy: i32::from(state.p1_dir[1]) * 8,
            });
            ctx.emit("shoot", 0, 0);
        }
        if state.p2_active && just2.button_1 && state.bolts.len() < 6 {
            state.bolts.push(Bolt {
                x: state.p2_x,
                y: state.p2_y,
                vx: i32::from(state.p2_dir[0]) * 8,
                vy: i32::from(state.p2_dir[1]) * 8,
            });
            ctx.emit("shoot", 1, 0);
        }

        // Advance bolts and test collisions against patrol drones.
        let mut bi = 0;
        while bi < state.bolts.len() {
            state.bolts[bi].x += state.bolts[bi].vx;
            state.bolts[bi].y += state.bolts[bi].vy;
            let bx = state.bolts[bi].x;
            let by = state.bolts[bi].y;
            let out_of_bounds = !(0..=256).contains(&bx) || !(16..=176).contains(&by);
            if out_of_bounds {
                state.bolts.remove(bi);
                continue;
            }
            let mut hit_lane = None;
            for (di, drone) in state.drones.iter().enumerate() {
                if (bx - drone.x).abs() < 8 && (by - drone.y).abs() < 8 {
                    hit_lane = Some(di);
                    break;
                }
            }
            if let Some(di) = hit_lane {
                state.bolts.remove(bi);
                state.score += 25;
                state.drones[di] = state.respawn_drone(di);
                ctx.emit("explode", di as u32, 25);
            } else {
                bi += 1;
            }
        }

        // Advance patrol drones and check player collisions.
        for di in 0..state.drones.len() {
            state.drones[di].x += state.drones[di].vx;
            if state.drones[di].x < ARENA_LEFT || state.drones[di].x > ARENA_RIGHT {
                state.drones[di].vx = -state.drones[di].vx;
                state.drones[di].x = state.drones[di].x.clamp(ARENA_LEFT, ARENA_RIGHT);
            }
            let dx = (state.p1_x - state.drones[di].x).abs();
            let dy = (state.p1_y - state.drones[di].y).abs();
            if dx < 8 && dy < 8 {
                if state.shield_ticks > 0 {
                    state.score += 15;
                    state.drones[di] = state.respawn_drone(di);
                    ctx.emit("explode", di as u32, 15);
                } else if state.hurt_cooldown == 0 {
                    state.hurt_cooldown = 24;
                    state.score = state.score.saturating_sub(5);
                    ctx.emit("hurt", 0, 0);
                }
            }
        }

        // Collect emeralds.
        for ei in 0..state.emeralds.len() {
            let [ex, ey] = state.emeralds[ei];
            let p1_hit = (state.p1_x - ex).abs() < 8 && (state.p1_y - ey).abs() < 8;
            let p2_hit =
                state.p2_active && (state.p2_x - ex).abs() < 8 && (state.p2_y - ey).abs() < 8;
            if p1_hit || p2_hit {
                state.score += 10;
                state.emeralds[ei] = state.next_emerald_spot();
                ctx.emit("emerald", ei as u32, 10);
            }
        }

        state.ticks_left = state.ticks_left.saturating_sub(1);
        if state.ticks_left == 0 {
            state.phase = Phase::Over;
            state.best_score = state.best_score.max(state.score);
            ctx.emit("over", state.score, 0);
        }
    }

    fn hash(state: &State, h: &mut StateHasher) {
        h.write_u32(state.phase as u32);
        h.write_u32(u32::from(state.paused));
        for v in [
            state.round_seconds,
            state.ticks_left,
            state.score,
            state.best_score,
            state.dash_ticks,
            state.shield_ticks,
            state.dash_cooldown,
            state.hurt_cooldown,
            state.seed,
            state.rng_draws,
        ] {
            h.write_u32(v);
        }
        for v in [state.p1_x, state.p1_y, state.p2_x, state.p2_y] {
            h.write_i32(v);
        }
        h.write_u32(u32::from(state.p2_active));
        h.write_i32(i32::from(state.p1_dir[0]) * 16 + i32::from(state.p1_dir[1]));
        h.write_i32(i32::from(state.p2_dir[0]) * 16 + i32::from(state.p2_dir[1]));
        for [ex, ey] in state.emeralds {
            h.write_i32(ex);
            h.write_i32(ey);
        }
        for d in state.drones {
            h.write_i32(d.x);
            h.write_i32(d.y);
            h.write_i32(d.vx);
        }
        h.write_u32(state.bolts.len() as u32);
        for b in &state.bolts {
            h.write_i32(b.x);
            h.write_i32(b.y);
            h.write_i32(b.vx);
            h.write_i32(b.vy);
        }
        state.edges.hash_into(h);
    }

    fn draw(state: &State, out: &mut DrawList) {
        let mut ids = DrawIds::new(1);
        let fill_box = |out: &mut DrawList,
                        ids: &mut DrawIds,
                        [x, y, w, h]: [i32; 4],
                        color: Rgba,
                        layer: i8| {
            out.push_in(
                Space::Screen,
                ids.one(),
                true,
                DrawItem::Fill {
                    center: WorldPos::from_units(Fx::ratio(2 * x + w, 2), Fx::ratio(2 * y + h, 2)),
                    half: Vec2Fx::new(Fx::ratio(w, 2), Fx::ratio(h, 2)),
                    shape: FillShape::Rect,
                    color,
                    layer,
                },
            );
        };

        // 1. Background architecture (Name Table tiles): HUD navy banner, gold trim, terraced emerald ground.
        fill_box(out, &mut ids, [0, 0, 256, 16], Rgba::rgb(0, 0, 85), 0);
        fill_box(out, &mut ids, [0, 15, 256, 1], Rgba::rgb(255, 170, 0), 0);
        fill_box(out, &mut ids, [0, 176, 256, 4], Rgba::rgb(85, 255, 85), 0);
        fill_box(out, &mut ids, [0, 180, 256, 12], Rgba::rgb(0, 170, 85), 0);
        fill_box(out, &mut ids, [32, 80, 64, 4], Rgba::rgb(170, 85, 0), 0);
        fill_box(out, &mut ids, [160, 120, 64, 4], Rgba::rgb(170, 85, 0), 0);

        // 2. HUD score and remaining seconds (Name Table digit tiles, zero system-font dependency).
        out.push_in(
            Space::Screen,
            ids.one(),
            true,
            DrawItem::Number {
                pos: WorldPos::from_units(Fx::from_int(32), Fx::from_int(8)),
                value: state.score,
                digit_height: Fx::from_int(8),
                color: Color::Rgba(Rgba::rgb(255, 255, 85)),
            },
        );
        let seconds = state.ticks_left.div_ceil(Self::TICK_RATE);
        out.push_in(
            Space::Screen,
            ids.one(),
            true,
            DrawItem::Number {
                pos: WorldPos::from_units(Fx::from_int(224), Fx::from_int(8)),
                value: seconds,
                digit_height: Fx::from_int(8),
                color: Color::White,
            },
        );

        // 3. Hardware SAT sprites (<= 16x16 shapes project directly onto Master System SAT 0x3F00..0x3FFF!).
        for [ex, ey] in state.emeralds {
            out.push_in(
                Space::Screen,
                ids.one(),
                false,
                DrawItem::Circle {
                    center: WorldPos::from_units(Fx::from_int(ex + 4), Fx::from_int(ey + 4)),
                    radius: Fx::from_int(4),
                    color: Color::Rgba(Rgba::rgb(255, 255, 85)),
                },
            );
        }

        for d in state.drones {
            out.push_in(
                Space::Screen,
                ids.one(),
                false,
                DrawItem::Rect {
                    center: WorldPos::from_units(Fx::from_int(d.x + 4), Fx::from_int(d.y + 4)),
                    half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
                    color: Color::Rgba(Rgba::rgb(255, 0, 170)),
                },
            );
        }

        for b in &state.bolts {
            out.push_in(
                Space::Screen,
                ids.one(),
                false,
                DrawItem::Rect {
                    center: WorldPos::from_units(Fx::from_int(b.x + 3), Fx::from_int(b.y + 2)),
                    half: Vec2Fx::new(Fx::from_int(3), Fx::from_int(2)),
                    color: Color::White,
                },
            );
        }

        let hero_color = if state.shield_ticks > 0 {
            Color::White
        } else if state.hurt_cooldown % 4 >= 2 {
            Color::Rgba(Rgba::rgb(255, 255, 85))
        } else {
            Color::Rgba(Rgba::rgb(255, 85, 0))
        };
        out.push_in(
            Space::Screen,
            ids.one(),
            false,
            DrawItem::Rect {
                center: WorldPos::from_units(
                    Fx::from_int(state.p1_x + 4),
                    Fx::from_int(state.p1_y + 4),
                ),
                half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
                color: hero_color,
            },
        );

        if state.p2_active {
            out.push_in(
                Space::Screen,
                ids.one(),
                false,
                DrawItem::Rect {
                    center: WorldPos::from_units(
                        Fx::from_int(state.p2_x + 4),
                        Fx::from_int(state.p2_y + 4),
                    ),
                    half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
                    color: Color::Rgba(Rgba::rgb(85, 255, 255)),
                },
            );
        }

        if state.paused {
            fill_box(out, &mut ids, [88, 84, 80, 24], Rgba::rgb(0, 0, 85), 2);
            fill_box(out, &mut ids, [90, 86, 76, 20], Rgba::rgb(255, 170, 0), 2);
            fill_box(out, &mut ids, [92, 88, 72, 16], Rgba::rgb(0, 0, 85), 2);
        } else if state.phase == Phase::Over {
            fill_box(out, &mut ids, [72, 80, 112, 32], Rgba::rgb(0, 0, 85), 2);
            out.push_in(
                Space::Screen,
                ids.one(),
                true,
                DrawItem::Number {
                    pos: WorldPos::from_units(Fx::from_int(128), Fx::from_int(96)),
                    value: state.score,
                    digit_height: Fx::from_int(8),
                    color: Color::White,
                },
            );
        }
    }
}

impl SaveGame for EmeraldRun {
    const GAME_VERSION: &'static str = env!("CARGO_PKG_VERSION");

    fn label(state: &State) -> String {
        alloc::format!("Score {}", state.score)
    }
}

/// Constructs an `sms::Runner<EmeraldRun>` for headless tests or cartridge execution.
pub fn runner(seed: u32) -> Result<Runner<EmeraldRun>, StartError> {
    Runner::new(Config::default(), seed)
}
