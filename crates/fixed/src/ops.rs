//! Integer operations with exact WGSL semantics, so the CPU and GPU simulations agree bit for bit.

/// Wrapping addition.
pub const fn add(a: i32, b: i32) -> i32 {
    a.wrapping_add(b)
}

/// Wrapping subtraction.
pub const fn sub(a: i32, b: i32) -> i32 {
    a.wrapping_sub(b)
}

/// Wrapping multiplication (low 32 bits of the product).
pub const fn mul(a: i32, b: i32) -> i32 {
    a.wrapping_mul(b)
}

/// Division truncating toward zero. A zero divisor returns the dividend, and `MIN / -1` returns `MIN`.
pub const fn div(a: i32, b: i32) -> i32 {
    if b == 0 { a } else { a.wrapping_div(b) }
}

/// Remainder with the sign of the dividend. A zero divisor gives `0`, and `MIN % -1` gives `0`.
pub const fn rem(a: i32, b: i32) -> i32 {
    if b == 0 { 0 } else { a.wrapping_rem(b) }
}

/// Left shift with the shift amount masked to 5 bits.
pub const fn shl(a: i32, s: u32) -> i32 {
    a.wrapping_shl(s)
}

/// Arithmetic right shift with the shift amount masked to 5 bits.
pub const fn shr(a: i32, s: u32) -> i32 {
    a.wrapping_shr(s)
}

/// Logical right shift of an unsigned value with the shift amount masked to 5 bits.
pub const fn shr_u(a: u32, s: u32) -> u32 {
    a.wrapping_shr(s)
}
