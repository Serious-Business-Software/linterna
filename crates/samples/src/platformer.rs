//! Platformer: run and jump across a small level, collect the coins, and respawn after a fall. The physics
//! is plain fixed-point AABB movement, moved one axis at a time and pushed out of solid boxes, so every
//! landing height is exact.

use crate::sprites::{COIN, DIRT, GRASS, HERO};
use linterna::game::serde_fx;
use linterna::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PlatformerConfig {
    /// Speeds and accelerations per tick as raw Q16.16 (`65536` is one unit).
    #[serde(with = "serde_fx")]
    #[schemars(with = "i32")]
    pub gravity: Fx,
    #[serde(with = "serde_fx")]
    #[schemars(with = "i32")]
    pub jump_speed: Fx,
    #[serde(with = "serde_fx")]
    #[schemars(with = "i32")]
    pub run_speed: Fx,
    #[serde(with = "serde_fx")]
    #[schemars(with = "i32")]
    pub max_fall: Fx,
    /// Where the player starts and respawns, in whole units.
    pub start: [i32; 2],
}

impl Default for PlatformerConfig {
    fn default() -> Self {
        PlatformerConfig {
            gravity: Fx(Fx::ONE.raw() / 50),
            jump_speed: Fx(Fx::ONE.raw() * 42 / 100),
            run_speed: Fx(Fx::ONE.raw() * 12 / 100),
            max_fall: Fx(Fx::ONE.raw() / 2),
            start: [-10, 1],
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct PlatformerState {
    pub config: PlatformerConfig,
    #[serde(with = "serde_fx::vec2")]
    pub pos: Vec2Fx,
    #[serde(with = "serde_fx::vec2")]
    pub vel: Vec2Fx,
    pub on_ground: bool,
    /// One bit per entry of [`COINS`].
    pub coins: u32,
    pub falls: u32,
    /// Ticks since the start, for animation.
    pub ticks: u32,
    pub facing_left: bool,
}

/// Solid boxes as `[left, bottom, right, top]` in whole units.
pub const SOLIDS: [[i32; 4]; 5] = [
    [-13, -1, -12, 10],
    [-12, -1, 4, 0],
    [6, -1, 12, 0],
    [-4, 3, 0, 4],
    [2, 6, 6, 7],
];
/// Coin centres in whole units.
pub const COINS: [[i32; 2]; 3] = [[-2, 5], [4, 8], [9, 1]];
/// The player's half width and half height.
pub const HALF: Vec2Fx = Vec2Fx::new(Fx(Fx::ONE.raw() * 2 / 5), Fx(Fx::ONE.raw() / 2));
const FALL_LIMIT: Fx = Fx::from_int(-15);
const COIN_SQ: u64 = (Fx::ONE.raw() as u64 * 7 / 10).pow(2);

fn units(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn overlaps(pos: Vec2Fx, solid: &[i32; 4]) -> bool {
    let [l, b, r, t] = solid.map(Fx::from_int);
    pos.x - HALF.x < r && pos.x + HALF.x > l && pos.y - HALF.y < t && pos.y + HALF.y > b
}

fn world(v: Vec2Fx) -> WorldPos {
    WorldPos::from_units(Fx::ZERO, Fx::ZERO) + v
}

/// Where the player starts, once `config` is known to be one the level can be played with.
fn check(config: &PlatformerConfig) -> Result<Vec2Fx, ConfigError> {
    let refuse = |field: &str, problem: &str| {
        let (field, problem) = (field.into(), problem.into());
        Err(ConfigError::Invalid { field, problem })
    };
    for (field, value) in [
        ("gravity", config.gravity),
        ("jump_speed", config.jump_speed),
        ("run_speed", config.run_speed),
        ("max_fall", config.max_fall),
    ] {
        if value <= Fx::ZERO {
            return refuse(field, "must be more than 0");
        }
    }
    let start = units(config.start[0], config.start[1]);
    if SOLIDS.iter().any(|s| overlaps(start, s)) {
        return refuse("start", "the start position is inside a solid box");
    }
    Ok(start)
}

/// The platformer in a window. A debug build plays with the values in `platformer.json`, beside this crate's
/// `Cargo.toml`, and F7 opens the tools in `tools/`, whose Done writes that file. An optimized build has neither.
#[cfg(feature = "window")]
pub fn play() -> linterna::Play<Platformer> {
    let play = linterna::play::<Platformer>(PlatformerConfig::default()).seed(1);
    if !cfg!(debug_assertions) {
        return play;
    }
    play.config_file(concat!(env!("CARGO_MANIFEST_DIR"), "/platformer.json"))
        .tools(env!("CARGO_MANIFEST_DIR"))
}

pub struct Platformer;

impl Game for Platformer {
    type Config = PlatformerConfig;
    type State = PlatformerState;
    const NAME: &'static str = "platformer";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const TICK_RATE: u32 = 60;

    fn init(config: &PlatformerConfig, _seed: u32) -> Result<PlatformerState, ConfigError> {
        let start = check(config)?;
        Ok(PlatformerState {
            config: config.clone(),
            pos: start,
            vel: Vec2Fx::ZERO,
            on_ground: false,
            coins: 0,
            falls: 0,
            ticks: 0,
            facing_left: false,
        })
    }

    /// Takes every value, so that the next jump has the new tuning. `start` is where the next fall ends.
    fn retune(state: &mut PlatformerState, config: &PlatformerConfig) -> bool {
        if check(config).is_err() {
            return false;
        }
        state.config = config.clone();
        true
    }

    fn tick(state: &mut PlatformerState, inputs: &Inputs, _ctx: &mut TickCtx) {
        let input = inputs.players[0];
        state.ticks += 1;
        if input.axis[0] != 0 {
            state.facing_left = input.axis[0] < 0;
        }
        let c = &state.config;
        state.vel.x = Fx::from_int(i32::from(input.axis[0])) * c.run_speed;
        if state.on_ground && input.buttons & buttons::ACTION != 0 {
            state.vel.y = c.jump_speed;
        }
        state.vel.y = (state.vel.y - c.gravity).max(-c.max_fall);

        state.pos.x += state.vel.x;
        for solid in &SOLIDS {
            if !overlaps(state.pos, solid) {
                continue;
            }
            state.pos.x = if state.vel.x > Fx::ZERO {
                Fx::from_int(solid[0]) - HALF.x
            } else {
                Fx::from_int(solid[2]) + HALF.x
            };
        }
        state.pos.y += state.vel.y;
        state.on_ground = false;
        for solid in &SOLIDS {
            if !overlaps(state.pos, solid) {
                continue;
            }
            if state.vel.y < Fx::ZERO {
                state.pos.y = Fx::from_int(solid[3]) + HALF.y;
                state.on_ground = true;
            } else {
                state.pos.y = Fx::from_int(solid[1]) - HALF.y;
            }
            state.vel.y = Fx::ZERO;
        }

        for (i, coin) in COINS.iter().enumerate() {
            if (state.pos - units(coin[0], coin[1])).length_sq_raw() < COIN_SQ {
                state.coins |= 1 << i;
            }
        }
        if state.pos.y < FALL_LIMIT {
            state.pos = units(c.start[0], c.start[1]);
            state.vel = Vec2Fx::ZERO;
            state.falls += 1;
        }
    }

    fn hash(state: &PlatformerState, h: &mut StateHasher) {
        for v in [state.pos.x, state.pos.y, state.vel.x, state.vel.y] {
            h.write_fx(v);
        }
        h.write_u32(u32::from(state.on_ground));
        h.write_u32(state.coins);
        h.write_u32(state.falls);
        h.write_u32(state.ticks);
        h.write_u32(u32::from(state.facing_left));
    }

    fn draw(state: &PlatformerState, out: &mut DrawList) {
        let tile = Vec2Fx::new(Fx(Fx::ONE.raw() / 2), Fx(Fx::ONE.raw() / 2));
        let mut id = 0;
        for [l, b, r, t] in SOLIDS {
            for y in b..t {
                for x in l..r {
                    let center = world(units(x, y) + tile);
                    let image = if y == t - 1 { GRASS } else { DIRT };
                    out.push(id, true, crate::sprite(center, tile, image, 0, false, 0));
                    id += 1;
                }
            }
        }
        let spin = (state.ticks / 6 % 4) as u16;
        for (i, coin) in COINS.iter().enumerate() {
            if state.coins & (1 << i) == 0 {
                let center = world(units(coin[0], coin[1]));
                out.push(
                    1000 + i as u32,
                    false,
                    crate::sprite(center, tile, COIN, spin, false, 1),
                );
            }
        }
        let frame = if !state.on_ground {
            2
        } else if state.vel.x != Fx::ZERO {
            (state.ticks / 6 % 2) as u16
        } else {
            0
        };
        let hero = crate::sprite(world(state.pos), tile, HERO, frame, state.facing_left, 2);
        out.push(2000, false, hero);
    }

    fn view(state: &PlatformerState) -> View {
        View {
            center: world(Vec2Fx::new(state.pos.x, Fx::from_int(3))),
            half_height: Fx::from_int(9),
        }
    }
}
