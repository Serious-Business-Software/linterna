//! Shapes that are not boxes: ellipses, digits, turned boxes, polygons and strokes.
//!
//! Points are in sixteenths of a pixel. A pixel is in a shape when its centre is, so shapes that share an edge neither
//! gap nor overlap. A pattern drawn twice is the pattern, so pieces of one shape may overlap.

use crate::canvas::Canvas;
use crate::ink::Ink;
use crate::place::{FINE, Place};
use fixed::{Angle, Fx, Vec2Fx, WorldPos, isqrt_u64};
use game::StrokeRing;

/// A point in sixteenths of a pixel.
pub(crate) type Point = [i32; 2];

/// The first pixel whose centre is at or past `at`.
pub(crate) fn first_pixel(at: i32) -> i32 {
    (at + FINE / 2 - 1).div_euclid(FINE)
}

/// The run of pixels on row `y` inside the convex shape `points`, or an empty one.
pub(crate) fn run_at(points: &[Point], y: i32) -> [i32; 2] {
    let middle = y * FINE + FINE / 2;
    let (mut left, mut right) = (i32::MAX, i32::MIN);
    // Start with the closing edge so the inner loop can scan forward
    // without a remainder or a second indexed load per edge.
    let Some(&last) = points.last() else {
        return [0, 0];
    };
    let mut a = last;
    for &b in points {
        // The same edge from either side gives the same pixels.
        let [top, bottom] = if a[1] <= b[1] { [a, b] } else { [b, a] };
        if top[1] <= middle && middle < bottom[1] {
            let run = bottom[0] - top[0];
            let rise = bottom[1] - top[1];
            let x = top[0] + edge_offset(run, middle - top[1], rise);
            (left, right) = (left.min(x), right.max(x));
        }
        a = b;
    }
    if left > right {
        return [0, 0];
    }
    [first_pixel(left), first_pixel(right)]
}

// rise is positive and 0 <= dy < rise. Most screen-space products
// fit in one word. Avoid software 64-bit division on a microcontroller,
// retaining the full product for large off-screen endpoints.
fn edge_offset(run: i32, dy: i32, rise: i32) -> i32 {
    if let Some(product) = run.checked_mul(dy) {
        product.div_euclid(rise)
    } else {
        (i64::from(run) * i64::from(dy)).div_euclid(i64::from(rise)) as i32
    }
}

/// The rows a shape reaches: from the first up to just past the last.
pub(crate) fn rows_of(points: &[Point]) -> [i32; 2] {
    let ys = || points.iter().map(|p| p[1]);
    let (top, bottom) = (ys().min().unwrap_or(0), ys().max().unwrap_or(0));
    [first_pixel(top), first_pixel(bottom)]
}

/// The corners of a box stretched by `scale` and then turned by `angle`: top left, top right, bottom right and bottom
/// left before it was turned.
pub(crate) fn turned(
    place: &Place,
    center: &WorldPos,
    half: Vec2Fx,
    scale: Vec2Fx,
    angle: Angle,
) -> [Point; 4] {
    let (sin, cos) = angle.sin_cos();
    let [w, h] = [half.x.mul(scale.x).abs(), half.y.mul(scale.y).abs()];
    [(-w, h), (w, h), (w, -h), (-w, -h)].map(|(x, up)| {
        let at = [x.mul(cos).sub(up.mul(sin)), x.mul(sin).add(up.mul(cos))];
        place.fine(center, Vec2Fx::new(at[0], place.up(at[1])))
    })
}

// The visible row implies 0 <= row < h. For h <= 255 the radicand
// is at most 255² << 16 and its root at most 65280. With w <= 32767
// the width product fits i32. Preserve the two original truncations.
fn small_inset(w: i32, h: i32, row: i32) -> i32 {
    let off = 2 * row + 1 - h;
    let part = (((h * h - off * off) as u32) << 16).isqrt() as i32;
    ((w * 256 - w * part / h) / 2 + 127) >> 8
}

impl Canvas {
    /// Fills a convex shape.
    pub fn convex(&mut self, points: &[Point], ink: &Ink) {
        let [top, bottom] = rows_of(points);
        for y in self.rows(top, bottom) {
            let [x0, x1] = run_at(points, y);
            self.span(y, x0, x1, ink);
        }
    }

    /// Fills the ellipse inside a box of whole pixels, so it keeps its shape as it moves.
    pub fn ellipse(&mut self, [x0, y0, x1, y1]: [i32; 4], ink: &Ink) {
        let [w, h] = [x1 - x0, y1 - y0].map(|v| v.max(0));
        if w <= 32767 && h <= 255 {
            for y in self.rows(y0, y1) {
                let side = small_inset(w, h, y - y0);
                self.span(y, x0 + side, x1 - side, ink);
            }
            return;
        }
        let [w, h] = [w, h].map(i64::from);
        for y in self.rows(y0, y1) {
            let off = 2 * i64::from(y - y0) + 1 - h;
            // How wide the row is, in 256ths of a pixel.
            let part = i64::from(isqrt_u64(((h * h - off * off) as u64) << 16));
            let side = ((w * 256 - w * part / h) / 2 + 127) >> 8;
            self.span(y, x0 + side as i32, x1 - side as i32, ink);
        }
    }

    /// Draws `value` in the engine's 3 by 5 digits, `height` high and centred on `pos`.
    pub fn number(&mut self, place: &Place, pos: &WorldPos, value: u32, height: Fx, ink: &Ink) {
        let (mut digits, mut count, mut rest) = ([0; 10], 0, value);
        while count == 0 || rest > 0 {
            digits[count] = (rest % 10) as usize;
            (count, rest) = (count + 1, rest / 10);
        }
        // Tenths of the height: a digit is six wide and the next one starts eight on.
        let tenths = |n: i32| i64::from(height.raw()) * i64::from(n) / 10;
        for (i, digit) in digits[..count].iter().rev().enumerate() {
            let left = 8 * i as i32 - 4 * (count as i32 - 1) - 3;
            for (row, bits) in (0..).zip(DIGITS[*digit]) {
                let up = |edge: i32| place.edge(1, pos, place.up_raw(tenths(5 - 2 * edge)));
                let (top, bottom) = (up(row), up(row + 1));
                let edge = |col: i32| place.edge(0, pos, tenths(left + 2 * col));
                for col in (0..3).filter(|col| bits >> (2 - col) & 1 == 1) {
                    self.rect([edge(col), top, edge(col + 1), bottom], ink);
                }
            }
        }
    }

    /// Strokes a line `width` units wide, at least a pixel, along a ring, with bevelled joins.
    pub fn stroke(
        &mut self,
        place: &Place,
        origin: &WorldPos,
        ring: &StrokeRing,
        width: Fx,
        ink: &Ink,
    ) {
        let half = (place.length(width) / 2).max(i64::from(FINE) / 2);
        let count = ring.points.len().max(1);
        let at = |i: usize| ring.points.get(i % count).map(|p| place.fine(origin, *p));
        let last = if ring.closed { count + 1 } else { count };
        let mut before: Option<[i32; 2]> = None;
        // A closed ring goes over its first line again, for the join.
        for i in 1..last + usize::from(ring.closed) {
            let (Some(a), Some(b)) = (at(i - 1), at(i)) else {
                return;
            };
            let [dx, dy] = [0, 1].map(|k| i64::from(b[k]) - i64::from(a[k]));
            let long = i64::from(isqrt_u64((dx * dx + dy * dy) as u64));
            if long == 0 {
                continue;
            }
            let side = [-dy, dx].map(|d| ((2 * d * half + long).div_euclid(2 * long)) as i32);
            let to = |p: Point, side: [i32; 2], k: i32| [p[0] + k * side[0], p[1] + k * side[1]];
            if i < last {
                self.convex(
                    &[
                        to(a, side, 1),
                        to(b, side, 1),
                        to(b, side, -1),
                        to(a, side, -1),
                    ],
                    ink,
                );
            }
            for k in [1, -1] {
                if let Some(from) = before {
                    self.convex(&[a, to(a, from, k), to(a, side, k)], ink);
                }
            }
            before = Some(side);
        }
    }
}

/// The engine's 3 by 5 digits: three bits a row, the left one highest.
const DIGITS: [[u8; 5]; 10] = [
    [7, 5, 5, 5, 7],
    [2, 6, 2, 2, 7],
    [7, 1, 7, 4, 7],
    [7, 1, 7, 1, 7],
    [5, 5, 7, 1, 1],
    [7, 4, 7, 1, 7],
    [7, 4, 7, 5, 7],
    [7, 1, 1, 1, 1],
    [7, 5, 7, 5, 7],
    [7, 5, 7, 1, 7],
];

#[test]
fn edge_offsets_keep_floor_rounding_on_both_paths() {
    for run in [i32::MIN, -500_000, -15, -1, 0, 1, 15, 500_000, i32::MAX] {
        for rise in [1, 3, 65536, i32::MAX] {
            for dy in [0, rise / 2, rise - 1] {
                let expected = (i64::from(run) * i64::from(dy)).div_euclid(i64::from(rise));
                assert_eq!(i64::from(edge_offset(run, dy, rise)), expected);
            }
        }
    }
}

#[test]
fn small_ellipses_match_wide_rows() {
    for h in 1..=255 {
        for y in 0..h {
            let off = 2 * i64::from(y) + 1 - i64::from(h);
            let part = i64::from(isqrt_u64(((i64::from(h).pow(2) - off * off) as u64) << 16));
            for w in [0, 1, 3, 17, 42, 255, 400, 32767] {
                let wide = i64::from(w);
                let expected = ((wide * 256 - wide * part / i64::from(h)) / 2 + 127) >> 8;
                assert_eq!(i64::from(small_inset(w, h, y)), expected);
            }
        }
    }
}

#[test]
fn scanline_extents_ignore_starting_corner() {
    let corners = [[-32, 0], [64, 0], [64, 48], [-32, 48]];
    assert_eq!(run_at(&[], 0), [0, 0]);
    assert_eq!(run_at(&corners[..1], 0), [0, 0]);
    for mut shape in [corners, [corners[3], corners[2], corners[1], corners[0]]] {
        for _ in 0..4 {
            for row in -1..=3 {
                let expected = if (0..3).contains(&row) {
                    [-2, 4]
                } else {
                    [0, 0]
                };
                assert_eq!(run_at(&shape, row), expected);
            }
            shape.rotate_left(1);
        }
    }
}
