//! Integer hashing, counter-based random numbers and an order-independent state hash.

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
pub const fn rand(seed: u32, tick: u32, id: u32, stream: u32) -> u32 {
    let mut h = mix32(seed ^ 0x9E3779B9);
    h = mix32(h ^ tick);
    h = mix32(h ^ id);
    mix32(h ^ stream)
}

/// Maps a random `u32` to `0..n` without division (`n == 0` gives `0`).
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
