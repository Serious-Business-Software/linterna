//! Exact decimals: a whole number times a power of ten, never an `f64`.

use crate::NumberError;
use core::cmp::Ordering;
use core::fmt;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// `m * 10^e`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Num {
    pub m: i128,
    pub e: i32,
}

/// `10^n`, or `None` when it does not fit.
pub(crate) fn pow10(n: i32) -> Option<i128> {
    10i128.checked_pow(u32::try_from(n).ok()?)
}

impl Num {
    /// Reads `-?[0-9]+(\.[0-9]+)?([eE][+-]?[0-9]+)?`. `None` for any other text, or more digits than an `i128` holds.
    pub fn parse(text: &str) -> Option<Num> {
        let (mantissa, exp) = match text.split_once(['e', 'E']) {
            Some((mantissa, exp)) => (mantissa, exp.parse::<i32>().ok()?),
            None => (text, 0),
        };
        let body = mantissa.strip_prefix('-').unwrap_or(mantissa);
        let (whole, frac) = body.split_once('.').unwrap_or((body, "0"));
        if whole.is_empty() || frac.is_empty() {
            return None;
        }
        let frac = frac.trim_end_matches('0');
        let mut m = 0i128;
        for c in whole.chars().chain(frac.chars()) {
            m = m.checked_mul(10)?.checked_add(c.to_digit(10)?.into())?;
        }
        Some(Num {
            m: if body.len() < mantissa.len() { -m } else { m },
            e: exp.checked_sub(i32::try_from(frac.len()).ok()?)?,
        })
    }

    /// The whole number of `10^e` this is, for an `e` no larger than its own.
    pub fn at(self, e: i32) -> Option<i128> {
        self.m.checked_mul(pow10(self.e - e)?)
    }

    /// Rounded once to `places` decimals, half away from zero.
    pub fn round(self, places: i32) -> Num {
        let drop = -places - self.e;
        if drop <= 0 {
            return self;
        }
        let m = pow10(drop).map_or(0, |den| div_half_away(self.m, den));
        Num { m, e: -places }
    }
}

/// `num / den` rounded to the nearest whole number, half away from zero, for a positive `den`.
pub(crate) fn div_half_away(num: i128, den: i128) -> i128 {
    let rest = (num % den).abs();
    let up = rest != 0 && rest >= den - rest;
    num / den + if up { num.signum() } else { 0 }
}

impl Ord for Num {
    fn cmp(&self, other: &Num) -> Ordering {
        let sign = self.m.signum();
        if sign != other.m.signum() || sign == 0 {
            return sign.cmp(&other.m.signum());
        }
        // The place of the first digit decides; when it is the same, the exponents are near enough to line up.
        let (a, b) = (self.m.unsigned_abs(), other.m.unsigned_abs());
        let digits = |m: u128| m.ilog10() as i32;
        let shift = digits(a) - digits(b);
        let size = (digits(a) + self.e)
            .cmp(&(digits(b) + other.e))
            .then_with(|| match shift {
                0.. => a.cmp(&(b * 10u128.pow(shift as u32))),
                _ => (a * 10u128.pow(-shift as u32)).cmp(&b),
            });
        if sign < 0 { size.reverse() } else { size }
    }
}

impl PartialOrd for Num {
    fn partial_cmp(&self, other: &Num) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Num {
    fn eq(&self, other: &Num) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Num {}

/// The shortest plain decimal: no exponent, no trailing zeros after the point and no `-0`.
impl fmt::Display for Num {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let digits = self.m.unsigned_abs().to_string();
        let places = usize::try_from(-self.e).unwrap_or(0);
        let digits = format!("{digits:0>width$}", width = places + 1);
        let (whole, frac) = digits.split_at(digits.len() - places);
        let frac = frac.trim_end_matches('0');
        let zeros = if self.m == 0 { 0 } else { self.e.max(0) };
        write!(f, "{}{whole}", if self.m < 0 { "-" } else { "" })?;
        write!(f, "{}", "0".repeat(zeros as usize))?;
        match frac {
            "" => Ok(()),
            _ => write!(f, ".{frac}"),
        }
    }
}

/// An exact decimal as a tool file writes it, such as `"0.01"`: `-?[0-9]+(\.[0-9]+)?` with at most 18 decimals and 36
/// digits. It keeps its own text, so a file is written back as it was read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String")]
#[schemars(!try_from, transparent)]
pub struct Dec(#[schemars(regex(pattern = r"^-?[0-9]+(\.[0-9]{1,18})?$"))] String);

impl TryFrom<String> for Dec {
    type Error = NumberError;

    fn try_from(text: String) -> Result<Dec, NumberError> {
        Dec::new(&text)
    }
}

impl Dec {
    pub fn new(text: &str) -> Result<Dec, NumberError> {
        let plain = |c: char| c.is_ascii_digit() || c == '.' || c == '-';
        let digits = text.chars().filter(char::is_ascii_digit).count();
        let places = text.split_once('.').map_or(0, |(_, frac)| frac.len());
        let long = digits > 36 || places > 18;
        match Num::parse(text) {
            None if !long => Err(NumberError::NotDecimal(text.into())),
            _ if !text.chars().all(plain) => Err(NumberError::NotDecimal(text.into())),
            _ if long => Err(NumberError::TooManyDigits),
            _ => Ok(Dec(text.into())),
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn num(&self) -> Num {
        Num::parse(&self.0).expect("checked when it was made")
    }
}

impl fmt::Display for Dec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
