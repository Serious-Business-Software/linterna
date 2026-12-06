//! A binary angle: a `u32` where 2^32 units make one full turn. One unit is 360/2^32 degrees
//! (about 0.000000084 degrees), and arithmetic wraps modulo one turn, so simulation math stays
//! integer. Positive rotation is counterclockwise.

/// An angle measured in 1/2^32 of a full turn. `0` points along positive x, a quarter turn points
/// along positive y, and values wrap so one full turn is the same as zero.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Angle(pub u32);

impl Angle {
    pub const ZERO: Angle = Angle(0);
    pub const QUARTER_TURN: Angle = Angle(1 << 30);
    pub const HALF_TURN: Angle = Angle(1 << 31);
    pub const THREE_QUARTER_TURNS: Angle = Angle(3 << 30);

    pub const fn from_bits(bits: u32) -> Angle {
        Angle(bits)
    }

    pub const fn bits(self) -> u32 {
        self.0
    }

    /// Adds two angles modulo one full turn.
    pub const fn wrapping_add(self, other: Angle) -> Angle {
        Angle(self.0.wrapping_add(other.0))
    }

    /// Subtracts two angles modulo one full turn.
    pub const fn wrapping_sub(self, other: Angle) -> Angle {
        Angle(self.0.wrapping_sub(other.0))
    }

    /// The opposite direction.
    pub const fn neg(self) -> Angle {
        Angle(0u32.wrapping_sub(self.0))
    }

    /// The signed turn from `self` to `to`, taking the shorter way around. The result lies in
    /// `-2^31..=2^31-1`, with `-2^31` for exactly half a turn (the tie goes clockwise).
    pub const fn shortest_delta(self, to: Angle) -> i64 {
        to.0.wrapping_sub(self.0) as i32 as i64
    }
}
