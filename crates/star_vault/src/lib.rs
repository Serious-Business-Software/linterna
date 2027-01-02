//! Star Vault: a deterministic `#![no_std]` Atari 2600 arcade game for a `160 x 192` TIA screen.
//!
//! Pilot the courier craft (`Player 0`) through asymmetric vault sectors (`PF0/PF1/PF2`), collect
//! energy cores (`Ball`), blast security drones (`Player 1`) with plasma bolts (`Missile 0`), and
//! dodge drone hazard bolts (`Missile 1`).

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::string::String;
use atari2600::prelude::*;
use serde::{Deserialize, Serialize};

/// Tunable game configuration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Config {
    /// Starting shield count (`1..=9`).
    pub shields: u32,
}

impl Default for Config {
    fn default() -> Config {
        Config { shields: 3 }
    }
}

/// Current game phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    Title,
    Playing,
    GameOver,
}

/// Complete deterministic simulation state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    pub phase: Phase,
    pub sector: u32,
    pub tick: u32,
    pub score: u32,
    pub best: u32,
    pub shields: u32,
    pub start_shields: u32,
    pub wave: u32,
    pub invuln: u32,
    pub ship_x: i32,
    pub ship_y: i32,
    pub shot: Option<[i32; 2]>,
    pub drone_x: i32,
    pub drone_y: i32,
    pub drone_vx: i32,
    pub hazard: Option<[i32; 2]>,
    pub core_x: i32,
    pub core_y: i32,
    pub expert_mode: bool,
    pub edges: ButtonEdges,
    seed: u32,
    draws: u32,
}

/// Asymmetric barrier rectangles `[x0, y0, x1, y1]` for each of the 3 vault sectors.
fn barriers(sector: u32) -> [[i32; 4]; 2] {
    match sector % 3 {
        0 => [[20, 88, 60, 96], [104, 116, 140, 124]],
        1 => [[56, 92, 104, 100], [16, 132, 48, 140]],
        _ => [[24, 76, 52, 84], [92, 104, 136, 112]],
    }
}

fn hits_box(x: i32, y: i32, half: i32, rect: [i32; 4]) -> bool {
    x + half > rect[0] && x - half < rect[2] && y + half > rect[1] && y - half < rect[3]
}

impl State {
    fn next_core(&mut self) -> [i32; 2] {
        let mut rng = Rng::resume(self.seed, 0, self.draws);
        let bars = barriers(self.sector);
        let mut chosen = [80, 136];
        for _ in 0..8 {
            let cx = rng.range(24, 136);
            let cy = rng.range(64, 168);
            if !bars.iter().any(|&b| hits_box(cx, cy, 6, b)) {
                chosen = [cx, cy];
                break;
            }
        }
        self.draws = rng.draws();
        chosen
    }

    fn respawn_drone(&mut self) {
        let mut rng = Rng::resume(self.seed, 1, self.draws);
        let from_left = rng.chance(1, 2);
        let speed = (2 + (self.wave.min(4) as i32) / 2).clamp(2, 4);
        self.drone_x = if from_left { 28 } else { 132 };
        self.drone_y = rng.range(40, 66);
        self.drone_vx = if from_left { speed } else { -speed };
        self.draws = rng.draws();
    }

    fn start_run(&mut self) {
        self.phase = Phase::Playing;
        self.score = 0;
        self.shields = self.start_shields;
        self.wave = 1;
        self.invuln = 0;
        self.ship_x = 80;
        self.ship_y = 160;
        self.shot = None;
        self.hazard = None;
        self.respawn_drone();
        let [cx, cy] = self.next_core();
        self.core_x = cx;
        self.core_y = cy;
    }

    fn step_play(&mut self, inputs: &Inputs, ctx: &mut TickCtx) {
        if self.invuln > 0 {
            self.invuln -= 1;
        }
        let pad = Atari2600Pad::of(inputs, 0);
        self.expert_mode = pad.left_difficulty_a;
        let bars = barriers(self.sector);

        // Steer courier ship with CX40 joystick and slide along vault barriers.
        let [ax, ay] = pad.axis();
        let dx = i32::from(ax) * 3;
        let dy = -i32::from(ay) * 3;
        let nx = (self.ship_x + dx).clamp(16, 144);
        if !bars.iter().any(|&b| hits_box(nx, self.ship_y, 4, b)) {
            self.ship_x = nx;
        }
        let ny = (self.ship_y + dy).clamp(36, 176);
        if !bars.iter().any(|&b| hits_box(self.ship_x, ny, 4, b)) {
            self.ship_y = ny;
        }

        // Fire plasma bolt (Missile 0).
        let fire_edge = self.edges.pressed(0, buttons::ACTION);
        if pad.fire && fire_edge && self.shot.is_none() {
            self.shot = Some([self.ship_x, self.ship_y - 6]);
            ctx.emit("fire", 0, 0);
        }

        // Advance plasma bolt; Difficulty A (`expert_mode`) awards double points!
        let bonus_mul = if self.expert_mode { 2 } else { 1 };
        if let Some([sx, sy]) = self.shot {
            let ny = sy - 6;
            if ny < 28 || bars.iter().any(|&b| hits_box(sx, ny, 1, b)) {
                self.shot = None;
            } else if (sx - self.drone_x).abs() <= 7 && (ny - self.drone_y).abs() <= 7 {
                self.shot = None;
                self.score += 25 * bonus_mul;
                self.wave += 1;
                self.respawn_drone();
                ctx.emit("boom", self.wave, (25 * bonus_mul) as i32);
            } else {
                self.shot = Some([sx, ny]);
            }
        }

        // Patrol security drone (Player 1, faster in Difficulty A) and launch hazard bolts (Missile 1).
        let patrol_step = if self.expert_mode {
            self.drone_vx + self.drone_vx.signum()
        } else {
            self.drone_vx
        };
        self.drone_x += patrol_step;
        if self.drone_x <= 20 || self.drone_x >= 140 {
            self.drone_vx = -self.drone_vx;
            self.drone_x = self.drone_x.clamp(20, 140);
        }
        if self.hazard.is_none() && self.tick.is_multiple_of(24) {
            self.hazard = Some([self.drone_x, self.drone_y + 6]);
        }
        if let Some([hx, hy]) = self.hazard {
            let ny = hy + 4;
            if ny > 180 || bars.iter().any(|&b| hits_box(hx, ny, 1, b)) {
                self.hazard = None;
            } else {
                self.hazard = Some([hx, ny]);
            }
        }

        // Collect energy core (Ball).
        if (self.ship_x - self.core_x).abs() <= 7 && (self.ship_y - self.core_y).abs() <= 8 {
            let pts = 10 * bonus_mul;
            self.score += pts;
            let [cx, cy] = self.next_core();
            self.core_x = cx;
            self.core_y = cy;
            ctx.emit("coin", self.score, pts as i32);
        }

        // Check damage from drone or hazard bolt.
        let hit_drone =
            (self.ship_x - self.drone_x).abs() <= 7 && (self.ship_y - self.drone_y).abs() <= 7;
        let hit_hazard = self
            .hazard
            .is_some_and(|[hx, hy]| (self.ship_x - hx).abs() <= 5 && (self.ship_y - hy).abs() <= 6);
        if self.invuln == 0 && (hit_drone || hit_hazard) {
            if hit_hazard {
                self.hazard = None;
            }
            self.shields = self.shields.saturating_sub(1);
            if self.shields == 0 {
                self.phase = Phase::GameOver;
                self.best = self.best.max(self.score);
                ctx.emit("over", self.score, 0);
            } else {
                self.invuln = 20;
                ctx.emit("hit", self.shields, 0);
            }
        }
    }
}

/// Star Vault [`Game`] implementation.
pub struct StarVault;

impl Game for StarVault {
    type Config = Config;
    type State = State;
    const NAME: &'static str = "star_vault";
    const TICK_RATE: u32 = 30;
    const SCREEN: Screen = Screen {
        size: [160, 192],
        ..Screen::PORTRAIT
    };

    fn init(config: &Config, seed: u32) -> Result<State, ConfigError> {
        if !(1..=9).contains(&config.shields) {
            return Err(ConfigError::Invalid {
                field: "shields".into(),
                problem: String::from("must be from 1 to 9"),
            });
        }
        let mut state = State {
            phase: Phase::Title,
            sector: 0,
            tick: 0,
            score: 0,
            best: 0,
            shields: config.shields,
            start_shields: config.shields,
            wave: 1,
            invuln: 0,
            ship_x: 80,
            ship_y: 160,
            shot: None,
            drone_x: 44,
            drone_y: 48,
            drone_vx: 2,
            hazard: None,
            core_x: 80,
            core_y: 132,
            expert_mode: false,
            edges: ButtonEdges::default(),
            seed,
            draws: 0,
        };
        state.start_run();
        state.phase = Phase::Title;
        Ok(state)
    }

    fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx) {
        let pad = Atari2600Pad::of(inputs, 0);
        state.edges.update(inputs);
        state.tick = state.tick.wrapping_add(1);
        state.expert_mode = pad.left_difficulty_a;

        // Console GAME RESET (`pad.game_reset`) starts a fresh run from any phase.
        if pad.game_reset
            && state
                .edges
                .pressed(0, buttons::START | console_buttons::GAME_RESET)
        {
            state.start_run();
            ctx.emit("coin", 0, 0);
            return;
        }

        if state.phase == Phase::Playing {
            state.step_play(inputs, ctx);
            return;
        }

        // Gentle attract-mode patrol on Title / GameOver.
        state.drone_x += state.drone_vx;
        if state.drone_x <= 20 || state.drone_x >= 140 {
            state.drone_vx = -state.drone_vx;
        }
        if pad.game_select
            && state
                .edges
                .pressed(0, buttons::SECONDARY | console_buttons::GAME_SELECT)
        {
            state.sector = (state.sector + 1) % 3;
            ctx.emit("click", state.sector, 0);
        } else if pad.fire && state.edges.pressed(0, buttons::ACTION) {
            state.start_run();
            ctx.emit("coin", 0, 0);
        }
    }

    fn hash(state: &State, h: &mut StateHasher) {
        h.write_u32(state.phase as u32);
        for v in [
            state.sector,
            state.tick,
            state.score,
            state.best,
            state.shields,
            state.start_shields,
            state.wave,
            state.invuln,
            state.seed,
            state.draws,
        ] {
            h.write_u32(v);
        }
        for v in [
            state.ship_x,
            state.ship_y,
            state.drone_x,
            state.drone_y,
            state.drone_vx,
            state.core_x,
            state.core_y,
        ] {
            h.write_i32(v);
        }
        match state.shot {
            Some([x, y]) => {
                h.write_u32(1);
                h.write_i32(x);
                h.write_i32(y);
            }
            None => h.write_u32(0),
        }
        match state.hazard {
            Some([x, y]) => {
                h.write_u32(1);
                h.write_i32(x);
                h.write_i32(y);
            }
            None => h.write_u32(0),
        }
        h.write_u32(u32::from(state.expert_mode));
        state.edges.hash_into(h);
    }

    fn background(_state: &State) -> Option<Color> {
        Some(Color::Black)
    }

    fn in_play(state: &State) -> bool {
        state.phase == Phase::Playing
    }

    fn draw(state: &State, out: &mut DrawList) {
        let mut ids = DrawIds::new(1);
        let wall_color = match state.sector % 3 {
            0 => Color::Yellow,
            1 => Color::Green,
            _ => Color::Purple,
        };

        // Vault arena border walls (wide/tall -> 40x48 asymmetric TIA playfield).
        for [cx, cy, hx, hy] in [
            [80, 26, 80, 2],
            [80, 186, 80, 4],
            [4, 106, 4, 76],
            [156, 106, 4, 76],
        ] {
            out.push_in(
                Space::Screen,
                ids.one(),
                true,
                DrawItem::Rect {
                    center: WorldPos::from_units(Fx::from_int(cx), Fx::from_int(cy)),
                    half: Vec2Fx::new(Fx::from_int(hx), Fx::from_int(hy)),
                    color: wall_color,
                },
            );
        }

        // Asymmetric sector barriers on the playfield (made >= 36 px wide or pushed as wide walls).
        for [x0, y0, x1, y1] in barriers(state.sector) {
            out.push_in(
                Space::Screen,
                ids.one(),
                true,
                DrawItem::Rect {
                    center: WorldPos::from_units(
                        Fx::from_int((x0 + x1) / 2),
                        Fx::from_int((y0 + y1) / 2),
                    ),
                    half: Vec2Fx::new(
                        Fx::from_int(((x1 - x0) / 2).max(18)),
                        Fx::from_int((y1 - y0) / 2),
                    ),
                    color: wall_color,
                },
            );
        }

        // HUD score or banner on the top playfield band.
        let shown_number = if state.phase == Phase::GameOver {
            state.best.max(state.score)
        } else {
            state.score
        };
        out.push_in(
            Space::Screen,
            ids.one(),
            true,
            DrawItem::Number {
                pos: WorldPos::from_units(Fx::from_int(80), Fx::from_int(12)),
                value: shown_number,
                digit_height: Fx::from_int(16),
                color: wall_color,
            },
        );

        // Courier ship -> TIA Player 0 (GRP0). Blink every 2 ticks while invulnerable.
        if state.invuln & 2 == 0 {
            out.push_in(
                Space::Screen,
                ids.one(),
                true,
                DrawItem::Rect {
                    center: WorldPos::from_units(
                        Fx::from_int(state.ship_x),
                        Fx::from_int(state.ship_y),
                    ),
                    half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
                    color: Color::Cyan,
                },
            );
        }

        // Player plasma bolt -> TIA Missile 0 (ENAM0, same color as Player 0).
        if let Some([sx, sy]) = state.shot {
            out.push_in(
                Space::Screen,
                ids.one(),
                true,
                DrawItem::Rect {
                    center: WorldPos::from_units(Fx::from_int(sx), Fx::from_int(sy)),
                    half: Vec2Fx::new(Fx::from_int(1), Fx::from_int(4)),
                    color: Color::Cyan,
                },
            );
        }

        // Security drone -> TIA Player 1 (GRP1).
        out.push_in(
            Space::Screen,
            ids.one(),
            true,
            DrawItem::Circle {
                center: WorldPos::from_units(
                    Fx::from_int(state.drone_x),
                    Fx::from_int(state.drone_y),
                ),
                radius: Fx::from_int(4),
                color: Color::Red,
            },
        );

        // Enemy hazard bolt -> TIA Missile 1 (ENAM1, same color as Player 1).
        if let Some([hx, hy]) = state.hazard {
            out.push_in(
                Space::Screen,
                ids.one(),
                true,
                DrawItem::Rect {
                    center: WorldPos::from_units(Fx::from_int(hx), Fx::from_int(hy)),
                    half: Vec2Fx::new(Fx::from_int(1), Fx::from_int(4)),
                    color: Color::Red,
                },
            );
        }

        // Collectible energy core -> TIA Ball (ENABL, same color as Playfield).
        out.push_in(
            Space::Screen,
            ids.one(),
            true,
            DrawItem::Rect {
                center: WorldPos::from_units(
                    Fx::from_int(state.core_x),
                    Fx::from_int(state.core_y),
                ),
                half: Vec2Fx::new(Fx::from_int(2), Fx::from_int(4)),
                color: wall_color,
            },
        );
    }
}

/// Constructs an Atari 2600 [`Runner`] for Star Vault with default configuration.
pub fn runner(seed: u32) -> Result<Runner<StarVault>, StartError> {
    Runner::new(Config::default(), seed)
}
