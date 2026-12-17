//! Skeletal animation contract test 3 (rule 3, rule 7): exact decimals and saturating arithmetic.

use fixed::{Fx, ParseFxError, Sat, decimal_product_scaled, decimal_scaled};

#[test]
fn decimals_are_exact() {
    assert_eq!(decimal_scaled("1.5", 65536), Ok(98_304));
    assert_eq!(decimal_scaled("-12.5", 65536), Ok(-819_200));
    assert_eq!(decimal_scaled("3e-2", 1_000_000), Ok(30_000));
    assert_eq!(decimal_scaled("1.25E+3", 1), Ok(1_250));
    assert_eq!(decimal_scaled("0.0166667", 1_000_000), Ok(16_667));
    assert_eq!(decimal_scaled("1", 65535), Ok(65_535));
    assert_eq!(decimal_scaled("0", 65535), Ok(0));
    assert_eq!(decimal_scaled("-0", 65536), Ok(0));
    assert_eq!(decimal_scaled("1e-999999999999", 65536), Ok(0));
    assert_eq!(decimal_scaled("0e999999", 65536), Ok(0));
    let long_zeros = format!("1.{}", "0".repeat(80));
    assert_eq!(decimal_scaled(&long_zeros, 7), Ok(7));
    assert_eq!(
        decimal_scaled("12345678901234567890e-10", 1),
        Ok(1_234_567_890)
    );
}

#[test]
fn rounding_is_to_nearest_ties_to_even() {
    assert_eq!(decimal_scaled("0.5", 1), Ok(0));
    assert_eq!(decimal_scaled("1.5", 1), Ok(2));
    assert_eq!(decimal_scaled("2.5", 1), Ok(2));
    assert_eq!(decimal_scaled("-2.5", 1), Ok(-2));
    assert_eq!(decimal_scaled("-3.5", 1), Ok(-4));
    assert_eq!(decimal_scaled("2.5000001", 1), Ok(3));
    assert_eq!(decimal_scaled("2.4999999", 1), Ok(2));
    assert_eq!(decimal_scaled("0.5", 65535), Ok(32_768));
    // Half and one and a half raw units.
    assert_eq!(Fx::from_decimal("0.00000762939453125"), Ok(Fx(0)));
    assert_eq!(Fx::from_decimal("0.00002288818359375"), Ok(Fx(2)));
    assert_eq!(Fx::from_decimal("0.00002288818359374"), Ok(Fx(1)));
}

#[test]
fn extremes_of_fx_and_i64() {
    assert_eq!(Fx::from_decimal("32767.9999847412109375"), Ok(Fx(i32::MAX)));
    assert_eq!(Fx::from_decimal("-32768"), Ok(Fx(i32::MIN)));
    assert_eq!(Fx::from_decimal("32768"), Err(ParseFxError::OutOfRange));
    assert_eq!(Fx::from_decimal("1e10"), Err(ParseFxError::OutOfRange));
    assert_eq!(decimal_scaled("9223372036854775807", 1), Ok(i64::MAX));
    assert_eq!(decimal_scaled("-9223372036854775808", 1), Ok(i64::MIN));
    assert_eq!(
        decimal_scaled("9223372036854775808", 1),
        Err(ParseFxError::OutOfRange)
    );
    assert_eq!(decimal_scaled("1e999999", 1), Err(ParseFxError::OutOfRange));
    assert_eq!(
        decimal_scaled(&"7".repeat(70), 1),
        Err(ParseFxError::OutOfRange)
    );
}

#[test]
fn refusals_name_the_problem() {
    assert_eq!(Fx::from_decimal("abc"), Err(ParseFxError::InvalidChar('a')));
    assert_eq!(
        Fx::from_decimal("1.2.3"),
        Err(ParseFxError::InvalidChar('.'))
    );
    assert_eq!(Fx::from_decimal("+1"), Err(ParseFxError::InvalidChar('+')));
    assert_eq!(Fx::from_decimal("1x"), Err(ParseFxError::InvalidChar('x')));
    for empty in ["", "-", "1.", ".5", "1e", "1e+", "e5"] {
        assert_eq!(
            Fx::from_decimal(empty),
            Err(ParseFxError::Empty),
            "{empty:?}"
        );
    }
}

#[test]
fn products_round_once() {
    assert_eq!(decimal_product_scaled("0.05", "120", 65536), Ok(393_216));
    assert_eq!(decimal_product_scaled("0.1", "0.1", 100), Ok(1));
    assert_eq!(decimal_product_scaled("0.3333", "3", 1), Ok(1));
    assert_eq!(decimal_product_scaled("1.25", "0.2", 65536), Ok(16_384));
    assert_eq!(decimal_product_scaled("-1.5", "-1", 1), Ok(2));
    assert_eq!(decimal_product_scaled("-2.5", "1", 1), Ok(-2));
    // Rounding each factor first would give 0 * 3 here.
    assert_eq!(decimal_product_scaled("0.4", "3", 1), Ok(1));
    assert_eq!(
        decimal_product_scaled("x", "1", 1),
        Err(ParseFxError::InvalidChar('x'))
    );
}

#[test]
fn saturating_operations_clamp_and_count() {
    let (max, min) = (Fx(i32::MAX), Fx(i32::MIN));
    assert_eq!(max.add_sat(Fx(1)), max);
    assert_eq!(min.sub_sat(Fx(1)), min);
    assert_eq!(Fx(5).add_sat(Fx(-7)), Fx(-2));
    assert_eq!(Fx::from_int(200).mul_sat(Fx::from_int(200)), max);
    assert_eq!(Fx::from_int(-200).mul_sat(Fx::from_int(200)), min);
    assert_eq!(Fx(-1).mul_sat(Fx(1)), Fx(-1), "multiplication floors");
    assert_eq!(Fx::from_int(3).mul_sat(Fx::from_int(-2)), Fx::from_int(-6));
    assert_eq!(Fx(-1).div_sat(Fx::from_int(2)), Fx(-1), "division floors");
    assert_eq!(Fx::from_int(-1).div_sat(Fx::from_int(3)), Fx(-21_846));
    assert_eq!(Fx::from_int(1).div_sat(Fx::from_int(3)), Fx(21_845));
    assert_eq!(Fx::from_int(7).div_sat(Fx::ZERO), max);
    assert_eq!(Fx::from_int(-7).div_sat(Fx::ZERO), min);
    assert_eq!(Fx::ZERO.div_sat(Fx::ZERO), Fx::ZERO);
    assert_eq!(Fx::from_int(30000).div_sat(Fx(1)), max);
    assert_eq!(min.div_sat(Fx(-65536)), max);

    let mut sat = Sat::default();
    assert_eq!(Fx(1).add_sat_c(Fx(2), &mut sat), Fx(3));
    assert_eq!(sat, Sat(0));
    max.add_sat_c(max, &mut sat);
    min.sub_sat_c(max, &mut sat);
    Fx::from_int(300).mul_sat_c(Fx::from_int(300), &mut sat);
    Fx::ONE.div_sat_c(Fx::ZERO, &mut sat);
    Fx::ZERO.div_sat_c(Fx::ZERO, &mut sat);
    assert_eq!(sat, Sat(4));
}
