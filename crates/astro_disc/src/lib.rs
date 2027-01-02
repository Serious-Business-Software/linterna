//! Astro Disc: a `#![no_std]`, float-free, 16-color arcade space game tailored for Mattel Intellivision (`160 x 96`)
//! and playable in a desktop window (`cargo run -p astro_disc`).
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::format;
use intellivision::prelude::*;
use serde::{Deserialize, Serialize};

/// Sub-pixel units per logical STIC pixel (`160 x 96`).
pub const SUB: i32 = 16;

const PLAY_LEFT: i32 = 8 * SUB;
const PLAY_RIGHT: i32 = 152 * SUB;
const PLAY_TOP: i32 = 14 * SUB;
const PLAY_BOTTOM: i32 = 86 * SUB;
const SHIP_SPEED: i32 = 28;
const BOLT_SPEED: i32 = 56;

/// Tunable match rules for [`AstroDisc`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Config {
    /// Round length in seconds (`10..=600`).
    pub seconds: u32,
    /// Starting hull shields (`1..=9`).
    pub shields: u32,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            seconds: 60,
            shields: 3,
        }
    }
}

/// Match phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    Title,
    Playing,
    Over,
}

/// Collectible energy core drifting across the sector.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Core {
    pub x: i32,
    pub y: i32,
    pub vx: i32,
    pub vy: i32,
}

/// Hostile meteor/drone hazard patrolling the sector.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Drone {
    pub x: i32,
    pub y: i32,
    pub vx: i32,
    pub vy: i32,
}

/// Active plasma bolt fired by the player's side action button.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bolt {
    pub x: i32,
    pub y: i32,
    pub vx: i32,
    pub vy: i32,
    pub ttl: u32,
}

/// Complete deterministic simulation state of [`AstroDisc`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    pub phase: Phase,
    pub tick: u32,
    pub round_seconds: u32,
    pub max_shields: u32,
    pub ticks_left: u32,
    pub score: u32,
    pub best: u32,
    pub shields: u32,
    pub ship_x: i32,
    pub ship_y: i32,
    pub aim_dir: u8,
    pub gear: u8,
    pub cooldown: u32,
    pub invuln: u32,
    pub bolt: Option<Bolt>,
    pub cores: [Core; 2],
    pub drones: [Drone; 3],
    pub edges: ButtonEdges,
    seed: u32,
    draws: u32,
}

impl State {
    fn next_rng(&mut self, lo: i32, hi_exclusive: i32) -> i32 {
        let mut rng = Rng::resume(self.seed, 0, self.draws);
        let val = rng.range(lo, hi_exclusive);
        self.draws = rng.draws();
        val
    }

    fn spawn_core(&mut self) -> Core {
        let x = self.next_rng(18, 142) * SUB;
        let y = self.next_rng(20, 80) * SUB;
        let vx = if self.next_rng(0, 2) == 0 { 10 } else { -10 };
        let vy = if self.next_rng(0, 2) == 0 { 8 } else { -8 };
        Core { x, y, vx, vy }
    }

    fn spawn_drone(&mut self) -> Drone {
        // Spawn near sector edges away from the center starting position.
        let side = self.next_rng(0, 2);
        let x = if side == 0 {
            self.next_rng(12, 36) * SUB
        } else {
            self.next_rng(124, 148) * SUB
        };
        let y = self.next_rng(18, 82) * SUB;
        let vx = if side == 0 {
            self.next_rng(12, 22)
        } else {
            -self.next_rng(12, 22)
        };
        let vy = if self.next_rng(0, 2) == 0 { 12 } else { -12 };
        Drone { x, y, vx, vy }
    }

    fn begin_round(&mut self) {
        self.phase = Phase::Playing;
        self.ticks_left = self.round_seconds * AstroDisc::TICK_RATE;
        self.score = 0;
        self.shields = self.max_shields;
        self.ship_x = 80 * SUB;
        self.ship_y = 52 * SUB;
        self.aim_dir = DiscDir::E as u8;
        self.gear = 2;
        self.cooldown = 0;
        self.invuln = 0;
        self.bolt = None;
        self.cores = [self.spawn_core(), self.spawn_core()];
        self.drones = [self.spawn_drone(), self.spawn_drone(), self.spawn_drone()];
    }

    fn drift_actors(&mut self) {
        for core in &mut self.cores {
            core.x += core.vx;
            core.y += core.vy;
            if core.x < PLAY_LEFT || core.x > PLAY_RIGHT {
                core.vx = -core.vx;
                core.x = core.x.clamp(PLAY_LEFT, PLAY_RIGHT);
            }
            if core.y < PLAY_TOP || core.y > PLAY_BOTTOM {
                core.vy = -core.vy;
                core.y = core.y.clamp(PLAY_TOP, PLAY_BOTTOM);
            }
        }
        for drone in &mut self.drones {
            drone.x += drone.vx;
            drone.y += drone.vy;
            if drone.x < PLAY_LEFT || drone.x > PLAY_RIGHT {
                drone.vx = -drone.vx;
                drone.x = drone.x.clamp(PLAY_LEFT, PLAY_RIGHT);
            }
            if drone.y < PLAY_TOP || drone.y > PLAY_BOTTOM {
                drone.vy = -drone.vy;
                drone.y = drone.y.clamp(PLAY_TOP, PLAY_BOTTOM);
            }
        }
    }

    fn step_playing(&mut self, inputs: &Inputs, ctx: &mut TickCtx) {
        let pad = IntellivisionPad::of(inputs, 0);
        // Keypad 1..=3 selects flight thruster gear on the Intellivision numeric pad.
        if let Some(KeypadKey::Digit(d @ 1..=3)) = pad.keypad
            && self.gear != d
        {
            self.gear = d;
            ctx.emit("click", u32::from(d), 0);
        }
        let base_speed = match self.gear {
            1 => SHIP_SPEED - 8,
            3 => SHIP_SPEED + 10,
            _ => SHIP_SPEED,
        };
        let speed = if pad.left_action || pad.right_action {
            base_speed + 12
        } else {
            base_speed
        };
        if let Some(dir) = pad.disc_dir {
            self.aim_dir = dir & 0x0F;
        }
        let [vx, vy] = pad.screen_velocity(speed);
        self.ship_x = (self.ship_x + vx).clamp(PLAY_LEFT, PLAY_RIGHT);
        self.ship_y = (self.ship_y + vy).clamp(PLAY_TOP, PLAY_BOTTOM);

        if self.cooldown > 0 {
            self.cooldown -= 1;
        }
        if self.invuln > 0 {
            self.invuln -= 1;
        }

        if (self.edges.pressed(0, buttons::ACTION)
            || pad.top_action && self.cooldown == 0 && self.bolt.is_none())
            && self.bolt.is_none()
            && self.cooldown == 0
        {
            let aim_pad = IntellivisionPad {
                disc_dir: Some(self.aim_dir),
                disc: intellivision::pad::disc_from_index(self.aim_dir),
                ..IntellivisionPad::default()
            };
            let [bvx, bvy] = aim_pad.screen_velocity(BOLT_SPEED);
            let [ox, oy] = aim_pad.screen_velocity(4 * SUB);
            self.bolt = Some(Bolt {
                x: self.ship_x + ox,
                y: self.ship_y + oy,
                vx: bvx,
                vy: bvy,
                ttl: 24,
            });
            self.cooldown = 6;
            ctx.emit("fire", 0, 0);
        }

        if let Some(mut bolt) = self.bolt.take() {
            bolt.x += bolt.vx;
            bolt.y += bolt.vy;
            if bolt.ttl > 1
                && (PLAY_LEFT..=PLAY_RIGHT).contains(&bolt.x)
                && (PLAY_TOP..=PLAY_BOTTOM).contains(&bolt.y)
            {
                bolt.ttl -= 1;
                self.bolt = Some(bolt);
            }
        }

        self.drift_actors();

        // Check collectible energy cores against player ship.
        let hit_dist = 7 * SUB;
        for i in 0..self.cores.len() {
            let dx = (self.cores[i].x - self.ship_x).abs();
            let dy = (self.cores[i].y - self.ship_y).abs();
            if dx <= hit_dist && dy <= hit_dist {
                self.score += 10;
                self.cores[i] = self.spawn_core();
                ctx.emit("pickup", self.score, 10);
            }
        }

        // Check plasma bolt against hazard drones.
        if let Some(bolt) = self.bolt {
            for i in 0..self.drones.len() {
                let dx = (self.drones[i].x - bolt.x).abs();
                let dy = (self.drones[i].y - bolt.y).abs();
                if dx <= hit_dist && dy <= hit_dist {
                    self.score += 25;
                    self.bolt = None;
                    self.drones[i] = self.spawn_drone();
                    ctx.emit("blast", self.score, 25);
                    break;
                }
            }
        }

        // Check hazard drones against vulnerable player ship.
        if self.invuln == 0 {
            for i in 0..self.drones.len() {
                let dx = (self.drones[i].x - self.ship_x).abs();
                let dy = (self.drones[i].y - self.ship_y).abs();
                if dx <= 6 * SUB && dy <= 6 * SUB {
                    self.shields = self.shields.saturating_sub(1);
                    self.invuln = 25;
                    self.drones[i] = self.spawn_drone();
                    ctx.emit("hit", self.shields, -1);
                    if self.shields == 0 {
                        self.phase = Phase::Over;
                        self.best = self.best.max(self.score);
                        ctx.emit("over", self.score, 0);
                        return;
                    }
                    break;
                }
            }
        }

        if self.ticks_left > 0 {
            self.ticks_left -= 1;
        }
        if self.ticks_left == 0 {
            self.phase = Phase::Over;
            self.best = self.best.max(self.score);
            ctx.emit("end", self.score, 0);
        }
    }
}

/// Astro Disc game marker implementing [`Game`].
pub struct AstroDisc;

impl Game for AstroDisc {
    type Config = Config;
    type State = State;
    const NAME: &'static str = "astro_disc";
    const TICK_RATE: u32 = 30;
    const SCREEN: Screen = Screen {
        size: [160, 96],
        ..Screen::LANDSCAPE
    };

    fn init(config: &Config, seed: u32) -> Result<State, ConfigError> {
        let seconds = ConfigError::range("seconds", config.seconds, 10, 600)?;
        let shields = ConfigError::range("shields", config.shields, 1, 9)?;
        let mut state = State {
            phase: Phase::Title,
            tick: 0,
            round_seconds: seconds,
            max_shields: shields,
            ticks_left: seconds * Self::TICK_RATE,
            score: 0,
            best: 0,
            shields,
            ship_x: 80 * SUB,
            ship_y: 52 * SUB,
            aim_dir: DiscDir::E as u8,
            gear: 2,
            cooldown: 0,
            invuln: 0,
            bolt: None,
            cores: [Core::default(); 2],
            drones: [Drone::default(); 3],
            edges: ButtonEdges::default(),
            seed,
            draws: 0,
        };
        state.begin_round();
        state.phase = Phase::Title;
        Ok(state)
    }

    fn background(_state: &State) -> Option<Color> {
        Some(Color::Black)
    }

    fn in_play(state: &State) -> bool {
        state.phase == Phase::Playing
    }

    fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx) {
        state.edges.update(inputs);
        state.tick = state.tick.wrapping_add(1);
        if state.phase == Phase::Playing {
            state.step_playing(inputs, ctx);
            return;
        }
        state.drift_actors();
        let pad = IntellivisionPad::of(inputs, 0);
        if state.edges.pressed(0, buttons::ACTION)
            || state.edges.pressed(0, buttons::START)
            || pad.keypad == Some(KeypadKey::Enter)
        {
            state.begin_round();
            ctx.emit("start", 0, 0);
        }
    }

    fn hash(state: &State, h: &mut StateHasher) {
        h.write_u32(state.phase as u32);
        for v in [
            state.tick,
            state.round_seconds,
            state.max_shields,
            state.ticks_left,
            state.score,
            state.best,
            state.shields,
            state.cooldown,
            state.invuln,
            state.seed,
            state.draws,
        ] {
            h.write_u32(v);
        }
        for v in [
            state.ship_x,
            state.ship_y,
            i32::from(state.aim_dir),
            i32::from(state.gear),
        ] {
            h.write_i32(v);
        }
        match state.bolt {
            Some(b) => {
                h.write_u32(1);
                for v in [b.x, b.y, b.vx, b.vy] {
                    h.write_i32(v);
                }
                h.write_u32(b.ttl);
            }
            None => h.write_u32(0),
        }
        for c in &state.cores {
            for v in [c.x, c.y, c.vx, c.vy] {
                h.write_i32(v);
            }
        }
        for d in &state.drones {
            for v in [d.x, d.y, d.vx, d.vy] {
                h.write_i32(v);
            }
        }
        state.edges.hash_into(h);
    }

    fn draw(state: &State, out: &mut DrawList) {
        let mut id = 1u32;
        let mut push = |item: DrawItem| {
            out.push_in(Space::Screen, id, false, item);
            id += 1;
        };

        // Top 8px royal-blue HUD ribbon (row 0 of BACKTAB).
        push(DrawItem::Fill {
            center: WorldPos::from_units(Fx::from_int(80), Fx::from_int(4)),
            half: Vec2Fx::new(Fx::from_int(80), Fx::from_int(4)),
            shape: FillShape::Rect,
            color: Color::Blue.rgba(),
            layer: -3,
        });
        // Grounded planetary horizon ridge along bottom 8px (row 11 of BACKTAB).
        push(DrawItem::Fill {
            center: WorldPos::from_units(Fx::from_int(80), Fx::from_int(92)),
            half: Vec2Fx::new(Fx::from_int(80), Fx::from_int(4)),
            shape: FillShape::Rect,
            color: Color::Dim.rgba(),
            layer: -3,
        });

        // HUD GROM ASCII text: score on the left, hull shields on the right.
        push(DrawItem::Text {
            pos: WorldPos::from_units(Fx::from_int(0), Fx::from_int(0)),
            text: format!("SC {:04}", state.score),
            font: FontId::DEFAULT,
            px: 8,
            color: Color::Yellow,
            align: Align::Left,
            max_width: None,
            layer: 3,
        });
        push(DrawItem::Text {
            pos: WorldPos::from_units(Fx::from_int(160), Fx::from_int(0)),
            text: format!("SH {}", state.shields),
            font: FontId::DEFAULT,
            px: 8,
            color: Color::White,
            align: Align::Right,
            max_width: None,
            layer: 3,
        });

        // Foreground actors -> allocated onto hardware STIC MOBs 0..6!
        // MOB 0: Player Star-Runner (blinks briefly during post-hit invulnerability).
        if state.invuln % 4 < 3 {
            push(DrawItem::Circle {
                center: WorldPos::from_units(
                    Fx::from_int(state.ship_x / SUB),
                    Fx::from_int(state.ship_y / SUB),
                ),
                radius: Fx::from_int(3),
                color: Color::Cyan,
            });
        }
        // MOB 1: Active plasma bolt.
        if let Some(bolt) = state.bolt {
            push(DrawItem::Circle {
                center: WorldPos::from_units(
                    Fx::from_int(bolt.x / SUB),
                    Fx::from_int(bolt.y / SUB),
                ),
                radius: Fx::from_int(2),
                color: Color::White,
            });
        }
        // MOBs 2..3: Collectible energy cores.
        for core in &state.cores {
            push(DrawItem::Circle {
                center: WorldPos::from_units(
                    Fx::from_int(core.x / SUB),
                    Fx::from_int(core.y / SUB),
                ),
                radius: Fx::from_int(3),
                color: Color::Yellow,
            });
        }
        // MOBs 4..6: Patrol hazard drones.
        for drone in &state.drones {
            push(DrawItem::Circle {
                center: WorldPos::from_units(
                    Fx::from_int(drone.x / SUB),
                    Fx::from_int(drone.y / SUB),
                ),
                radius: Fx::from_int(3),
                color: Color::Red,
            });
        }

        // Title / Game Over banner text in crisp zero-GRAM GROM ASCII cards.
        match state.phase {
            Phase::Title => {
                push(DrawItem::Text {
                    pos: WorldPos::from_units(Fx::from_int(80), Fx::from_int(32)),
                    text: "ASTRO DISC".into(),
                    font: FontId::DEFAULT,
                    px: 8,
                    color: Color::Cyan,
                    align: Align::Center,
                    max_width: None,
                    layer: 4,
                });
                push(DrawItem::Text {
                    pos: WorldPos::from_units(Fx::from_int(80), Fx::from_int(48)),
                    text: "PRESS FIRE".into(),
                    font: FontId::DEFAULT,
                    px: 8,
                    color: Color::White,
                    align: Align::Center,
                    max_width: None,
                    layer: 4,
                });
            }
            Phase::Over => {
                push(DrawItem::Text {
                    pos: WorldPos::from_units(Fx::from_int(80), Fx::from_int(32)),
                    text: "SECTOR OVER".into(),
                    font: FontId::DEFAULT,
                    px: 8,
                    color: Color::Orange,
                    align: Align::Center,
                    max_width: None,
                    layer: 4,
                });
                push(DrawItem::Text {
                    pos: WorldPos::from_units(Fx::from_int(80), Fx::from_int(48)),
                    text: format!("BEST {:04}", state.best),
                    font: FontId::DEFAULT,
                    px: 8,
                    color: Color::Yellow,
                    align: Align::Center,
                    max_width: None,
                    layer: 4,
                });
            }
            Phase::Playing => {}
        }
    }
}

/// Constructs an Intellivision [`Runner`] for [`AstroDisc`] with default settings.
pub fn runner(seed: u32) -> Result<Runner<AstroDisc>, StartError> {
    Runner::new(Config::default(), seed)
}
