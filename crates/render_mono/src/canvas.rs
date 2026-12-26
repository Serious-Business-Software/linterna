//! Writing pixels: every drawing routine ends here, 32 pixels at a time.

use crate::Frame;
use crate::ink::Ink;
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
}

/// The frame being drawn, and the part of it that may be drawn on.
#[derive(Debug)]
pub(crate) struct Canvas {
    pub frame: Frame,
    pub work: Work,
    /// Left, top, right and bottom, the last two just past the end; always inside the frame.
    pub clip: [i32; 4],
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

impl Canvas {
    pub fn new(size: [u16; 2]) -> Canvas {
        Canvas {
            frame: Frame::new(size),
            work: Work::default(),
            clip: [0; 4],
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
        for word in first..=last {
            let mut keep = u32::MAX;
            if word == first {
                keep &= u32::MAX >> (x0 % 32);
            }
            if word == last {
                keep &= u32::MAX << (31 - (x1 - 1) % 32);
            }
            put(row, word as usize, cover & keep, white, ink.blend);
        }
    }

    /// Fills a rectangle: left, top, right and bottom.
    pub fn rect(&mut self, [x0, y0, x1, y1]: [i32; 4], ink: &Ink) {
        for y in self.rows(y0, y1) {
            self.span(y, x0, x1, ink);
        }
    }
}
