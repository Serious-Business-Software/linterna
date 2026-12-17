//! Skeletal animation contract test 2: `Angle::atan2` is within 2^12 units of a turn of the exact angle, against a
//! table computed offline with exact arithmetic (`data/atan2.csv`: raw x, raw y, the exact angle rounded to a unit).

use fixed::{Angle, Fx};

const TABLE: &str = include_str!("data/atan2.csv");
const BOUND: i64 = 1 << 12;

#[test]
fn atan2_is_exact_within_its_bound() {
    let mut rows = 0;
    let mut worst = 0;
    for line in TABLE.lines() {
        let cols: Vec<i64> = line
            .split(',')
            .map(|c| c.parse().expect("number"))
            .collect();
        let (x, y, exact) = (cols[0] as i32, cols[1] as i32, cols[2] as u32);
        let got = Angle::atan2(Fx(y), Fx(x));
        let err = Angle(exact).shortest_delta(got).abs();
        assert!(
            err <= BOUND,
            "atan2({y}, {x}) = {} but exact is {exact}",
            got.0
        );
        worst = worst.max(err);
        rows += 1;
    }
    assert_eq!(rows, 10_360);
    assert!(worst > 0, "the table exercises inexact angles");
}

#[test]
fn axes_and_origin_are_exact() {
    let one = Fx::ONE;
    assert_eq!(Angle::atan2(Fx::ZERO, Fx::ZERO), Angle::ZERO);
    assert_eq!(Angle::atan2(Fx::ZERO, one), Angle::ZERO);
    assert_eq!(Angle::atan2(one, Fx::ZERO), Angle::QUARTER_TURN);
    assert_eq!(Angle::atan2(Fx::ZERO, Fx(-1)), Angle::HALF_TURN);
    assert_eq!(Angle::atan2(Fx(-7), Fx::ZERO), Angle::THREE_QUARTER_TURNS);
    assert_eq!(
        Angle::atan2(Fx(i32::MIN), Fx::ZERO),
        Angle::THREE_QUARTER_TURNS
    );
    assert_eq!(Angle::atan2(Fx::ZERO, Fx(i32::MIN)), Angle::HALF_TURN);
}

#[test]
fn extremes_do_not_overflow() {
    let eighth = Angle(1 << 29);
    for (y, x, want) in [
        (i32::MAX, i32::MAX, eighth),
        (i32::MIN, i32::MIN, Angle(5 << 29)),
        (1, 1, eighth),
        (-1, 1, Angle(7 << 29)),
    ] {
        let got = Angle::atan2(Fx(y), Fx(x));
        assert!(
            want.shortest_delta(got).abs() <= BOUND,
            "atan2({y}, {x}) = {got:?}"
        );
    }
}

#[test]
fn acos_is_atan2_of_the_sine() {
    assert_eq!(Fx::ONE.acos_angle(), Angle::ZERO);
    assert_eq!(Fx::ZERO.acos_angle(), Angle::QUARTER_TURN);
    assert_eq!(Fx(-65536).acos_angle(), Angle::HALF_TURN);
    assert_eq!(Fx::from_int(3).acos_angle(), Angle::ZERO, "clamped to 1");
    assert_eq!(
        Fx::from_int(-3).acos_angle(),
        Angle::HALF_TURN,
        "clamped to -1"
    );
    // acos(1/2) is 60 degrees, within the sqrt's precision.
    let sixty = Angle::from_degrees(60);
    assert!(sixty.shortest_delta(Fx(32768).acos_angle()).abs() <= 1 << 16);
}
