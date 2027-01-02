//! Turns what a game draws into the memories of the PPU.

use crate::bg::{Fill, Fills, Texts};
use crate::obj::{Art, Look, Sprites, packed};
use crate::ppu::{PpuFrame, SCREEN_HEIGHT, SCREEN_WIDTH, rgb_to_bgr555};
use alloc::format;
use alloc::vec::Vec;
use fixed::{Fx, Vec2Fx, WorldPos};
use game::text::Align;
use game::{Color, DrawItem, DrawList, FillShape, Rgba, Space, SpriteId, View};

/// Draws [`DrawList`]s into a [`PpuFrame`], and keeps what the next one can use again.
pub struct Projector {
    /// Pixels of the screen for each unit of a screen position, across and down.
    screen: [Scale; 2],
    frame: PpuFrame,
    /// The space and layer of each item of the last picture, and the items in the order of those.
    keys: Vec<u16>,
    order: Vec<u16>,
    sprites: Sprites,
    /// What each item was in the last picture if it was a simple sprite.
    known: Vec<Option<Known>>,
    fills: Fills,
    texts: Texts,
}

/// A sprite that was shown at its own size, with the number of its image. The next picture most often has it again
/// somewhere else, which needs much less work than a new one.
struct Known {
    sprite: SpriteId,
    frame: u16,
    flip_x: bool,
    tint: Color,
    half: Vec2Fx,
    image: usize,
}

/// A number of pixels for a length, as a fraction. Most games draw 1 to 1.
#[derive(Clone, Copy)]
struct Scale {
    pixels: i64,
    units: i64,
    same: bool,
}

impl Scale {
    fn new(pixels: u16, raw: i32) -> Scale {
        let (pixels, units) = (i64::from(pixels), i64::from(raw.max(1)));
        Scale {
            pixels,
            units,
            same: pixels << 16 == units,
        }
    }

    /// The pixel nearest to `raw`, a length in the bits of an [`Fx`].
    fn of(self, raw: i32) -> i32 {
        if self.same {
            return nearest_pixel(raw);
        }
        (i64::from(raw) * self.pixels + self.units / 2).div_euclid(self.units) as i32
    }
}

/// How positions in one space become pixels: the scale, the position in the middle of the screen, and its pixel.
struct Map {
    scale: [Scale; 2],
    origin: WorldPos,
    middle: [i32; 2],
    /// Whether Y grows upward.
    up: bool,
    /// Whether a position less than a chunk from the origin is a pixel, as in most screen space.
    plain: bool,
}

/// The pixel nearest to `raw`, a number of pixels in the bits of an [`Fx`].
fn nearest_pixel(raw: i32) -> i32 {
    raw.wrapping_add(0x8000) >> 16
}

impl Map {
    fn delta(&self, pos: &WorldPos) -> [i32; 2] {
        let (to, from) = (pos.local, self.origin.local);
        let d = if pos.chunk == self.origin.chunk {
            Vec2Fx::new(to[0].sub(from[0]), to[1].sub(from[1]))
        } else {
            self.origin.delta_to(*pos)
        };
        [d.x.raw(), if self.up { d.y.neg().raw() } else { d.y.raw() }]
    }

    fn pixel(&self, i: usize, raw: i32) -> i32 {
        self.middle[i] + self.scale[i].of(raw)
    }

    fn point(&self, pos: &WorldPos) -> [i32; 2] {
        let [x, y] = self.delta(pos);
        [self.pixel(0, x), self.pixel(1, y)]
    }

    /// Left, top, right and bottom of what is `half` as large around `center`.
    fn area(&self, center: &WorldPos, half: Vec2Fx) -> [i32; 4] {
        if self.plain && center.chunk == [0, 0] {
            let ([x, y], [w, h]) = (center.local.map(Fx::raw), [half.x.raw(), half.y.raw()]);
            return [
                x.wrapping_sub(w),
                y.wrapping_sub(h),
                x.wrapping_add(w),
                y.wrapping_add(h),
            ]
            .map(nearest_pixel);
        }
        let [x, y] = self.delta(center);
        let (w, h) = (half.x.raw(), half.y.raw());
        [
            self.pixel(0, x.wrapping_sub(w)),
            self.pixel(1, y.wrapping_sub(h)),
            self.pixel(0, x.wrapping_add(w)),
            self.pixel(1, y.wrapping_add(h)),
        ]
    }

    /// The top left corner of an image and its size, which does not depend on where the image is.
    fn image(&self, center: &WorldPos, half: Vec2Fx) -> ([i32; 2], [i32; 2]) {
        if self.plain && center.chunk == [0, 0] {
            let ([x, y], [w, h]) = (center.local.map(Fx::raw), [half.x.raw(), half.y.raw()]);
            return (
                [x.wrapping_sub(w), y.wrapping_sub(h)].map(nearest_pixel),
                [w.saturating_mul(2), h.saturating_mul(2)].map(nearest_pixel),
            );
        }
        let [x, y] = self.delta(center);
        let (w, h) = (half.x.raw(), half.y.raw());
        let corner = [
            self.pixel(0, x.wrapping_sub(w)),
            self.pixel(1, y.wrapping_sub(h)),
        ];
        let size = [w.saturating_mul(2), h.saturating_mul(2)];
        (
            corner,
            [self.scale[0].of(size[0]), self.scale[1].of(size[1])],
        )
    }
}
