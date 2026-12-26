//! Turning a colour into black and white: which pixels it is white on, and which it covers at all.

use game::one_bit::{OneBit, Tone};
use game::{BlendMode, Rgba};

/// Brightness and alpha this high are full, and [`NONE`] and below nothing, so solid art has no stray pixels.
pub(crate) const FULL: u8 = 243;
pub(crate) const NONE: u8 = 12;

/// The brightness of a colour, 0 to 255.
pub(crate) fn luma(c: Rgba) -> u8 {
    ((77 * u32::from(c.r) + 150 * u32::from(c.g) + 29 * u32::from(c.b)) >> 8) as u8
}

/// The least brightness that is white, and the least alpha that is kept, at each place of an 8 by 8 pattern.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Tones {
    tone: [[u8; 8]; 8],
    cover: [[u8; 8]; 8],
}

impl Tones {
    pub fn new(look: OneBit) -> Tones {
        let even = |least: u8| [[least.clamp(NONE + 1, FULL); 8]; 8];
        match look.tone {
            Tone::Threshold(least) => Tones {
                tone: even(least),
                cover: even(128),
            },
            // The two differ in their finest step: a half tone is a checkerboard, and a half alpha every other row.
            Tone::Pattern => Tones {
                tone: matrix([[0, 2], [3, 1]]),
                cover: matrix([[0, 1], [2, 3]]),
            },
        }
    }

    /// Whether a pixel this bright is white at `x`, `y` of the pattern.
    pub fn white(&self, luma: u8, x: i32, y: i32) -> bool {
        luma >= self.tone[(y & 7) as usize][(x & 7) as usize]
    }

    /// Whether a pixel of this alpha is drawn at `x`, `y` of the pattern.
    pub fn covers(&self, alpha: u8, x: i32, y: i32) -> bool {
        alpha >= self.cover[(y & 7) as usize][(x & 7) as usize]
    }
}

/// An 8 by 8 ordered matrix (Bayer's) as thresholds, its finest step in the order `finest`.
fn matrix(finest: [[u8; 2]; 2]) -> [[u8; 8]; 8] {
    const STEP: [[u8; 2]; 2] = [[0, 2], [3, 1]];
    core::array::from_fn(|y| {
        core::array::from_fn(|x| {
            let place =
                16 * finest[y & 1][x & 1] + 4 * STEP[y >> 1 & 1][x >> 1 & 1] + STEP[y >> 2][x >> 2];
            (4 * place + 2).clamp(NONE + 1, FULL)
        })
    })
}

/// One colour ready to fill with: for each row, by its place modulo 8, the white pixels and the covered ones of any 32
/// that start on a multiple of 8.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ink {
    pub white: [u32; 8],
    pub cover: [u32; 8],
    pub blend: BlendMode,
}

impl Ink {
    /// `color` in patterns that start at the pixel `anchor`, or `None` when nothing of it shows.
    pub fn new(tones: &Tones, color: Rgba, blend: BlendMode, anchor: [i32; 2]) -> Option<Ink> {
        if color.a <= NONE {
            return None;
        }
        Some(Ink::of(tones, [luma(color), color.a], blend, anchor))
    }

    /// The same for a brightness and an alpha.
    pub fn of(tones: &Tones, [light, alpha]: [u8; 2], blend: BlendMode, anchor: [i32; 2]) -> Ink {
        let row = |on: &dyn Fn(i32) -> bool| {
            let byte = (0..8).fold(0, |bits, x| bits << 1 | u32::from(on(x - anchor[0])));
            byte * 0x0101_0101
        };
        // The patterns hold nothing below or above these.
        let rows = |value: u8, on: &dyn Fn(i32, i32) -> bool| match value {
            0..=NONE => [0; 8],
            FULL.. => [u32::MAX; 8],
            _ => core::array::from_fn(|y| row(&|x| on(x, y as i32 - anchor[1]))),
        };
        Ink {
            white: rows(light, &|x, y| tones.white(light, x, y)),
            cover: rows(alpha, &|x, y| tones.covers(alpha, x, y)),
            blend,
        }
    }
}
