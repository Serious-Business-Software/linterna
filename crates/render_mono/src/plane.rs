//! Rectangles of pixels at one bit each, read 32 at a time from any place.

use alloc::borrow::Cow;
use alloc::vec;

pub(crate) struct Plane {
    size: [i32; 2],
    /// Rows of whole words, the leftmost pixel in the top bit of the first byte.
    rows: Cow<'static, [u8]>,
}

impl Plane {
    /// A plane with no pixel set.
    pub fn new(size: [i32; 2]) -> Plane {
        let rows = Cow::Owned(vec![0; Plane::bytes(size)]);
        Plane { size, rows }
    }

    /// A plane in the program, which stays there, or `None` when the bytes are not as many as its size says.
    pub fn of(size: [i32; 2], rows: &'static [u8]) -> Option<Plane> {
        let rows = Cow::Borrowed(rows);
        (rows.len() == Plane::bytes(size)).then_some(Plane { size, rows })
    }

    fn bytes(size: [i32; 2]) -> usize {
        (size[0] as usize).div_ceil(32) * 4 * size[1] as usize
    }

    fn wide(&self) -> i32 {
        (self.size[0] + 31) / 32
    }

    /// Sets a pixel inside the plane.
    pub fn set(&mut self, x: i32, y: i32) {
        let at = y * self.wide() * 4 + x / 8;
        self.rows.to_mut()[at as usize] |= 1 << (7 - x % 8);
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
        let wide = self.wide();
        let word = |n: i32| {
            let inside = (0..wide).contains(&n);
            let at = (y * wide + n) as usize * 4;
            let word = self.rows.get(at..).filter(|_| inside);
            word.and_then(|word| word.first_chunk())
                .map_or(0, |word| u32::from_be_bytes(*word))
        };
        let (n, off) = (x >> 5, (x & 31) as u32);
        let next = if off == 0 {
            0
        } else {
            word(n + 1) >> (32 - off)
        };
        word(n) << off | next
    }

    /// Bytes of working memory.
    pub fn memory(&self) -> usize {
        match &self.rows {
            Cow::Owned(rows) => rows.len(),
            Cow::Borrowed(_) => 0,
        }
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

/// The 16 pixels in the top half of `bits`, each twice.
#[inline]
fn doubled(bits: u32) -> u32 {
    let mut v = bits >> 16;
    v = (v | v << 8) & 0x00FF_00FF;
    v = (v | v << 4) & 0x0F0F_0F0F;
    v = (v | v << 2) & 0x3333_3333;
    v = (v | v << 1) & 0x5555_5555;
    v | v << 1
}

/// The pixel of `size` that is at the middle of pixel `i` of `count`.
pub(crate) fn near(i: i32, count: i32, size: i32) -> i32 {
    // Dividing 64 bits takes a small processor a hundred instructions.
    if (0..1 << 14).contains(&i) && (0..1 << 16).contains(&size) {
        return ((2 * i as u32 + 1) * size as u32 / (2 * count as u32)) as i32;
    }
    ((i64::from(i) * 2 + 1) * i64::from(size) / (i64::from(count) * 2)) as i32
}

/// A part of a row, and how it is stretched and mirrored on the way to the frame.
#[derive(Clone, Copy)]
pub(crate) struct Stretch {
    /// The first pixel and how many there are.
    pub from: [i32; 2],
    /// Where they go: the first pixel and the one past the last.
    pub to: [i32; 2],
    pub flip: bool,
}

impl Stretch {
    /// Reads what goes to the pixels from `first * 32` on, 32 for each place of `line`. What is outside `to` may be
    /// anything.
    pub fn read(&self, row: &[u8], first: i32, line: &mut [Pair]) {
        let ([x, count], [left, right]) = (self.from, self.to);
        let (start, wide) = (first * 32 - left, right - left);
        // 32 pixels from the place `at` of the row as it is when stretched.
        let one = |at| read(row, x + at);
        let two = |at: i32| {
            let bits = read(row, x + (at >> 1));
            let odd = (at & 1) as u32;
            bits.map(|bits| doubled(bits) << odd | (bits >> 15 & odd))
        };
        match (wide == count, wide == 2 * count, self.flip) {
            (true, _, false) => {
                let (n, off) = ((x + start) >> 5, ((x + start) & 31) as u32);
                let mut before = pair(row, n);
                for (to, n) in line.iter_mut().zip(n + 1..) {
                    let next = pair(row, n);
                    *to = joined(before, next, off);
                    before = next;
                }
            }
            (true, _, true) => mirrored(line, wide - 32 - start, one),
            (_, true, false) => {
                for (to, at) in line.iter_mut().zip((start..).step_by(32)) {
                    *to = two(at);
                }
            }
            (_, true, true) => mirrored(line, wide - 32 - start, two),
            _ => self.nearest(row, first, line),
        }
    }

    /// Any other width: the nearest pixel for each.
    fn nearest(&self, row: &[u8], first: i32, line: &mut [Pair]) {
        line.fill([0; 2]);
        let ([x, count], [left, right]) = (self.from, self.to);
        let wide = right - left;
        let (start, end) = (first * 32, (first + line.len() as i32) * 32);
        let (start, end) = (start.max(left), end.min(right));
        if start >= end {
            return;
        }
        // The places from the row's own left on, and `near` of each without a division: its value and what is over.
        let i = if self.flip { right - end } else { start - left };
        let mut at = near(i, wide, count);
        let twice = 2 * i64::from(wide);
        let mut over = (i64::from(i) * 2 + 1) * i64::from(count) - i64::from(at) * twice;
        let (whole, part) = (count / wide, 2 * i64::from(count % wide));
        for k in 0..end - start {
            let to = if self.flip { end - 1 - k } else { start + k };
            let [shows, white] = pair(row, (x + at) >> 5).map(|bits| bits << ((x + at) & 31) >> 31);
            let (word, down) = ((to / 32 - first) as usize, 31 - to % 32);
            line[word][0] |= shows << down;
            line[word][1] |= white << down;
            at += whole;
            over += part;
            if over >= twice {
                (at, over) = (at + 1, over - twice);
            }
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
