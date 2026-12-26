//! Exact decimal text to scaled integers, never through `f64` (skeletal animation contract, rule 3). The digits are
//! multiplied exactly as a base-10 digit string and rounded once, to the nearest integer with ties to even.

use crate::fx::{Fx, ParseFxError};
use alloc::string::ToString;
use alloc::vec::Vec;
use core::cmp::Ordering;

/// The most significant digits a decimal may have; longer text is refused rather than multiplied slowly.
pub const MAX_DECIMAL_DIGITS: usize = 64;

/// A parsed decimal: `-? digits * 10^exp`, digits most significant first.
struct Decimal {
    negative: bool,
    digits: Vec<u8>,
    exp: i64,
}

/// Reads `-?[0-9]+(\.[0-9]+)?([eE][+-]?[0-9]+)?`.
fn parse(text: &str) -> Result<Decimal, ParseFxError> {
    let (negative, body) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (mantissa, exponent) = match body.find(['e', 'E']) {
        Some(i) => (&body[..i], Some(&body[i + 1..])),
        None => (body, None),
    };
    let (int, frac) = match mantissa.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (mantissa, None),
    };
    let mut digits = Vec::new();
    for part in [Some(int), frac].into_iter().flatten() {
        if part.is_empty() {
            return Err(
                match mantissa.chars().find(|c| !c.is_ascii_digit() && *c != '.') {
                    Some(c) => ParseFxError::InvalidChar(c),
                    None => ParseFxError::Empty,
                },
            );
        }
        for c in part.chars() {
            digits.push(c.to_digit(10).ok_or(ParseFxError::InvalidChar(c))? as u8);
        }
    }
    let first = digits.iter().position(|d| *d != 0).unwrap_or(digits.len());
    digits.drain(..first);
    let trailing = digits.iter().rev().take_while(|d| **d == 0).count();
    digits.truncate(digits.len() - trailing);
    if digits.len() > MAX_DECIMAL_DIGITS {
        return Err(ParseFxError::OutOfRange);
    }
    let mut exp = trailing as i64 - frac.map_or(0, str::len) as i64;
    if let Some(e) = exponent {
        let (sign, num) = match e.strip_prefix(['+', '-']) {
            Some(rest) => (if e.starts_with('-') { -1 } else { 1 }, rest),
            None => (1, e),
        };
        if num.is_empty() {
            return Err(ParseFxError::Empty);
        }
        let mut value: i64 = 0;
        for c in num.chars() {
            let d = c.to_digit(10).ok_or(ParseFxError::InvalidChar(c))?;
            value = (value * 10 + i64::from(d)).min(1 << 40);
        }
        exp += sign * value;
    }
    Ok(Decimal {
        negative,
        digits,
        exp,
    })
}

/// The exact product of two digit strings (most significant first).
fn mul_digits(x: &[u8], y: &[u8]) -> Vec<u8> {
    let mut acc = vec![0u64; x.len() + y.len()];
    for (i, dx) in x.iter().rev().enumerate() {
        for (j, dy) in y.iter().rev().enumerate() {
            acc[i + j] += u64::from(*dx) * u64::from(*dy);
        }
    }
    let mut carry = 0u64;
    for slot in acc.iter_mut() {
        let v = *slot + carry;
        *slot = v % 10;
        carry = v / 10;
    }
    acc.iter().rev().map(|d| *d as u8).collect()
}

/// `digits * 10^exp` rounded to the nearest integer, ties to even, or `OutOfRange` past `i64`.
fn round(negative: bool, digits: &[u8], exp: i64) -> Result<i64, ParseFxError> {
    let first = digits.iter().position(|d| *d != 0);
    let Some(first) = first else { return Ok(0) };
    let digits = &digits[first..];
    let len = digits.len() as i64;
    // The integer part is the first `len + exp` digits (followed by `exp` zeros when `exp > 0`).
    let int_len = len + exp;
    if int_len > 19 {
        return Err(ParseFxError::OutOfRange);
    }
    let mut int: i128 = 0;
    for i in 0..int_len.max(0) {
        let d = digits.get(i as usize).copied().unwrap_or(0);
        int = int * 10 + i128::from(d);
    }
    let rest = if int_len >= 0 {
        &digits[(int_len.min(len)) as usize..]
    } else {
        &[]
    };
    let half = match (int_len >= 0, rest.first()) {
        (false, _) | (true, None) => Ordering::Less,
        (true, Some(&d)) if d != 5 => d.cmp(&5),
        (true, Some(_)) if rest[1..].iter().any(|d| *d != 0) => Ordering::Greater,
        (true, Some(_)) => Ordering::Equal,
    };
    if half == Ordering::Greater || (half == Ordering::Equal && int % 2 == 1) {
        int += 1;
    }
    let value = if negative { -int } else { int };
    i64::try_from(value).map_err(|_| ParseFxError::OutOfRange)
}

fn scale_digits(scale: i64) -> (bool, Vec<u8>) {
    let digits = scale
        .unsigned_abs()
        .to_string()
        .bytes()
        .map(|b| b - b'0')
        .collect();
    (scale < 0, digits)
}

/// Exact decimal text times `scale`, rounded to the nearest integer, ties to even; never through `f64`. Seconds to
/// microseconds is `decimal_scaled(text, 1_000_000)`.
pub fn decimal_scaled(text: &str, scale: i64) -> Result<i64, ParseFxError> {
    let x = parse(text)?;
    let (neg, s) = scale_digits(scale);
    round(x.negative != neg, &mul_digits(&x.digits, &s), x.exp)
}

/// The exact product of two decimal texts times `scale`, rounded once to the nearest integer, ties to even.
pub fn decimal_product_scaled(a: &str, b: &str, scale: i64) -> Result<i64, ParseFxError> {
    let (x, y) = (parse(a)?, parse(b)?);
    let (neg, s) = scale_digits(scale);
    let digits = mul_digits(&mul_digits(&x.digits, &y.digits), &s);
    round(x.negative ^ y.negative ^ neg, &digits, x.exp + y.exp)
}

impl Fx {
    /// Exact decimal text (`-12.5`, `3e-2`, `1.25E+3`) to the nearest `Fx`, ties to even; never through `f64`.
    /// Errors on any other text and on values outside `Fx`'s range.
    pub fn from_decimal(text: &str) -> Result<Fx, ParseFxError> {
        let raw = decimal_scaled(text, 65536)?;
        i32::try_from(raw)
            .map(Fx)
            .map_err(|_| ParseFxError::OutOfRange)
    }
}
