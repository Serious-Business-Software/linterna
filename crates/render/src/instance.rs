//! The 16-byte sprite instance the GPU reads, one per drawn entity.

use bytemuck::{Pod, Zeroable};

/// Position relative to the camera centre in world units, plus four packed bytes and a reserved word.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug, PartialEq)]
pub struct SpriteInstance {
    pub pos: [f32; 2],
    /// `sprite | frame << 8 | tint << 16 | scale_q4 << 24`.
    pub packed: u32,
    /// 0, or the half size in Q4 units as `half_x | half_y << 16` (the shader then ignores `scale_q4`).
    pub extra: u32,
}

impl SpriteInstance {
    pub fn new(pos: [f32; 2], sprite: u8, frame: u8, tint: u8, scale_q4: u8) -> SpriteInstance {
        SpriteInstance {
            pos,
            packed: u32::from(sprite)
                | u32::from(frame) << 8
                | u32::from(tint) << 16
                | u32::from(scale_q4) << 24,
            extra: 0,
        }
    }

    /// A sprite (frame 0) with its own half size per axis, in 1/16 world units. `tint` n picks palette entry n.
    pub fn with_half(pos: [f32; 2], sprite: u8, tint: u8, half_q4: [u16; 2]) -> SpriteInstance {
        SpriteInstance {
            extra: u32::from(half_q4[0]) | u32::from(half_q4[1]) << 16,
            ..SpriteInstance::new(pos, sprite, 0, tint, 0)
        }
    }

    pub fn sprite(&self) -> u8 {
        self.packed as u8
    }

    pub fn frame(&self) -> u8 {
        (self.packed >> 8) as u8
    }

    pub fn tint(&self) -> u8 {
        (self.packed >> 16) as u8
    }

    /// Scale in Q4 fixed point (16 is 1.0).
    pub fn scale_q4(&self) -> u8 {
        (self.packed >> 24) as u8
    }
}
