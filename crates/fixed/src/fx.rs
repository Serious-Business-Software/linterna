//! The Q16.16 fixed-point scalar used by all simulation state.

use crate::ops;
use core::fmt;

/// A Q16.16 fixed-point number stored in an `i32`. `Fx::ONE` is raw `65536`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Fx(pub i32);

/// Why a decimal string could not be parsed into an [`Fx`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseFxError {
    /// The string was empty, or a sign, integer part or fraction had no digits.
    Empty,
    /// A character that is not part of `-?[0-9]+(\.[0-9]+)?`.
    InvalidChar(char),
    /// The integer part exceeds 32767.
    OutOfRange,
}

impl fmt::Display for ParseFxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseFxError::Empty => write!(f, "missing digits in fixed-point number"),
            ParseFxError::InvalidChar(c) => {
                write!(f, "invalid character {c:?} in fixed-point number")
            }
            ParseFxError::OutOfRange => write!(
                f,
                "fixed-point number out of range (integer part above 32767)"
            ),
        }
    }
}

impl core::error::Error for ParseFxError {}

impl Fx {
    pub const ONE: Fx = Fx(1 << 16);
    pub const ZERO: Fx = Fx(0);

    /// Converts an integer, wrapping on overflow.
    pub const fn from_int(i: i32) -> Fx {
        Fx(ops::shl(i, 16))
    }

    pub const fn raw(self) -> i32 {
        self.0
    }

    pub const fn add(self, o: Fx) -> Fx {
        Fx(ops::add(self.0, o.0))
    }

    pub const fn sub(self, o: Fx) -> Fx {
        Fx(ops::sub(self.0, o.0))
    }

    /// Multiplies, flooring the fractional bits, then wraps to 32 bits.
    pub const fn mul(self, o: Fx) -> Fx {
        Fx(((self.0 as i64 * o.0 as i64) >> 16) as i32)
    }

    /// Divides, truncating toward zero. A zero divisor returns the dividend.
    pub const fn div(self, o: Fx) -> Fx {
        if o.0 == 0 {
            self
        } else {
            Fx((((self.0 as i64) << 16) / o.0 as i64) as i32)
        }
    }

    pub const fn neg(self) -> Fx {
        Fx(ops::sub(0, self.0))
    }

    /// `n / d` as a fixed-point number, truncated toward zero: `Fx::ratio(3, 10)` is 0.3. A zero `d` gives
    /// `Fx::from_int(n)`, like `div`.
    pub const fn ratio(n: i32, d: i32) -> Fx {
        if d == 0 {
            Fx::from_int(n)
        } else {
            Fx((((n as i64) << 16) / d as i64) as i32)
        }
    }

    /// The absolute value, wrapping for the most negative value as `i32::wrapping_abs` does.
    pub const fn abs(self) -> Fx {
        Fx(self.0.wrapping_abs())
    }

    /// -1, 0 or 1 by the sign.
    pub const fn signum(self) -> i32 {
        self.0.signum()
    }

    /// Parses `-?[0-9]+(\.[0-9]+)?` exactly. The integer part is at most 32767 and only the first 9 fraction digits count.
    pub fn parse(s: &str) -> Result<Fx, ParseFxError> {
        let (negative, body) = match s.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, s),
        };
        let (int_str, frac_str) = match body.split_once('.') {
            Some((i, f)) => (i, Some(f)),
            None => (body, None),
        };
        let mut int: i64 = 0;
        if int_str.is_empty() {
            return match body.chars().next() {
                Some(c) if c != '.' => Err(ParseFxError::InvalidChar(c)),
                _ => Err(ParseFxError::Empty),
            };
        }
        for c in int_str.chars() {
            let d = c.to_digit(10).ok_or(ParseFxError::InvalidChar(c))?;
            // Clamp so a long digit string cannot overflow; the range check comes after validation.
            int = (int * 10 + d as i64).min(32768);
        }
        let mut frac: i64 = 0;
        let mut digits: u32 = 0;
        if let Some(f) = frac_str {
            if f.is_empty() {
                return Err(ParseFxError::Empty);
            }
            for c in f.chars() {
                let d = c.to_digit(10).ok_or(ParseFxError::InvalidChar(c))?;
                if digits < 9 {
                    frac = frac * 10 + d as i64;
                    digits += 1;
                }
            }
        }
        if int > 32767 {
            return Err(ParseFxError::OutOfRange);
        }
        let scale = 10i64.pow(digits);
        let raw = int * 65536 + (frac * 65536) / scale;
        Ok(Fx(if negative { -raw } else { raw } as i32))
    }
}
