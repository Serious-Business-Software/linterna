//! Pure-integer IEEE-754 binary32 decoders (ties-to-even, zero float instructions or literals).

use crate::fx::Fx;
use crate::quat::QuatFx;
use crate::vec3::Vec3Fx;
use core::fmt;

/// Why an IEEE-754 binary32 bit pattern could not be decoded into fixed-point range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ieee754Error {
    Nan,
    Infinite,
    OutOfRange,
}

impl fmt::Display for Ieee754Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Ieee754Error::Nan => write!(f, "non-finite IEEE-754 NaN"),
            Ieee754Error::Infinite => write!(f, "non-finite IEEE-754 infinity"),
            Ieee754Error::OutOfRange => write!(f, "IEEE-754 value out of fixed-point range"),
        }
    }
}

impl core::error::Error for Ieee754Error {}

fn unpack_binary32_bits(bits: u32) -> Result<Option<(u32, u64, i32)>, Ieee754Error> {
    let sign = bits >> 31;
    let exp = ((bits >> 23) & 0xFF) as i32;
    let frac = bits & 0x7F_FFFF;
    if exp == 0xFF {
        return Err(if frac == 0 {
            Ieee754Error::Infinite
        } else {
            Ieee754Error::Nan
        });
    }
    if exp == 0 && frac == 0 {
        return Ok(None);
    }
    let (sig, binary_exp) = if exp == 0 {
        (u64::from(frac), -149)
    } else {
        (u64::from((1u32 << 23) | frac), (exp - 127) - 23)
    };
    Ok(Some((sign, sig, binary_exp)))
}

fn decode_fixed(bits: u32, frac_bits: i32) -> Result<i32, Ieee754Error> {
    let Some((sign, sig, binary_exp)) = unpack_binary32_bits(bits)? else {
        return Ok(0);
    };
    let shift = binary_exp + frac_bits;
    let max_mag: u64 = if sign == 0 {
        i32::MAX as u64
    } else {
        1u64 << 31
    };
    let mag = if shift >= 0 {
        let s = shift as u32;
        if s > 31 {
            return Err(Ieee754Error::OutOfRange);
        }
        sig << s
    } else {
        let r = (-shift) as u32;
        if r > 25 {
            0
        } else {
            let q = sig >> r;
            let half = 1u64 << (r - 1);
            let rem = sig & ((1u64 << r) - 1);
            let round_up = rem > half || (rem == half && (q & 1) == 1);
            q + u64::from(round_up)
        }
    };
    if mag > max_mag {
        return Err(Ieee754Error::OutOfRange);
    }
    if sign == 0 {
        Ok(mag as i32)
    } else if mag == (1u64 << 31) {
        Ok(i32::MIN)
    } else {
        Ok(-(mag as i32))
    }
}

/// Decodes IEEE-754 binary32 bits to Q16.16 `Fx` with round-to-nearest, ties-to-even.
pub fn ieee754_u32_to_fx(bits: u32) -> Result<Fx, Ieee754Error> {
    decode_fixed(bits, 16).map(Fx)
}

/// Decodes IEEE-754 binary32 bits to Q2.30 `i32` (`[-2, 2)`) with round-to-nearest, ties-to-even.
pub fn ieee754_u32_to_q30(bits: u32) -> Result<i32, Ieee754Error> {
    decode_fixed(bits, 30)
}

/// Decodes non-negative IEEE-754 binary32 seconds to whole microseconds (ties-to-even).
pub fn ieee754_u32_to_micros(bits: u32) -> Result<u64, Ieee754Error> {
    let Some((sign, sig, binary_exp)) = unpack_binary32_bits(bits)? else {
        return Ok(0);
    };
    if sign == 1 {
        return Err(Ieee754Error::OutOfRange);
    }
    let num = u128::from(sig) * 1_000_000u128;
    let micros = if binary_exp >= 0 {
        let s = binary_exp as u32;
        if s >= 64 {
            return Err(Ieee754Error::OutOfRange);
        }
        num << s
    } else {
        let r = (-binary_exp) as u32;
        if r > 45 {
            0
        } else {
            let q = num >> r;
            let half = 1u128 << (r - 1);
            let rem = num & ((1u128 << r) - 1);
            let round_up = rem > half || (rem == half && (q & 1) == 1);
            q + u128::from(round_up)
        }
    };
    u64::try_from(micros).map_err(|_| Ieee754Error::OutOfRange)
}

/// Decodes 12 little-endian bytes (`[x, y, z]` IEEE-754 binary32) into `Vec3Fx`.
pub fn ieee754_le_vec3(bytes: [u8; 12]) -> Result<Vec3Fx, Ieee754Error> {
    let read = |start: usize| {
        u32::from_le_bytes([
            bytes[start],
            bytes[start + 1],
            bytes[start + 2],
            bytes[start + 3],
        ])
    };
    Ok(Vec3Fx::new(
        ieee754_u32_to_fx(read(0))?,
        ieee754_u32_to_fx(read(4))?,
        ieee754_u32_to_fx(read(8))?,
    ))
}

/// Decodes 16 little-endian bytes (`[x, y, z, w]` glTF order IEEE-754 binary32) into normalized `QuatFx`.
pub fn ieee754_le_quat(bytes: [u8; 16]) -> Result<QuatFx, Ieee754Error> {
    let read = |start: usize| {
        u32::from_le_bytes([
            bytes[start],
            bytes[start + 1],
            bytes[start + 2],
            bytes[start + 3],
        ])
    };
    Ok(QuatFx::from_q30_normalized(
        ieee754_u32_to_q30(read(0))?,
        ieee754_u32_to_q30(read(4))?,
        ieee754_u32_to_q30(read(8))?,
        ieee754_u32_to_q30(read(12))?,
    ))
}
