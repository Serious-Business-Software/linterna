//! Pixel-art sprites of Star Knight, in `atlas.png` with 64x16 RGBA pixels:
//! - `(0, 0, 16, 16)`: `KNIGHT` (player starfighter: obsidian rim, cerulean wings, white canopy, gold cannons, flame jet)
//! - `(16, 0, 16, 16)`: `COMET` (incoming meteor: dark crust, terracotta rock, amber glow, white-hot core)
//! - `(32, 0, 8, 8)`: `BOLT` (star plasma bolt: cyan outer halo, white core)
//! - `(40, 0, 8, 8)`: `SPARK` (impact star crystal: gold diamond, white center)
//!
//! The file is compressed, because a Super NES keeps it in work RAM.

use snes::game::{Atlas, AtlasRect, AtlasSprite, SpriteId};

/// The PNG file of the sprites.
pub const ATLAS_PNG: &[u8] = include_bytes!("atlas.png");

/// Packed sprite atlas shared by desktop `linterna` and Super NES S-PPU Mode 1.
pub static ATLAS: Atlas = Atlas {
    pages: &[ATLAS_PNG],
    rects: &[
        AtlasRect::new(0, 0, 0, 16, 16),
        AtlasRect::new(0, 16, 0, 16, 16),
        AtlasRect::new(0, 32, 0, 8, 8),
        AtlasRect::new(0, 40, 0, 8, 8),
    ],
    sprites: &[
        AtlasSprite::new("knight", 0, 1),
        AtlasSprite::new("comet", 1, 1),
        AtlasSprite::new("bolt", 2, 1),
        AtlasSprite::new("spark", 3, 1),
    ],
};

pub const KNIGHT: SpriteId = SpriteId::new(&ATLAS, 0);
pub const COMET: SpriteId = SpriteId::new(&ATLAS, 1);
pub const BOLT: SpriteId = SpriteId::new(&ATLAS, 2);
pub const SPARK: SpriteId = SpriteId::new(&ATLAS, 3);
