use fixed::Fx;

#[test]
fn mul_floors() {
    assert_eq!(Fx::ONE.mul(Fx::ONE), Fx::ONE);
    assert_eq!(Fx(-1).mul(Fx(1)), Fx(-1));
    assert_eq!(Fx::from_int(3).mul(Fx(32768)), Fx(98304));
}

#[test]
fn div_truncates_and_zero_returns_dividend() {
    assert_eq!(Fx::ONE.div(Fx::from_int(2)), Fx(32768));
    assert_eq!(Fx::ONE.neg().div(Fx::from_int(2)), Fx(-32768));
    assert_eq!(Fx(1).div(Fx::from_int(3)), Fx(0));
    assert_eq!(Fx::from_int(5).div(Fx::ZERO), Fx::from_int(5));
}

#[test]
fn parse_exact() {
    assert_eq!(Fx::parse("0.5"), Ok(Fx(32768)));
    assert_eq!(Fx::parse("1.25"), Ok(Fx(81920)));
    assert_eq!(Fx::parse("-1.5"), Ok(Fx(-98304)));
    assert_eq!(Fx::parse("3"), Ok(Fx(196608)));
    assert_eq!(Fx::parse("0.00001"), Ok(Fx(0)));
    assert_eq!(Fx::parse("32767.99999"), Ok(Fx(i32::MAX)));
}

#[test]
fn parse_rejects() {
    assert!(Fx::parse("").is_err());
    assert!(Fx::parse("1e3").is_err());
    assert!(Fx::parse("32768").is_err());
    assert!(Fx::parse("1.").is_err());
    assert!(Fx::parse(".5").is_err());
    assert!(Fx::parse("--1").is_err());
}
