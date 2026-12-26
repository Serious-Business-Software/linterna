//! A rectangle of pixels at one bit each, read 32 at a time from any place.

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
