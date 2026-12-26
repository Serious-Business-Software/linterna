//! Integer hashing, counter-based random numbers and an order-independent state hash.

use alloc::string::String;

/// The lowbias32 integer mixer, wrapping.
pub const fn mix32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^= x >> 16;
    x
}

/// A random `u32` that depends only on its four inputs, so any thread can compute it.
///
/// It is counter-based: there is no generator state to carry, only numbers to pass in. The same
/// four inputs give the same result on every platform, and changing any one of them gives an
/// unrelated result. `TickCtx::rand(stream, id)` calls it with the session seed and the current
/// tick; outside a tick, pass your own counter as `tick` or `id`, or use [`Rng`](crate::Rng),
/// which counts for you. Use `stream` to keep separate jobs (spawns, loot, level layout) from
/// sharing values, and `id` for the thing being decided (an entity, a cell, a draw count).
///
/// ```
/// use fixed::{rand, rand_below};
///
/// let seed = 7;
/// // Is cell 12 of level 3 rock? Stream 1 is "fill".
/// let rock = rand(seed, 3, 12, 1) % 100 < 55;
/// // Same inputs, same answer.
/// assert_eq!(rock, rand(seed, 3, 12, 1) % 100 < 55);
/// // A die roll: 1..=6.
/// let roll = rand_below(rand(seed, 0, 0, 2), 6) + 1;
/// assert!((1..=6).contains(&roll));
/// ```
pub const fn rand(seed: u32, tick: u32, id: u32, stream: u32) -> u32 {
    let mut h = mix32(seed ^ 0x9E3779B9);
    h = mix32(h ^ tick);
    h = mix32(h ^ id);
    mix32(h ^ stream)
}

/// Maps a random `u32` to `0..n` without division (`n == 0` gives `0`).
///
/// It multiplies and keeps the high 32 bits, so every result is equally likely to within
/// `n / 2^32` and no division is needed.
pub const fn rand_below(r: u32, n: u32) -> u32 {
    ((r as u64 * n as u64) >> 32) as u32
}

/// A 64-bit hash held as two 32-bit lanes. `combine` is commutative, so slot order does not matter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct StateHash {
    pub a: u32,
    pub b: u32,
}

impl StateHash {
    /// Hashes one slot: its id and the raw fields that define its state.
    pub fn slot(id: u32, fields: &[u32]) -> StateHash {
        let mut a = mix32(id ^ 0x9E3779B9);
        let mut b = mix32(id ^ 0x85EBCA6B);
        for &f in fields {
            a = mix32(a ^ f);
            b = mix32(b ^ f);
        }
        StateHash { a, b }
    }

    /// Wrapping add per lane.
    pub const fn combine(self, o: StateHash) -> StateHash {
        StateHash {
            a: self.a.wrapping_add(o.a),
            b: self.b.wrapping_add(o.b),
        }
    }

    /// Sixteen lowercase hex digits, lane `a` first.
    pub fn to_hex(self) -> String {
        format!("{:08x}{:08x}", self.a, self.b)
    }

    /// Parses exactly sixteen hex digits (either case); anything else gives `None`.
    pub fn from_hex(s: &str) -> Option<StateHash> {
        if s.len() != 16 || !s.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let a = u32::from_str_radix(&s[..8], 16).ok()?;
        let b = u32::from_str_radix(&s[8..], 16).ok()?;
        Some(StateHash { a, b })
    }
}
