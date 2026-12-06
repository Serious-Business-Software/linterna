use app::clock::TickClock;
use proptest::prelude::*;

#[test]
fn one_sixtieth_of_a_second_gives_one_tick() {
    let mut c = TickClock::new(60);
    assert_eq!(c.advance(16_666_667).0, 1);
}

#[test]
fn two_half_steps_give_zero_then_one() {
    let mut c = TickClock::new(60);
    assert_eq!(c.advance(8_333_333).0, 0);
    assert_eq!(c.advance(8_333_333).0, 1);
}

#[test]
fn a_one_second_stall_runs_eight_ticks_and_drops_the_backlog() {
    let mut c = TickClock::new(60);
    assert_eq!(c.advance(1_000_000_000).0, 8);
    let (ticks, frac) = c.advance(1);
    assert_eq!(ticks, 0);
    assert!(frac < 0.001);
}

#[test]
fn the_fraction_tracks_the_partial_tick() {
    let mut c = TickClock::new(60);
    let (ticks, frac) = c.advance(8_333_333);
    assert_eq!(ticks, 0);
    assert!((frac - 0.5).abs() < 0.001);
}

proptest! {
    #[test]
    fn the_fraction_is_always_in_zero_to_one(rate in 1u32..=240, steps in proptest::collection::vec(any::<u64>(), 1..20)) {
        let mut c = TickClock::new(rate);
        for s in steps {
            let (ticks, frac) = c.advance(s);
            prop_assert!(ticks <= 8);
            prop_assert!((0.0..1.0).contains(&frac), "fraction {frac}");
        }
    }

    #[test]
    fn the_fraction_stays_below_one_just_under_a_whole_tick(rate in 1u32..=240) {
        let mut c = TickClock::new(rate);
        let step = 1_000_000_000 / u64::from(rate);
        let (ticks, frac) = c.advance(step - 1);
        prop_assert_eq!(ticks, 0);
        prop_assert!(frac < 1.0);
    }
}
