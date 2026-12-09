//! [`Rng`]: a seeded random source for work outside a tick, such as generating a level.

use crate::fx::Fx;
use crate::hash::{rand, rand_below};

/// A seeded, integer-only random source: a seed, a stream and a draw count.
///
/// Draw `n` is `fixed::rand(seed, stream, n, Rng::SALT)`, so the same seed and stream always
/// give the same draws on every platform, and an `Rng` is only three numbers to save or hash.
/// Inside `Game::tick`, prefer `ctx.rand(stream, id)`; use an `Rng` where there is no tick,
/// such as building a level from the session seed in `init`. Give each separate job its own
/// stream so adding a draw to one does not shift the others.
///
/// ```
/// use fixed::Rng;
///
/// let mut rng = Rng::new(7);
/// let roll = rng.range(1, 7); // 1..=6
/// assert!((1..7).contains(&roll));
/// let mut rooms = [1, 2, 3, 4];
/// rng.shuffle(&mut rooms);
/// // The same seed replays the same draws.
/// let mut again = Rng::new(7);
/// assert_eq!(again.range(1, 7), roll);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rng {
    seed: u32,
    stream: u32,
    draws: u32,
}

impl Rng {
    /// The last argument passed to [`rand`] for every draw, so an `Rng` does not repeat the
    /// `ctx.rand` values a tick sees for the same seed.
    pub const SALT: u32 = 0x524E_4721;

    /// Stream 0 of `seed`, before its first draw.
    pub const fn new(seed: u32) -> Rng {
        Rng::with_stream(seed, 0)
    }

    /// Stream `stream` of `seed`, before its first draw. Different streams are independent.
    pub const fn with_stream(seed: u32, stream: u32) -> Rng {
        Rng::resume(seed, stream, 0)
    }

    /// The `Rng` that has already made `draws` draws, as saved from [`seed`](Self::seed),
    /// [`stream`](Self::stream) and [`draws`](Self::draws).
    pub const fn resume(seed: u32, stream: u32, draws: u32) -> Rng {
        Rng {
            seed,
            stream,
            draws,
        }
    }

    pub const fn seed(&self) -> u32 {
        self.seed
    }

    pub const fn stream(&self) -> u32 {
        self.stream
    }

    /// How many `u32`s have been drawn. It wraps after `u32::MAX` draws.
    pub const fn draws(&self) -> u32 {
        self.draws
    }

    /// The next random `u32`.
    pub fn next_u32(&mut self) -> u32 {
        let r = rand(self.seed, self.stream, self.draws, Rng::SALT);
        self.draws = self.draws.wrapping_add(1);
        r
    }

    /// A number in `0..n` by [`rand_below`] (`n == 0` gives `0`). One draw.
    pub fn below(&mut self, n: u32) -> u32 {
        rand_below(self.next_u32(), n)
    }

    /// A number in `lo..hi` (`hi` excluded). An empty range gives `lo`. One draw.
    pub fn range(&mut self, lo: i32, hi: i32) -> i32 {
        if hi <= lo {
            return lo;
        }
        let span = (i64::from(hi) - i64::from(lo)) as u32;
        (i64::from(lo) + i64::from(self.below(span))) as i32
    }

    /// True `numerator` times in `denominator`: `chance(1, 4)` is a one in four chance. One draw.
    pub fn chance(&mut self, numerator: u32, denominator: u32) -> bool {
        self.below(denominator) < numerator
    }

    /// A fixed-point number in `0..1` with 16 random fraction bits. One draw.
    pub fn fraction(&mut self) -> Fx {
        Fx((self.next_u32() >> 16) as i32)
    }

    /// A random item, or `None` for an empty slice. One draw when not empty.
    pub fn choose<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        if items.is_empty() {
            return None;
        }
        items.get(self.below(items.len() as u32) as usize)
    }

    /// Shuffles `items` in place (Fisher-Yates), one draw per item after the first.
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = self.below(i as u32 + 1) as usize;
            items.swap(i, j);
        }
    }
}
