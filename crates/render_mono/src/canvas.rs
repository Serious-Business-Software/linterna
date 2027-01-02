//! Writing pixels: every drawing routine ends here, 32 pixels at a time.

use crate::Frame;
use crate::ink::Ink;
use crate::plane::{Pair, Stretch};
use alloc::{vec, vec::Vec};
use game::BlendMode;

/// How much the last frame did, for budgets that hold on any machine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Work {
    /// Items drawn at least in part.
    pub items: u32,
    /// Runs of pixels in one row.
    pub spans: u32,
    /// Pixels in those runs, whether or not a pattern kept them.
    pub pixels: u32,
    /// The ones of them that were worked out one by one, which takes about twenty times as long: images with greys, and
    /// turned ones.
    pub dots: u32,
}

/// The frame being drawn, and the part of it that may be drawn on.
#[derive(Debug)]
pub(crate) struct Canvas {
    pub frame: Frame,
    pub work: Work,
    /// Left, top, right and bottom, the last two just past the end; always inside the frame.
    pub clip: [i32; 4],
    /// Room for a row of an image.
    line: Vec<Pair>,
}

/// Puts 32 pixels on the word `at` of a row where `cover` is set, white where `white` is.
#[inline]
pub(crate) fn put(row: &mut [u8], at: usize, cover: u32, white: u32, blend: BlendMode) {
    let Some(Ok(bytes)) = row
        .get_mut(at * 4..at * 4 + 4)
        .map(<&mut [u8; 4]>::try_from)
    else {
        return;
    };
    let below = u32::from_be_bytes(*bytes);
    let new = match blend {
        BlendMode::Alpha => below & !cover | white & cover,
        BlendMode::Add | BlendMode::Screen => below | white & cover,
        BlendMode::Multiply => below & (white | !cover),
    };
    *bytes = new.to_be_bytes();
}

/// The pixels of the 32 that word `word` of a row holds that are from `x0` up to `x1`; at least one is.
pub(crate) fn inside(word: i32, x0: i32, x1: i32) -> u32 {
    let from = (x0 - word * 32).max(0);
    let past = (word * 32 + 32 - x1).max(0);
    u32::MAX >> from & u32::MAX << past
}

impl Canvas {
    pub fn new(size: [u16; 2]) -> Canvas {
        Canvas {
            frame: Frame::new(size),
            work: Work::default(),
            clip: [0; 4],
            line: vec![[0; 2]; usize::from(size[0]).div_ceil(32)],
        }
    }

    /// Draws only inside `rect` from here on, or anywhere on the frame.
    pub fn clip_to(&mut self, rect: Option<[i32; 4]>) {
        let [w, h] = self.frame.size().map(i32::from);
        let [x0, y0, x1, y1] = rect.unwrap_or([0, 0, w, h]);
        self.clip = [x0.max(0), y0.max(0), x1.min(w), y1.min(h)];
    }

    /// The rows from `top` to `bottom` that may be drawn on.
    pub fn rows(&self, top: i32, bottom: i32) -> core::ops::Range<i32> {
        top.max(self.clip[1])..bottom.min(self.clip[3])
    }

    /// The part of a run that may be drawn on, counted as work, or `None`.
    pub fn run(&mut self, x0: i32, x1: i32) -> Option<[i32; 2]> {
        let (x0, x1) = (x0.max(self.clip[0]), x1.min(self.clip[2]));
        if x0 >= x1 {
            return None;
        }
        self.work.spans += 1;
        self.work.pixels += (x1 - x0) as u32;
        Some([x0, x1])
    }

    /// Fills the pixels from `x0` up to `x1` of row `y`, a row that [`Canvas::rows`] gave.
    pub fn span(&mut self, y: i32, x0: i32, x1: i32, ink: &Ink) {
        let Some([x0, x1]) = self.run(x0, x1) else {
            return;
        };
        let (white, cover) = (ink.white[(y & 7) as usize], ink.cover[(y & 7) as usize]);
        let (first, last) = (x0 / 32, (x1 - 1) / 32);
        let row = self.frame.row_mut(y);
        let head = cover & (u32::MAX >> (x0 & 31));
        let tail = cover & (u32::MAX << ((-x1) & 31));
        if first == last {
            put(row, first as usize, head & tail, white, ink.blend);
            return;
        }
        put(row, first as usize, head, white, ink.blend);
        put(row, last as usize, tail, white, ink.blend);
        // Complete interior words need no clipping or destination read
        // for opaque alpha. Keep the big-endian pattern and row padding.
        let middle = &mut row[(first as usize + 1) * 4..last as usize * 4];
        if cover == u32::MAX && ink.blend == BlendMode::Alpha {
            middle.as_chunks_mut::<4>().0.fill(white.to_be_bytes());
        } else {
            for word in middle.chunks_exact_mut(4) {
                put(word, 0, cover, white, ink.blend);
            }
        }
    }

    /// Draws row `y` from a row of an image without greys, in the colours that its black and its white become.
    pub fn bits(&mut self, y: i32, from: &[u8], how: &Stretch, [black, white]: &[Ink; 2]) {
        let Some([x0, x1]) = self.run(how.to[0], how.to[1]) else {
            return;
        };
        let (first, last) = (x0 / 32, (x1 - 1) / 32);
        let line = &mut self.line[..(last - first + 1) as usize];
        how.read(from, first, line);
        line[0][0] &= inside(first, x0, x1);
        line[(last - first) as usize][0] &= inside(last, x0, x1);
        let part = first as usize * 4..(last as usize + 1) * 4;
        let row = self.frame.row_mut(y)[part].chunks_exact_mut(4);
        let at = (y & 7) as usize;
        let ([dark, light], [some, all]) = (
            [black.white[at], white.white[at]],
            [black.cover[at], white.cover[at]],
        );
        // As it is, the usual way, takes a third of the work.
        if !dark & light & some & all == u32::MAX && black.blend == BlendMode::Alpha {
            for (to, &[shows, light]) in row.zip(&*line) {
                put(to, 0, shows, light, BlendMode::Alpha);
            }
            return;
        }
        for (to, &[shows, bits]) in row.zip(&*line) {
            let either = |black: u32, white: u32| black & !bits | white & bits;
            let cover = shows & either(some, all);
            put(to, 0, cover, either(dark, light), black.blend);
        }
    }

    /// Draws the pixels from `x0` up to `x1` of row `y` one by one: white, black or, for `None`, not at all.
    pub fn dots(
        &mut self,
        y: i32,
        x0: i32,
        x1: i32,
        blend: BlendMode,
        mut dot: impl FnMut(i32) -> Option<bool>,
    ) {
        let Some([x0, x1]) = self.run(x0, x1) else {
            return;
        };
        self.work.dots += (x1 - x0) as u32;
        let row = self.frame.row_mut(y);
        let mut x = x0;
        while x < x1 {
            let (word, mut cover, mut white) = (x / 32, 0, 0);
            while x < x1 && x / 32 == word {
                let bit = 1 << (31 - x % 32);
                if let Some(is_white) = dot(x) {
                    cover |= bit;
                    white |= if is_white { bit } else { 0 };
                }
                x += 1;
            }
            put(row, word as usize, cover, white, blend);
        }
    }

    /// Fills a rectangle: left, top, right and bottom.
    pub fn rect(&mut self, [x0, y0, x1, y1]: [i32; 4], ink: &Ink) {
        for y in self.rows(y0, y1) {
            self.span(y, x0, x1, ink);
        }
    }
}

#[test]
fn spans_preserve_masked_words_and_padding() {
    let mut canvas = Canvas::new([131, 1]);
    canvas.clip_to(None);
    for blend in [
        BlendMode::Alpha,
        BlendMode::Add,
        BlendMode::Screen,
        BlendMode::Multiply,
    ] {
        for cover in [u32::MAX, 0x87654321, 0] {
            let white = 0x457812ef;
            let ink = Ink {
                white: [white; 8],
                cover: [cover; 8],
                blend,
            };
            for from in -1..132 {
                for to in from + 1..=132 {
                    let mut expected = [0x69; 20];
                    let (a, b) = (from.max(0), to.min(131));
                    if a < b {
                        for word in a / 32..=(b - 1) / 32 {
                            put(
                                &mut expected,
                                word as usize,
                                cover & inside(word, a, b),
                                white,
                                blend,
                            );
                        }
                    }
                    canvas.frame.row_mut(0).fill(0x69);
                    canvas.span(0, from, to, &ink);
                    assert_eq!(canvas.frame.bytes(), expected);
                }
            }
        }
    }
}
