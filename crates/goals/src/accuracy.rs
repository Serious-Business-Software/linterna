//! The skill layer's accuracy stage (rule 6): axis directions and aims turned by a small error, in fixed point and
//! integers only.

use fixed::{Angle, Fx, Rng};
use game::input::canonical_aim;

/// An error angle in whole degrees from the triangular distribution on `-e..=e`: two uniform draws `a, b` on `0..=e`,
/// angle `a - b`. No draw when `e` is 0.
pub fn error_angle(e: u32, rng: &mut Rng) -> i32 {
    if e == 0 {
        return 0;
    }
    let a = rng.below(e + 1) as i32;
    let b = rng.below(e + 1) as i32;
    a - b
}

/// `axis` (each component `-1..=1`) turned by `degrees` as a unit vector, each component then quantized to `-1`, `0`
/// or `1` at plus or minus one half. If both become 0 the original axis is kept.
pub fn turn_axis(axis: [i8; 2], degrees: i32) -> [i8; 2] {
    let k = match axis[0] != 0 && axis[1] != 0 {
        true => Fx::parse("0.70710678").expect("a valid constant"),
        false => Fx::ONE,
    };
    let [x, y] = axis.map(|v| Fx::from_int(i32::from(v.signum())) * k);
    let (sin, cos) = Angle::from_degrees(degrees).sin_cos();
    let turned = [x * cos - y * sin, x * sin + y * cos];
    let half = Fx(Fx::ONE.raw() / 2);
    let quantized = turned.map(|v| match v {
        v if v >= half => 1,
        v if v <= Fx(-half.raw()) => -1,
        _ => 0,
    });
    match quantized {
        [0, 0] => axis,
        q => q,
    }
}

/// `aim` turned by `degrees` in `i64` with the raw sine and cosine, each component divided by 65536 rounding half
/// away from zero, saturated to `-32767..=32767` and made canonical.
pub fn turn_aim(aim: [i16; 2], degrees: i32) -> Option<[i16; 2]> {
    let (sin, cos) = Angle::from_degrees(degrees).sin_cos();
    let (s, c) = (i64::from(sin.raw()), i64::from(cos.raw()));
    let [x, y] = aim.map(i64::from);
    let turned = [x * c - y * s, x * s + y * c].map(|v| {
        let rounded = (v.abs() + 32768) / 65536 * v.signum();
        rounded.clamp(-32767, 32767) as i16
    });
    canonical_aim(Some(turned))
}
