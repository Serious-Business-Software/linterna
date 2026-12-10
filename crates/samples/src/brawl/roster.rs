//! Who fights and where: the four brawlers and their animations, the two stages, the HUD's pieces and the hit
//! effects. Every animation is a tag of an Aseprite file, imported by `cargo xtask assets` with the artist's frame
//! timing.

use crate::sprites;
use linterna::game::{Clip, SpriteId};
use linterna::prelude::*;
use serde::Serialize;

/// The tick rate every clip is built for.
pub const TICK_RATE: u32 = 60;

/// One of the four brawlers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Brawler {
    #[default]
    Rook,
    Pip,
    Ember,
    Clank,
}

/// An animation every brawler has, one tag each in its Aseprite file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Anim {
    Idle,
    Walk,
    Jab,
    Heavy,
    Hit,
    Ko,
    Win,
    Intro,
}

/// How a brawler moves and hits. Speeds are art pixels per tick; tempos are percents of the drawn timing, so 120
/// plays a move a fifth slower than the artist drew it.
#[derive(Clone, Copy, Debug)]
pub struct Stats {
    /// Walking speed along the floor, and up or down it.
    pub walk: Fx,
    pub step: Fx,
    pub jab_damage: u32,
    pub heavy_damage: u32,
    pub jab_tempo: u32,
    pub heavy_tempo: u32,
    /// Percent of the usual knockback this brawler takes: heavy brawlers are pushed less.
    pub knock_taken: u32,
    /// How far in front of the body the fist reaches at full extension.
    pub reach: Fx,
    /// How far the heavy punch carries the body forward.
    pub lunge: Fx,
    /// Walks in stiff stop-and-go steps.
    pub clockwork: bool,
}

const fn fx(n: i32, d: i32) -> Fx {
    Fx::ratio(n, d)
}

impl Brawler {
    /// All four, in select-screen order.
    pub const ALL: [Brawler; 4] = [Brawler::Rook, Brawler::Pip, Brawler::Ember, Brawler::Clank];

    /// The id used in file and sound names.
    pub fn id(self) -> &'static str {
        ["rook", "pip", "ember", "clank"][self as usize]
    }

    /// The name on screen.
    pub fn name(self) -> &'static str {
        ["ROOK", "PIP", "EMBER", "CLANK"][self as usize]
    }

    /// How this brawler moves and hits.
    pub fn stats(self) -> Stats {
        match self {
            Brawler::Rook => Stats {
                walk: fx(4, 5),
                step: fx(11, 20),
                jab_damage: 8,
                heavy_damage: 20,
                jab_tempo: 115,
                heavy_tempo: 125,
                knock_taken: 70,
                reach: Fx::from_int(31),
                lunge: Fx::from_int(6),
                clockwork: false,
            },
            Brawler::Pip => Stats {
                walk: fx(8, 5),
                step: fx(21, 20),
                jab_damage: 4,
                heavy_damage: 11,
                jab_tempo: 80,
                heavy_tempo: 85,
                knock_taken: 135,
                reach: Fx::from_int(27),
                lunge: Fx::from_int(12),
                clockwork: false,
            },
            Brawler::Ember => Stats {
                walk: fx(6, 5),
                step: fx(4, 5),
                jab_damage: 6,
                heavy_damage: 14,
                jab_tempo: 95,
                heavy_tempo: 100,
                knock_taken: 100,
                reach: Fx::from_int(28),
                lunge: Fx::from_int(9),
                clockwork: false,
            },
            Brawler::Clank => Stats {
                walk: Fx::ONE,
                step: fx(7, 10),
                jab_damage: 6,
                heavy_damage: 16,
                jab_tempo: 75,
                heavy_tempo: 140,
                knock_taken: 90,
                reach: Fx::from_int(30),
                lunge: Fx::from_int(4),
                clockwork: true,
            },
        }
    }

    /// The brawler's sprite: every frame of its Aseprite file.
    pub fn sprite(self) -> SpriteId {
        [sprites::ROOK, sprites::PIP, sprites::EMBER, sprites::CLANK][self as usize]
    }

    /// One line about who they are, for the select screen.
    pub fn tagline(self) -> &'static str {
        [
            "Retired harbour crane operator. Gentle giant, heavy hands.",
            "Rooftop bicycle courier. Small, cheeky and very quick.",
            "Night market boxing champion. Balanced and sharp.",
            "Wind-up tin butler that learned to box. Odd rhythm.",
        ][self as usize]
    }

    /// Power, speed and reach out of five, for the select screen.
    pub fn ratings(self) -> [u8; 3] {
        [[5, 1, 4], [1, 5, 2], [3, 3, 3], [4, 2, 4]][self as usize]
    }

    /// The 48 by 48 portrait for the select screen.
    pub fn portrait(self) -> SpriteId {
        [
            sprites::PORTRAIT_ROOK,
            sprites::PORTRAIT_PIP,
            sprites::PORTRAIT_EMBER,
            sprites::PORTRAIT_CLANK,
        ][self as usize]
    }

    /// The animation as the artist timed it, at [`TICK_RATE`].
    pub fn clip(self, anim: Anim) -> Clip {
        use sprites::*;
        let clips: [fn(u32) -> Clip; 8] = match self {
            Brawler::Rook => [
                clip_rook_idle,
                clip_rook_walk,
                clip_rook_jab,
                clip_rook_heavy,
                clip_rook_hit,
                clip_rook_ko,
                clip_rook_win,
                clip_rook_intro,
            ],
            Brawler::Pip => [
                clip_pip_idle,
                clip_pip_walk,
                clip_pip_jab,
                clip_pip_heavy,
                clip_pip_hit,
                clip_pip_ko,
                clip_pip_win,
                clip_pip_intro,
            ],
            Brawler::Ember => [
                clip_ember_idle,
                clip_ember_walk,
                clip_ember_jab,
                clip_ember_heavy,
                clip_ember_hit,
                clip_ember_ko,
                clip_ember_win,
                clip_ember_intro,
            ],
            Brawler::Clank => [
                clip_clank_idle,
                clip_clank_walk,
                clip_clank_jab,
                clip_clank_heavy,
                clip_clank_hit,
                clip_clank_ko,
                clip_clank_win,
                clip_clank_intro,
            ],
        };
        clips[anim as usize](TICK_RATE)
    }

    /// Each frame's ticks for `anim` played at `tempo` percent of the drawn timing (at least one tick a frame).
    pub fn frame_ticks(self, anim: Anim, tempo: u32) -> Vec<u32> {
        let clip = self.clip(anim);
        let ticks = clip
            .frames()
            .iter()
            .map(|f| (f.ticks * tempo).div_ceil(100).max(1));
        ticks.collect()
    }
}

/// One of the two stages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum Stage {
    #[default]
    Market,
    Harbor,
}

impl Stage {
    pub const ALL: [Stage; 2] = [Stage::Market, Stage::Harbor];

    pub fn name(self) -> &'static str {
        ["ROOFTOP MARKET", "THE HARBOUR"][self as usize]
    }

    /// The far, middle and floor layers. The middle one is the stage's ambient loop.
    pub fn layers(self) -> [SpriteId; 3] {
        match self {
            Stage::Market => [
                sprites::MARKET_BACK,
                sprites::MARKET_MID,
                sprites::MARKET_FLOOR,
            ],
            Stage::Harbor => [
                sprites::HARBOR_BACK,
                sprites::HARBOR_MID,
                sprites::HARBOR_FLOOR,
            ],
        }
    }

    /// The middle layer's ambient loop, as the artist timed it.
    pub fn ambient(self) -> Clip {
        match self {
            Stage::Market => sprites::clip_market_mid_ambient(TICK_RATE),
            Stage::Harbor => sprites::clip_harbor_mid_ambient(TICK_RATE),
        }
    }
}

/// A rectangle in `hud.png`, from the artist's slices in `hud.json`: `[x, y, w, h]`.
pub type Slice = [u16; 4];

/// The HUD's slices.
pub mod hud {
    use super::Slice;
    pub const HEALTH_LEFT: Slice = [4, 5, 116, 20];
    pub const HEALTH_RIGHT: Slice = [168, 5, 116, 20];
    pub const FILL_LEFT: Slice = [17, 11, 85, 6];
    pub const FILL_RIGHT: Slice = [186, 11, 85, 6];
    pub const PIP_LEFT_WON: Slice = [12, 29, 9, 9];
    pub const PIP_LEFT_EMPTY: Slice = [24, 29, 9, 9];
    pub const PIP_RIGHT_WON: Slice = [267, 29, 9, 9];
    pub const PIP_RIGHT_EMPTY: Slice = [255, 29, 9, 9];
    pub const VS: Slice = [125, 2, 39, 38];
}

/// A hit spark and a dust puff, as the artist timed them.
pub fn spark() -> Clip {
    sprites::clip_fx_spark_spark(TICK_RATE)
}

pub fn dust() -> Clip {
    sprites::clip_fx_dust_dust(TICK_RATE)
}
