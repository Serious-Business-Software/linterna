//! Star Knight: a deterministic `#![no_std]` 256x224 Super NES arcade starfighter game.
//!
//! - **D-pad**: Fly the Star Knight across the 256x224 sector
//! - **A (`buttons::ACTION`)**: Fire plasma bolts (`"laser"` SPC700 Square voice)
//! - **B (`buttons::SECONDARY`)**: Trigger Nova Shield (`"shield"` SPC700 Triangle voice)
//! - **Start (`buttons::START`)**: Quick-save current run to battery-backed SRAM
//! - **Select (`buttons::BACK`)**: Quick-load saved run from battery-backed SRAM
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod sprites;

use alloc::string::String;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};
use snes::prelude::*;

const MAX_BOLTS: usize = 6;
const COMET_COUNT: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Config {
    /// Player movement speed in pixels per 60 Hz tick (`1..=8`).
    pub ship_speed: i32,
    /// Starting hull integrity (`1..=9`).
    pub lives: u32,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            ship_speed: 3,
            lives: 3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bolt {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comet {
    pub x: i32,
    pub y: i32,
    pub vx: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spark {
    pub x: i32,
    pub y: i32,
    pub ttl: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    pub tick: u32,
    pub ship_x: i32,
    pub ship_y: i32,
    pub ship_speed: i32,
    pub cooldown: u32,
    pub shield_ticks: u32,
    pub hurt_ticks: u32,
    pub lives: u32,
    pub score: u32,
    pub wave: u32,
    pub bolts: Vec<Bolt>,
    pub comets: Vec<Comet>,
    pub sparks: Vec<Spark>,
    pub prev_pad: SnesPad,
    seed: u32,
    rng_draws: u32,
}

impl State {
    fn spawn_comet(&mut self, slot: usize) -> Comet {
        let mut rng = Rng::resume(self.seed, 0, self.rng_draws);
        let x = 252 + (slot as i32) * 28 + rng.range(0, 24);
        let y = rng.range(36, 192);
        let vx = -rng.range(2, 4);
        self.rng_draws = rng.draws();
        Comet { x, y, vx }
    }
}

pub struct StarKnight;

impl Game for StarKnight {
    type Config = Config;
    type State = State;
    const NAME: &'static str = "star_knight";
    const TICK_RATE: u32 = 60;
    const SCREEN: Screen = Screen {
        size: [256, 224],
        ..Screen::LANDSCAPE
    };

    fn init(config: &Config, seed: u32) -> Result<State, ConfigError> {
        ConfigError::range("ship_speed", config.ship_speed, 1, 8)?;
        ConfigError::range("lives", config.lives, 1, 9)?;
        let mut state = State {
            tick: 0,
            ship_x: 48,
            ship_y: 112,
            ship_speed: config.ship_speed,
            cooldown: 0,
            shield_ticks: 0,
            hurt_ticks: 0,
            lives: config.lives,
            score: 0,
            wave: 1,
            bolts: Vec::new(),
            comets: Vec::with_capacity(COMET_COUNT),
            sparks: Vec::new(),
            prev_pad: SnesPad::default(),
            seed,
            rng_draws: 0,
        };
        // Comet 0 begins directly downrange in the knight's firing lane so an immediate shot intercepts cleanly.
        state.comets.push(Comet {
            x: 104,
            y: 112,
            vx: -2,
        });
        for slot in 1..COMET_COUNT {
            let comet = state.spawn_comet(slot);
            state.comets.push(comet);
        }
        Ok(state)
    }

    fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx) {
        let pad = SnesPad::of(inputs, 0);
        let just = pad.pressed_since(state.prev_pad);
        state.prev_pad = pad;
        state.tick = state.tick.wrapping_add(1);

        if just.start {
            ctx.save_to(0);
        }
        if just.select {
            ctx.load_from(0);
            return;
        }

        // Player 1 movement via typed 12-button SnesPad (`Y` engages turbo thrusters; `L`/`R` bank vertically!).
        let [ax, ay] = pad.dpad_axis();
        let speed = if pad.y {
            state.ship_speed * 2
        } else {
            state.ship_speed
        };
        let bank_dy = (if just.r { 14 } else { 0 }) - (if just.l { 14 } else { 0 });
        let dx = i32::from(ax) * speed;
        let dy = -i32::from(ay) * speed + bank_dy;
        state.ship_x = (state.ship_x + dx).clamp(16, 232);
        state.ship_y = (state.ship_y + dy).clamp(32, 196);

        if state.cooldown > 0 {
            state.cooldown -= 1;
        }
        if state.shield_ticks > 0 {
            state.shield_ticks -= 1;
        }
        if state.hurt_ticks > 0 {
            state.hurt_ticks -= 1;
        }

        // Fire plasma bolt on A (`just.a` or held rapid-fire), or twin spread volley on X!
        if (just.a || (pad.a && state.cooldown == 0)) && state.bolts.len() < MAX_BOLTS {
            state.bolts.push(Bolt {
                x: state.ship_x + 12,
                y: state.ship_y,
            });
            state.cooldown = 10;
            ctx.emit("laser", state.bolts.len() as u32, 0);
        } else if just.x && state.bolts.len() + 2 <= MAX_BOLTS {
            state.bolts.push(Bolt {
                x: state.ship_x + 10,
                y: (state.ship_y - 6).max(24),
            });
            state.bolts.push(Bolt {
                x: state.ship_x + 10,
                y: (state.ship_y + 6).min(208),
            });
            state.cooldown = 14;
            ctx.emit("laser", state.bolts.len() as u32, 1);
        }

        // Activate Nova Shield on B press.
        if just.b && state.shield_ticks == 0 {
            state.shield_ticks = 30;
            ctx.emit("shield", 0, 0);
        }

        // Advance bolts.
        for bolt in &mut state.bolts {
            bolt.x += 8;
        }
        state.bolts.retain(|b| b.x <= 260);

        // Advance comets.
        for idx in 0..state.comets.len() {
            state.comets[idx].x += state.comets[idx].vx;
            if state.comets[idx].x < -12 {
                state.comets[idx] = state.spawn_comet(idx);
            }
        }

        // Bolt vs Comet collisions.
        let mut b_idx = 0;
        while b_idx < state.bolts.len() {
            let bolt = state.bolts[b_idx];
            let hit = state
                .comets
                .iter()
                .position(|c| near(bolt.x, c.x) && near(bolt.y, c.y));
            if let Some(c_idx) = hit {
                let cx = state.comets[c_idx].x;
                let cy = state.comets[c_idx].y;
                state.bolts.remove(b_idx);
                state.sparks.push(Spark {
                    x: cx,
                    y: cy,
                    ttl: 10,
                });
                state.comets[c_idx] = state.spawn_comet(c_idx);
                state.score = state.score.saturating_add(100);
                let new_wave = 1 + state.score / 500;
                if new_wave > state.wave {
                    state.wave = new_wave;
                    ctx.emit("wave", state.wave, 0);
                }
                ctx.emit("hit", state.score, 0);
            } else {
                b_idx += 1;
            }
        }

        // Ship vs Comet collisions.
        for idx in 0..state.comets.len() {
            let c = state.comets[idx];
            if near(state.ship_x, c.x) && near(state.ship_y, c.y) {
                if state.shield_ticks > 0 {
                    state.score = state.score.saturating_add(50);
                    state.sparks.push(Spark {
                        x: c.x,
                        y: c.y,
                        ttl: 8,
                    });
                    state.comets[idx] = state.spawn_comet(idx);
                    ctx.emit("hit", state.score, 0);
                } else if state.hurt_ticks == 0 {
                    state.hurt_ticks = 30;
                    if state.lives > 1 {
                        state.lives -= 1;
                    }
                    state.comets[idx] = state.spawn_comet(idx);
                    ctx.emit("hurt", state.lives, 0);
                }
            }
        }

        for spark in &mut state.sparks {
            spark.ttl = spark.ttl.saturating_sub(1);
        }
        state.sparks.retain(|s| s.ttl > 0);
    }

    fn hash(state: &State, h: &mut StateHasher) {
        for v in [
            state.tick,
            state.cooldown,
            state.shield_ticks,
            state.hurt_ticks,
            state.lives,
            state.score,
            state.wave,
            state.seed,
            state.rng_draws,
        ] {
            h.write(&v);
        }
        for v in [state.ship_x, state.ship_y, state.ship_speed] {
            h.write(&v);
        }
        h.write(&(state.bolts.len() as u32));
        for b in &state.bolts {
            h.write(&b.x);
            h.write(&b.y);
        }
        h.write(&(state.comets.len() as u32));
        for c in &state.comets {
            h.write(&c.x);
            h.write(&c.y);
            h.write(&c.vx);
        }
        h.write(&(state.sparks.len() as u32));
        for s in &state.sparks {
            h.write(&s.x);
            h.write(&s.y);
            h.write(&s.ttl);
        }
        h.write(&u32::from(state.prev_pad.to_hardware_bits()));
    }

    fn background(_state: &State) -> Option<Color> {
        Some(Color::Rgba(Rgba::rgb(8, 12, 32)))
    }

    fn draw(state: &State, out: &mut DrawList) {
        let mut ids = DrawIds::new(1);

        // BG1 Deep-space nebula bands & lower planetary horizon ridge.
        out.push_in(
            Space::Screen,
            ids.one(),
            false,
            DrawItem::Fill {
                center: WorldPos::from_units(Fx::from_int(128), Fx::from_int(12)),
                half: Vec2Fx::new(Fx::from_int(128), Fx::from_int(12)),
                shape: FillShape::Rect,
                color: Rgba::rgb(16, 24, 56),
                layer: -3,
            },
        );
        out.push_in(
            Space::Screen,
            ids.one(),
            false,
            DrawItem::Fill {
                center: WorldPos::from_units(Fx::from_int(128), Fx::from_int(180)),
                half: Vec2Fx::new(Fx::from_int(128), Fx::from_int(20)),
                shape: FillShape::Rect,
                color: Rgba::rgb(24, 24, 64),
                layer: -3,
            },
        );
        out.push_in(
            Space::Screen,
            ids.one(),
            false,
            DrawItem::Fill {
                center: WorldPos::from_units(Fx::from_int(128), Fx::from_int(212)),
                half: Vec2Fx::new(Fx::from_int(128), Fx::from_int(12)),
                shape: FillShape::Rect,
                color: Rgba::rgb(40, 56, 104),
                layer: -2,
            },
        );

        // Incoming Comets (16x16 OAM sprites).
        for comet in &state.comets {
            out.push_in(
                Space::Screen,
                ids.one(),
                false,
                DrawItem::Sprite {
                    center: WorldPos::from_units(Fx::from_int(comet.x), Fx::from_int(comet.y)),
                    half: Vec2Fx::new(Fx::from_int(8), Fx::from_int(8)),
                    sprite: sprites::COMET,
                    frame: 0,
                    flip_x: false,
                    tint: Color::White,
                    layer: 1,
                },
            );
        }

        // Player Star Knight 16x16 OAM sprite.
        let ship_tint = if state.hurt_ticks % 4 >= 2 {
            Color::Red
        } else {
            Color::White
        };
        out.push_in(
            Space::Screen,
            ids.one(),
            false,
            DrawItem::Sprite {
                center: WorldPos::from_units(
                    Fx::from_int(state.ship_x),
                    Fx::from_int(state.ship_y),
                ),
                half: Vec2Fx::new(Fx::from_int(8), Fx::from_int(8)),
                sprite: sprites::KNIGHT,
                frame: 0,
                flip_x: false,
                tint: ship_tint,
                layer: 2,
            },
        );

        // Nova Shield aura spark when active.
        if state.shield_ticks > 0 {
            out.push_in(
                Space::Screen,
                ids.one(),
                false,
                DrawItem::Sprite {
                    center: WorldPos::from_units(
                        Fx::from_int(state.ship_x + 10),
                        Fx::from_int(state.ship_y),
                    ),
                    half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
                    sprite: sprites::SPARK,
                    frame: 0,
                    flip_x: false,
                    tint: Color::Cyan,
                    layer: 3,
                },
            );
        }

        // Plasma bolts (8x8 OAM sprites).
        for bolt in &state.bolts {
            out.push_in(
                Space::Screen,
                ids.one(),
                false,
                DrawItem::Sprite {
                    center: WorldPos::from_units(Fx::from_int(bolt.x), Fx::from_int(bolt.y)),
                    half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
                    sprite: sprites::BOLT,
                    frame: 0,
                    flip_x: false,
                    tint: Color::White,
                    layer: 2,
                },
            );
        }

        // Impact sparks (8x8 OAM sprites).
        for spark in &state.sparks {
            out.push_in(
                Space::Screen,
                ids.one(),
                false,
                DrawItem::Sprite {
                    center: WorldPos::from_units(Fx::from_int(spark.x), Fx::from_int(spark.y)),
                    half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
                    sprite: sprites::SPARK,
                    frame: 0,
                    flip_x: false,
                    tint: Color::Yellow,
                    layer: 3,
                },
            );
        }

        // BG3 2bpp high-priority HUD text.
        let mut hud_left = String::with_capacity(16);
        hud_left.push_str("SCORE ");
        push_number(&mut hud_left, state.score, 5);
        let mut hud_right = String::with_capacity(20);
        hud_right.push('W');
        push_number(&mut hud_right, state.wave, 1);
        hud_right.push_str(" HP");
        push_number(&mut hud_right, state.lives, 1);
        out.push_in(
            Space::Screen,
            ids.one(),
            false,
            DrawItem::Text {
                pos: WorldPos::from_units(Fx::from_int(8), Fx::from_int(8)),
                text: hud_left,
                font: FontId::DEFAULT,
                px: 8,
                color: Color::White,
                align: Align::Left,
                max_width: None,
                layer: 10,
            },
        );
        out.push_in(
            Space::Screen,
            ids.one(),
            false,
            DrawItem::Text {
                pos: WorldPos::from_units(Fx::from_int(248), Fx::from_int(8)),
                text: hud_right,
                font: FontId::DEFAULT,
                px: 8,
                color: Color::Yellow,
                align: Align::Right,
                max_width: None,
                layer: 10,
            },
        );
    }
}

/// Whether two positions are at most 12 pixels apart. All are near the screen, so 16 bits are enough to tell, and a
/// Super NES needs one subtraction for that.
fn near(a: i32, b: i32) -> bool {
    (a - b + 12) as u16 <= 24
}

/// Adds `number` with at least `digits` digits. `format!` does this too, but it and a division need many times as long
/// on a CPU of 3.58 MHz that has no instruction for either, which is a lot for something that each picture shows.
fn push_number(text: &mut String, number: u32, digits: usize) {
    const TENS: [u32; 10] = [
        1,
        10,
        100,
        1_000,
        10_000,
        100_000,
        1_000_000,
        10_000_000,
        100_000_000,
        1_000_000_000,
    ];
    let mut count = digits.clamp(1, TENS.len());
    while count < TENS.len() && number >= TENS[count] {
        count += 1;
    }
    let mut rest = number;
    for ten in TENS[..count].iter().rev() {
        let mut digit = b'0';
        while rest >= *ten {
            rest -= ten;
            digit += 1;
        }
        text.push(char::from(digit));
    }
}

impl SaveGame for StarKnight {
    const SLOTS: &'static [&'static str] = &["quicksave"];
}

/// Configured SPC700 BRR synthesizer sound bank for Star Knight.
pub fn sounds() -> SoundTable {
    SoundTable::new()
        .with_patch(
            "laser",
            SpcPatch {
                wave: SpcWave::Square,
                pitch: 84,
                volume: 112,
                voice: 0,
            },
        )
        .with_patch(
            "hit",
            SpcPatch {
                wave: SpcWave::Noise,
                pitch: 44,
                volume: 120,
                voice: 1,
            },
        )
        .with_patch(
            "shield",
            SpcPatch {
                wave: SpcWave::Triangle,
                pitch: 64,
                volume: 108,
                voice: 2,
            },
        )
        .with_patch(
            "wave",
            SpcPatch {
                wave: SpcWave::Saw,
                pitch: 96,
                volume: 116,
                voice: 3,
            },
        )
        .with_patch(
            "hurt",
            SpcPatch {
                wave: SpcWave::Noise,
                pitch: 24,
                volume: 124,
                voice: 1,
            },
        )
}

/// Constructs a hardware-ready Super NES [`Runner`] for Star Knight.
pub fn runner(seed: u32) -> Result<Runner<StarKnight>, StartError> {
    Ok(Runner::new(Config::default(), seed)?
        .with_saves()
        .with_sounds(sounds()))
}
