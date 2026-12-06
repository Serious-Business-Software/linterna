//! Binary angles cover the whole u32 range: 2^32 units make one full turn, and shortest deltas
//! break the half-turn tie clockwise.

use fixed::Angle;

#[test]
fn the_constants_span_a_u32_full_turn() {
    assert_eq!(Angle::ZERO.bits(), 0);
    assert_eq!(Angle::QUARTER_TURN.bits(), 1 << 30);
    assert_eq!(Angle::HALF_TURN.bits(), 1 << 31);
    assert_eq!(Angle::THREE_QUARTER_TURNS.bits(), 3 << 30);
    assert_eq!(Angle::from_bits(u32::MAX).bits(), u32::MAX);
}

#[test]
fn arithmetic_wraps_at_two_to_the_thirty_two() {
    assert_eq!(
        Angle::from_bits(u32::MAX).wrapping_add(Angle(1)),
        Angle::ZERO
    );
    assert_eq!(
        Angle::ZERO.wrapping_sub(Angle(1)),
        Angle::from_bits(u32::MAX)
    );
    assert_eq!(Angle::QUARTER_TURN.neg(), Angle::THREE_QUARTER_TURNS);
    assert_eq!(
        Angle::THREE_QUARTER_TURNS.wrapping_add(Angle::QUARTER_TURN),
        Angle::ZERO
    );
    assert_eq!(Angle::HALF_TURN.wrapping_sub(Angle::HALF_TURN), Angle::ZERO);
}

#[test]
fn shortest_delta_crosses_zero_and_keeps_the_half_turn_tie_clockwise() {
    let near_max = Angle::from_bits(u32::MAX - 35);
    assert_eq!(near_max.shortest_delta(Angle(10)), 46);
    assert_eq!(Angle(10).shortest_delta(near_max), -46);
    assert_eq!(Angle::ZERO.shortest_delta(Angle::ZERO), 0);
    assert_eq!(
        Angle::ZERO.shortest_delta(Angle::HALF_TURN),
        i32::MIN as i64
    );
    assert_eq!(
        Angle::ZERO.shortest_delta(Angle::from_bits((1 << 31) - 1)),
        (1 << 31) - 1
    );
    assert_eq!(
        Angle::ZERO.shortest_delta(Angle::from_bits((1 << 31) + 1)),
        -((1 << 31) - 1)
    );
}
