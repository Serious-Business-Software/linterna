//! Small complete games built only on `linterna`. Each module is one game; `src/bin` plays it in a window
//! (`cargo run -p samples --bin dodge`) and `tests/` drives it headlessly through a `Session`, which is how
//! a Linterna game is tested: same config, seed and inputs, same hash.

#![forbid(unsafe_code)]

pub mod arena_3d;
pub mod burrow;
pub mod dig;
pub mod dodge;
#[cfg(feature = "d3")]
pub mod eel;
pub mod garden;
pub mod gatehouse;
pub mod models;
pub mod phone;
pub mod platformer;
pub mod portrait;
pub mod ragdoll_demo;
pub mod skel_demo;
pub mod skeletons;
pub mod slime;
pub mod sprites;
pub mod tactics;
pub mod tactics_25d;
pub mod tag;
pub mod video_demo;
pub mod videos;

use linterna::game::SpriteId;
use linterna::prelude::*;

/// Plays the phone sample. A package makes one phone app, and `cargo xtask ios samples` and `cargo xtask android
/// samples` put this one on a phone.
#[cfg(feature = "window")]
pub fn play() -> anyhow::Result<()> {
    linterna::play::<phone::Phone>(phone::PhoneConfig::default()).run()
}

/// Frame `frame` of `sprite`, one unit square per 16 pixels when `half` is half a unit.
pub(crate) fn sprite(
    center: WorldPos,
    half: Vec2Fx,
    sprite: SpriteId,
    frame: u16,
    flip_x: bool,
    layer: i8,
) -> DrawItem {
    DrawItem::Sprite {
        center,
        half,
        sprite,
        frame,
        flip_x,
        tint: Color::White,
        layer,
    }
}
