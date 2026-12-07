//! Angles have sine, cosine and a unit vector, in integer arithmetic only, so games need not copy a series
//! (F-84).

use fixed::{Angle, Fx, Vec2Fx};

fn near(a: Fx, b: Fx, raw: i32) -> bool {
    (a.raw() - b.raw()).abs() <= raw
}

fn fx(v: &str) -> Fx {
    Fx::parse(v).unwrap()
}

#[test]
fn quarter_turns_are_exact() {
    assert_eq!(Angle::ZERO.sin_cos(), (Fx::ZERO, Fx::ONE));
    assert_eq!(Angle::QUARTER_TURN.sin_cos(), (Fx::ONE, Fx::ZERO));
    assert_eq!(Angle::HALF_TURN.sin_cos(), (Fx::ZERO, -Fx::ONE));
    assert_eq!(Angle::THREE_QUARTER_TURNS.sin_cos(), (-Fx::ONE, Fx::ZERO));
}

#[test]
fn degrees_round_to_the_nearest_unit_and_wrap() {
    assert_eq!(Angle::from_degrees(90), Angle::QUARTER_TURN);
    assert_eq!(Angle::from_degrees(180), Angle::HALF_TURN);
    assert_eq!(Angle::from_degrees(-90), Angle::THREE_QUARTER_TURNS);
    assert_eq!(Angle::from_degrees(450), Angle::QUARTER_TURN);
    assert_eq!(Angle::from_degrees(360), Angle::ZERO);
    assert_eq!(Angle::from_degrees(1).bits(), 11_930_465);
}

#[test]
fn common_angles_are_within_a_few_raw_units() {
    assert!(near(Angle::from_degrees(30).sin(), fx("0.5"), 3));
    assert!(near(Angle::from_degrees(60).cos(), fx("0.5"), 3));
    assert!(near(Angle::from_degrees(45).sin(), fx("0.707106781"), 3));
    assert!(near(Angle::from_degrees(45).cos(), fx("0.707106781"), 3));
    assert!(near(Angle::from_degrees(210).sin(), fx("-0.5"), 3));
    assert!(near(Angle::from_degrees(-60).cos(), fx("0.5"), 3));
}

#[test]
fn every_whole_degree_gives_a_unit_vector() {
    for degrees in 0..360 {
        let v: Vec2Fx = Angle::from_degrees(degrees).to_vec();
        let len_sq = v.length_sq_raw();
        let one = (Fx::ONE.raw() as u64).pow(2);
        assert!(len_sq.abs_diff(one) <= one / 10_000, "{degrees}: {len_sq}");
    }
}
