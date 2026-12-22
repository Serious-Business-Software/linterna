//! Integer square root and `Fx::sqrt`.

use crate::fx::Fx;

/// Floor of the square root of `x`, integer only.
pub fn isqrt_u64(x: u64) -> u32 {
    x.isqrt() as u32
}

/// Floor of the square root of `x`, integer only.
pub fn isqrt_u128(x: u128) -> u64 {
    x.isqrt() as u64
}

impl Fx {
    /// Square root. Raw values at or below zero give `Fx::ZERO`.
    pub fn sqrt(self) -> Fx {
        if self.0 <= 0 {
            Fx::ZERO
        } else {
            Fx(isqrt_u64((self.0 as u64) << 16) as i32)
        }
    }
}
