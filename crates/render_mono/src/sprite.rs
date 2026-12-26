//! Drawing images: any part of one, at any size, mirrored, turned, bent, tinted and flashed.

use crate::canvas::Canvas;
use crate::image::Image;
use crate::ink::{Ink, Tones, luma};
use crate::place::FINE;
use crate::plane::{Stretch, near};
use crate::shape::{Point, rows_of, run_at};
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
}

/// An image to draw: the part `from` of it, as left, top, width and height, and how.
pub(crate) struct Stamp<'a> {
    pub image: &'a Image,
    pub from: [i32; 4],
    /// Mirrored left to right, and top to bottom.
    pub flip: [bool; 2],
    pub shade: Shade,
    pub blend: BlendMode,
}

impl Canvas {
    /// Stretches a stamp over the box `to`, whose top left pixel its pattern starts at, taking the nearest pixels.
    pub fn stamp(&mut self, tones: &Tones, stamp: &Stamp, to: [i32; 4]) {
        let [left, top, right, bottom] = to;
        let ([w, h], [x, y, from_w, from_h]) = ([right - left, bottom - top], stamp.from);
        if w <= 0 || h <= 0 || from_w <= 0 || from_h <= 0 {
            return;
        }
        let mut how = Stretch {
            from: [x, from_w],
            to: [left, right],
            flip: stamp.flip[0],
        };
        // A pattern starts at the box's top left pixel.
        let ink = |light| {
            Ink::of(
                tones,
                stamp.shade.of([light, 255]),
                stamp.blend,
                [left, top],
            )
        };
        let inks = [0, 255].map(ink);
        for row in self.rows(top, bottom) {
            let line = if stamp.flip[1] {
                bottom - 1 - row
            } else {
                row - top
            };
            let from_y = y + near(line, h, from_h);
            if let Some((bits, first)) = stamp.image.bits(from_y) {
                how.from[0] = first + x;
                self.bits(row, bits, &how, &inks);
                continue;
            }
            self.dots(row, left, right, stamp.blend, |at| {
                let i = if stamp.flip[0] {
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

    /// Fills the convex shape `points` with an image laid over it so that the place `uv[i]` of the image, in 65536ths
    /// of a pixel, is at `at[i]`. The pattern starts at the pixel `anchor`.
    pub fn cover(
        &mut self,
        tones: &Tones,
        stamp: &Stamp,
        points: &[Point],
        (at, uv): ([Point; 3], [[i64; 2]; 3]),
        anchor: [i32; 2],
    ) {
        let away = |i: usize, k: usize| i64::from(at[i][k]) - i64::from(at[0][k]);
        let ([ax, ay], [bx, by]) = ([away(1, 0), away(1, 1)], [away(2, 0), away(2, 1)]);
        let area = ax * by - bx * ay;
        if area == 0 {
            return;
        }
        // How far each axis of the image goes in a pixel to the right, and in one down.
        let step = |k: usize| {
            let (a, b) = (uv[1][k] - uv[0][k], uv[2][k] - uv[0][k]);
            [a * by - b * ay, b * ax - a * bx].map(|v| {
                let most = 1 << 31;
                (v * i64::from(FINE) / area).clamp(-most, most)
            })
        };
        let steps = [step(0), step(1)];
        let [top, bottom] = rows_of(points);
        for y in self.rows(top, bottom) {
            let [x0, x1] = run_at(points, y);
            let from = |axis: usize, pixel: i32| {
                i64::from(pixel) * i64::from(FINE) + i64::from(FINE / 2) - i64::from(at[0][axis])
            };
            let starts = [0, 1].map(|k| {
                let [across, down] = steps[k];
                uv[0][k] + (across * from(0, 0) + down * from(1, y)).div_euclid(i64::from(FINE))
            });
            self.dots(y, x0, x1, stamp.blend, |x| {
                let [u, v] = [0, 1].map(|k| {
                    let place = (starts[k] + steps[k][0] * i64::from(x)) >> 16;
                    place.clamp(0, i64::from(stamp.image.size[k]) - 1) as i32
                });
                let [light, alpha] = stamp.shade.of(stamp.image.at(u, v));
                let (x, y) = (x - anchor[0], y - anchor[1]);
                tones.covers(alpha, x, y).then(|| tones.white(light, x, y))
            });
        }
    }
}
