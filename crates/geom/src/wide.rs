//! `round_div` of a product too wide for `i128` (fixed rule 1), for mass properties whose exact
//! numerators pass 2^127 before their single rounding.

use crate::GeomError;

/// A 256-bit unsigned value as (high, low) halves.
type Wide = (u128, u128);

fn mul_wide(a: u128, b: u128) -> Wide {
    let mask = u128::from(u64::MAX);
    let (a1, a0, b1, b0) = (a >> 64, a & mask, b >> 64, b & mask);
    let (low, mid1, mid2, high) = (a0 * b0, a0 * b1, a1 * b0, a1 * b1);
    let (mid, mid_carry) = mid1.overflowing_add(mid2);
    let (lo, lo_carry) = low.overflowing_add(mid << 64);
    let hi = high + (mid >> 64) + (u128::from(mid_carry) << 64) + u128::from(lo_carry);
    (hi, lo)
}

fn add_wide(a: Wide, b: u128) -> Wide {
    let (lo, carry) = a.1.overflowing_add(b);
    (a.0 + u128::from(carry), lo)
}

/// `n / d` rounded down, or `None` when the quotient needs more than 127 bits.
fn div_wide(n: Wide, d: u128) -> Option<u128> {
    let (mut rem, mut quotient) = (0u128, 0u128);
    for bit in (0..256).rev() {
        let next = if bit >= 128 {
            n.0 >> (bit - 128)
        } else {
            n.1 >> bit
        } & 1;
        let carry = rem >> 127;
        rem = rem << 1 | next;
        if carry == 1 || rem >= d {
            rem = rem.wrapping_sub(d);
            if bit >= 127 {
                return None;
            }
            quotient |= 1 << bit;
        }
    }
    Some(quotient)
}

/// `a * b / d` rounded by rule 1 (nearest, exact halves toward negative infinity) with the product
/// held exactly in 256 bits. `d` must be positive; `d <= 0` or a result outside `i128` is
/// `OutOfRange`.
pub fn mul_round_div(a: i128, b: i128, d: i128) -> Result<i128, GeomError> {
    if d <= 0 {
        return Err(GeomError::OutOfRange);
    }
    let negative = (a < 0) != (b < 0) && a != 0 && b != 0;
    let magnitude = mul_wide(a.unsigned_abs(), b.unsigned_abs());
    let twice = (magnitude.0 << 1 | magnitude.1 >> 127, magnitude.1 << 1);
    let d = d.unsigned_abs();
    let bottom = d.checked_mul(2).ok_or(GeomError::OutOfRange)?;
    let quotient = if !negative {
        // floor((2m + d - 1) / 2d)
        div_wide(add_wide(twice, d - 1), bottom)
    } else if twice.0 == 0 && twice.1 < d {
        // -2m + d - 1 lies in 0..2d, so the floor is zero.
        Some(0)
    } else {
        // floor((d - 1 - 2m) / 2d) = -ceil((2m - d + 1) / 2d)
        let (lo, borrow) = twice.1.overflowing_sub(d - 1);
        let top = (twice.0 - u128::from(borrow), lo);
        div_wide(add_wide(top, bottom - 1), bottom)
    };
    let quotient = quotient.ok_or(GeomError::OutOfRange)?;
    let value = i128::try_from(quotient).map_err(|_| GeomError::OutOfRange)?;
    Ok(if negative { -value } else { value })
}

/// How `a * b` compares with `c * d`, with both products held exactly.
pub(crate) fn cmp_products(a: i128, b: i128, c: i128, d: i128) -> std::cmp::Ordering {
    let signed = |x: i128, y: i128| {
        let magnitude = mul_wide(x.unsigned_abs(), y.unsigned_abs());
        let negative = (x < 0) != (y < 0) && magnitude != (0, 0);
        (negative, magnitude)
    };
    match (signed(a, b), signed(c, d)) {
        ((false, p), (false, q)) => p.cmp(&q),
        ((true, p), (true, q)) => q.cmp(&p),
        ((negative, _), _) => {
            if negative {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Greater
            }
        }
    }
}
