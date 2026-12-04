//! Binary angles: a full turn wraps at 2^32 and shortest deltas cross zero by the short way.

use fixed::Angle;

#[test]
fn a_binary_angle_wraps_at_one_full_turn() {
    assert_eq!(Angle::ZERO.bits(), 0);
    assert_eq!(Angle::QUARTER_TURN.bits(), 1 << 30);
    assert_eq!(Angle::HALF_TURN.bits(), 1 << 31);
    assert_eq!(Angle::from_bits(1234).bits(), 1234);
    assert_eq!(
        Angle::from_bits(u32::MAX).wrapping_add(Angle(1)),
        Angle::ZERO
    );
    assert_eq!(
        Angle::ZERO.wrapping_sub(Angle(1)),
        Angle::from_bits(u32::MAX)
    );
    assert_eq!(Angle::QUARTER_TURN.neg(), Angle::THREE_QUARTER_TURNS);
}

#[test]
fn shortest_delta_crosses_zero_by_the_short_way() {
    let near_max = Angle::from_bits(u32::MAX - 35);
    assert_eq!(near_max.shortest_delta(Angle(10)), 46);
    assert_eq!(Angle(10).shortest_delta(near_max), -46);
    assert_eq!(Angle::ZERO.shortest_delta(Angle::ZERO), 0);
    assert_eq!(
        Angle::ZERO.shortest_delta(Angle::HALF_TURN),
        i32::MIN as i64
    );
}
