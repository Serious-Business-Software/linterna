//! Rectangles of pixels at one bit each, read 32 at a time from any place.

use alloc::{vec, vec::Vec};

pub(crate) struct Plane {
    size: [i32; 2],
    /// Rows of whole words, the leftmost pixel in the top bit.
    words: Vec<u32>,
}

impl Plane {
    /// A plane with no pixel set.
    pub fn new(size: [i32; 2]) -> Plane {
        let count = (size[0] as usize).div_ceil(32) * size[1] as usize;
        let words = vec![0; count];
        Plane { size, words }
    }

    fn wide(&self) -> i32 {
        (self.size[0] + 31) / 32
    }

    /// Sets a pixel inside the plane.
    pub fn set(&mut self, x: i32, y: i32) {
        let at = y * self.wide() + x / 32;
        self.words[at as usize] |= 1 << (31 - x % 32);
    }

    /// Whether a pixel is set; `false` outside.
    pub fn at(&self, x: i32, y: i32) -> bool {
        self.run(x, y) >> 31 == 1
    }

    /// The 32 pixels from `x` on in row `y`; those outside are not set.
    pub fn run(&self, x: i32, y: i32) -> u32 {
        if !(0..self.size[1]).contains(&y) {
            return 0;
        }
        let word = |n: i32| {
            let inside = (0..self.wide()).contains(&n);
            if inside {
                self.words[(y * self.wide() + n) as usize]
            } else {
                0
            }
        };
        let (n, off) = (x.div_euclid(32), x.rem_euclid(32) as u32);
        let next = if off == 0 {
            0
        } else {
            word(n + 1) >> (32 - off)
        };
        word(n) << off | next
    }

    /// Bytes of pixels.
    pub fn memory(&self) -> usize {
        self.words.len() * 4
    }
}

/// 32 pixels: the ones that show, and the ones that are white.
pub(crate) type Pair = [u32; 2];

/// Bytes that a [`Pair`] takes, the leftmost pixel in the top bit of the first.
pub(crate) const PAIR: usize = 8;

/// The pair at the place `n` of a row, with nothing before and after it.
#[inline]
fn pair(row: &[u8], n: i32) -> Pair {
    let from = (n as usize).wrapping_mul(PAIR);
    let Some(Ok([a, b, c, d, e, f, g, h])) = row
        .get(from..from.wrapping_add(PAIR))
        .map(<[u8; PAIR]>::try_from)
    else {
        return [0; 2];
    };
    [
        u32::from_be_bytes([a, b, c, d]),
        u32::from_be_bytes([e, f, g, h]),
    ]
}

/// The end of `before` and the start of `next`, `off` pixels on.
#[inline]
fn joined(before: Pair, next: Pair, off: u32) -> Pair {
    [0, 1].map(|k| before[k] << off | next[k] >> 1 >> (31 - off))
}

/// The 32 pixels from `x` on.
#[inline]
fn read(row: &[u8], x: i32) -> Pair {
    let (n, off) = (x >> 5, (x & 31) as u32);
    joined(pair(row, n), pair(row, n + 1), off)
}

/// The pixel of `size` that is at the middle of pixel `i` of `count`.
pub(crate) fn near(i: i32, count: i32, size: i32) -> i32 {
    ((i64::from(i) * 2 + 1) * i64::from(size) / (i64::from(count) * 2)) as i32
}

/// A part of a row, and how it is mirrored on the way to the frame.
#[derive(Clone, Copy)]
pub(crate) struct Stretch {
    /// The first pixel and how many there are.
    pub from: [i32; 2],
    /// Where they go: the first pixel and the one past the last.
    pub to: [i32; 2],
    pub flip: bool,
}

impl Stretch {
    /// Whether [`Stretch::read`] can do it: it cannot enlarge anything.
    pub fn is_copy(&self) -> bool {
        self.to[1] - self.to[0] == self.from[1]
    }

    /// Reads what goes to the pixels from `first * 32` on, 32 for each place of `line`. What is outside `to` may be
    /// anything.
    pub fn read(&self, row: &[u8], first: i32, line: &mut [Pair]) {
        let ([x, count], [left, _]) = (self.from, self.to);
        let start = first * 32 - left;
        if self.flip {
            mirrored(line, count - 32 - start, |at| read(row, x + at));
            return;
        }
        let (n, off) = ((x + start) >> 5, ((x + start) & 31) as u32);
        let mut before = pair(row, n);
        for (to, n) in line.iter_mut().zip(n + 1..) {
            let next = pair(row, n);
            *to = joined(before, next, off);
            before = next;
        }
    }
}

#[inline]
fn mirrored(line: &mut [Pair], start: i32, read: impl Fn(i32) -> Pair) {
    let mut at = start;
    for to in line {
        *to = read(at).map(u32::reverse_bits);
        at -= 32;
    }
}
