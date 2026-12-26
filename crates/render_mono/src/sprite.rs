//! Drawing images: any part of one, at any size, mirrored, tinted and flashed.

use crate::canvas::{Canvas, inside, put};
use crate::image::Image;
use crate::ink::{FULL, NONE, Tones, luma};
use game::{BlendMode, Rgba};

/// How the brightness and the alpha of an image change on the way.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shade {
    light: u32,
    alpha: u32,
    flash: Rgba,
}

impl Shade {
    /// A tint multiplies the image's brightness by its own, then a flash moves it towards the flash's.
    pub fn new(tint: Rgba, flash: Option<Rgba>) -> Shade {
        Shade {
            light: u32::from(luma(tint)),
            alpha: u32::from(tint.a),
            flash: flash.unwrap_or(Rgba::new(0, 0, 0, 0)),
        }
    }

    pub fn of(&self, [light, alpha]: [u8; 2]) -> [u8; 2] {
        let part = |v: u32, of: u32| (v * of + 127) / 255;
        let (light, to) = (part(u32::from(light), self.light), u32::from(self.flash.a));
        let light = part(light, 255 - to) + part(u32::from(luma(self.flash)), to);
        [
            light.min(255) as u8,
            part(u32::from(alpha), self.alpha) as u8,
        ]
    }

    /// Whether solid black and solid white become white, when both stay solid.
    fn solid(&self) -> Option<[bool; 2]> {
        let all = [0, 255].map(|light| self.of([light, 255]));
        let pure = |[light, alpha]: [u8; 2]| (light <= NONE || light >= FULL) && alpha >= FULL;
        all.into_iter()
            .all(pure)
            .then(|| all.map(|[light, _]| light >= FULL))
    }
}

/// An image to draw: the part `from` of it, as left, top, width and height, and how.
pub(crate) struct Stamp<'a> {
    pub image: &'a Image,
    pub from: [i32; 4],
    pub flip_x: bool,
    pub shade: Shade,
    pub blend: BlendMode,
}

impl Canvas {
    /// Draws one row of an image without greys at its own width, 32 pixels at a time. `black` and `white` say whether
    /// those come out white.
    fn bits(
        &mut self,
        row: i32,
        [left, right]: [i32; 2],
        stamp: &Stamp,
        [x, y]: [i32; 2],
        [black, white]: [bool; 2],
    ) {
        let Some([x0, x1]) = self.run(left, right) else {
            return;
        };
        let line = self.frame.row_mut(row);
        for word in x0 / 32..=(x1 - 1) / 32 {
            let first = word * 32;
            let bits = if stamp.flip_x {
                let bits = stamp.image.bits(x + right - first - 32, y);
                bits.map(|b| b.map(u32::reverse_bits))
            } else {
                stamp.image.bits(x + first - left, y)
            };
            let [shows, light] = bits.unwrap_or([0; 2]);
            let all = |on: bool| if on { u32::MAX } else { 0 };
            let light = light & all(white) | !light & all(black);
            put(
                line,
                word as usize,
                shows & inside(word, x0, x1),
                light,
                stamp.blend,
            );
        }
    }

    /// Stretches a stamp over the box `to`, whose top left pixel its pattern starts at, taking the nearest pixels.
    pub fn stamp(&mut self, tones: &Tones, stamp: &Stamp, to: [i32; 4]) {
        let [left, top, right, bottom] = to;
        let ([w, h], [x, y, from_w, from_h]) = ([right - left, bottom - top], stamp.from);
        if w <= 0 || h <= 0 || from_w <= 0 || from_h <= 0 {
            return;
        }
        // The middle of pixel `i` of `count`, as a pixel of `size`.
        let near = |i: i32, count: i32, size: i32| {
            ((i64::from(i) * 2 + 1) * i64::from(size) / (i64::from(count) * 2)) as i32
        };
        let solid = stamp.shade.solid().filter(|_| w == from_w);
        for row in self.rows(top, bottom) {
            let from_y = y + near(row - top, h, from_h);
            if let (Some(solid), Some(_)) = (solid, stamp.image.bits(0, from_y)) {
                self.bits(row, [left, right], stamp, [x, from_y], solid);
                continue;
            }
            self.dots(row, left, right, stamp.blend, |at| {
                let i = if stamp.flip_x {
                    right - 1 - at
                } else {
                    at - left
                };
                let from_x = if w == from_w { i } else { near(i, w, from_w) };
                let [light, alpha] = stamp.shade.of(stamp.image.at(x + from_x, from_y));
                let place = (at - left, row - top);
                let white = tones.white(light, place.0, place.1);
                tones.covers(alpha, place.0, place.1).then_some(white)
            });
        }
    }
}
