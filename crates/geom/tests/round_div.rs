//! Fixed rule 1 of the shapes and maps contract: the one rounding every new kernel uses.

use geom::{GeomError, round_div};

#[test]
fn round_div_rounds_halves_down_and_checks_overflow() {
    // Exact halves of both signs go toward negative infinity.
    assert_eq!(round_div(1, 2), Ok(0));
    assert_eq!(round_div(3, 2), Ok(1));
    assert_eq!(round_div(5, 2), Ok(2));
    assert_eq!(round_div(-1, 2), Ok(-1));
    assert_eq!(round_div(-3, 2), Ok(-2));
    assert_eq!(round_div(-5, 2), Ok(-3));
    assert_eq!(round_div(7, 14), Ok(0));
    assert_eq!(round_div(-7, 14), Ok(-1));
    // Everything else goes to the nearest integer.
    assert_eq!(round_div(10, 3), Ok(3));
    assert_eq!(round_div(11, 3), Ok(4));
    assert_eq!(round_div(-10, 3), Ok(-3));
    assert_eq!(round_div(-11, 3), Ok(-4));
    assert_eq!(round_div(0, 7), Ok(0));
    assert_eq!(round_div(6, 4), Ok(1));
    assert_eq!(round_div(7, 4), Ok(2));
    // d = 1 is the identity.
    for n in [-1_000_000_007, -1, 0, 1, 42, i128::from(i64::MAX)] {
        assert_eq!(round_div(n, 1), Ok(n));
    }
    // Only a positive denominator is accepted.
    assert_eq!(round_div(5, 0), Err(GeomError::OutOfRange));
    assert_eq!(round_div(5, -2), Err(GeomError::OutOfRange));
    // A caller with a signed denominator negates both values first: 5 / -2 = -2.5, which rounds to -3.
    let (n, d) = (5i128, -2i128);
    let (n, d) = if d < 0 {
        (n.checked_neg().unwrap(), d.checked_neg().unwrap())
    } else {
        (n, d)
    };
    assert_eq!(round_div(n, d), Ok(-3));
    // Overflow in 2n, 2n + d - 1 or 2d is an error, never a wrap.
    assert_eq!(round_div(i128::MAX, 3), Err(GeomError::OutOfRange));
    assert_eq!(round_div(i128::MIN, 3), Err(GeomError::OutOfRange));
    assert_eq!(round_div(i128::MAX / 2, 3), Err(GeomError::OutOfRange));
    assert_eq!(round_div(1, i128::MAX), Err(GeomError::OutOfRange));
    assert_eq!(round_div(i128::MAX / 4, i128::MAX / 2), Ok(0));
    assert_eq!(round_div(-(i128::MAX / 4), i128::MAX / 2), Ok(0));
}
