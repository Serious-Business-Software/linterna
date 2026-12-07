//! Fractions, absolute values, signs, dot products and lengths without raw arithmetic (F-96).

use fixed::{Fx, Vec2Fx};

#[test]
fn ratio_makes_fractions() {
    assert_eq!(Fx::ratio(3, 10), Fx(19_660));
    assert_eq!(Fx::ratio(1, 2), Fx(32_768));
    assert_eq!(Fx::ratio(-3, 2), Fx(-98_304));
    assert_eq!(Fx::ratio(7, 1), Fx::from_int(7));
    assert_eq!(Fx::ratio(5, 0), Fx::from_int(5));
}

#[test]
fn abs_and_signum() {
    assert_eq!(Fx::ratio(-5, 4).abs(), Fx::ratio(5, 4));
    assert_eq!(Fx::ONE.abs(), Fx::ONE);
    assert_eq!(Fx(i32::MIN).abs(), Fx(i32::MIN));
    assert_eq!(Fx::from_int(-3).signum(), -1);
    assert_eq!(Fx::ZERO.signum(), 0);
    assert_eq!(Fx::ratio(1, 100).signum(), 1);
}

#[test]
fn dot_and_length() {
    let a = Vec2Fx::new(Fx::from_int(3), Fx::from_int(4));
    let b = Vec2Fx::new(Fx::from_int(2), Fx::ratio(-1, 2));
    assert_eq!(a.dot(b), Fx::from_int(4));
    assert_eq!(a.dot(a), Fx::from_int(25));
    assert_eq!(a.length(), Fx::from_int(5));
    assert_eq!(Vec2Fx::ZERO.length(), Fx::ZERO);
    let far = Vec2Fx::new(Fx(i32::MAX), Fx(i32::MAX));
    assert_eq!(far.length(), Fx(i32::MAX));
}
