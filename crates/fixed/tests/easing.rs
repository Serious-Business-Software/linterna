use fixed::{Ease, Fx, Tween, ease};

const MONOTONIC: [Ease; 7] = [
    Ease::Linear,
    Ease::InQuad,
    Ease::OutQuad,
    Ease::InOutQuad,
    Ease::InCubic,
    Ease::OutCubic,
    Ease::InOutCubic,
];

#[test]
fn easing_clamps_to_exact_endpoints() {
    for kind in MONOTONIC.into_iter().chain([Ease::OutBack]) {
        assert_eq!(ease(kind, Fx::from_int(-2)), Fx::ZERO);
        assert_eq!(ease(kind, Fx::ZERO), Fx::ZERO);
        assert_eq!(ease(kind, Fx::ONE), Fx::ONE);
        assert_eq!(ease(kind, Fx::from_int(2)), Fx::ONE);
    }
}

#[test]
fn in_out_families_are_monotonic_at_every_representable_input() {
    for kind in MONOTONIC {
        let mut previous = Fx::ZERO;
        for raw in 1..=Fx::ONE.raw() {
            let value = ease(kind, Fx(raw));
            assert!(value >= previous, "{kind:?} went backward at {raw}");
            previous = value;
        }
    }
}

#[test]
fn curves_have_distinct_interior_values_and_out_back_overshoots() {
    let values = MONOTONIC.map(|kind| ease(kind, Fx(16_384)).raw());
    assert_eq!(values, [16_384, 4_096, 28_672, 8_192, 1_024, 37_888, 4_096]);
    assert!(ease(Ease::OutBack, Fx(49_152)) > Fx::ONE);
}

#[test]
fn zero_duration_jumps_to_the_end_on_the_start_tick() {
    let tween = Tween {
        from: Fx::ZERO,
        to: Fx::from_int(2),
        start_tick: 10,
        duration_ticks: 0,
        ease: Ease::InQuad,
    };
    assert_eq!(tween.value_at(9), Fx::ZERO);
    assert!(!tween.done(9));
    assert_eq!(tween.value_at(10), Fx::from_int(2));
    assert!(tween.done(10));
}

#[test]
fn sampling_is_deterministic_and_independent_of_order() {
    let tween = Tween {
        from: Fx::from_int(2),
        to: Fx::from_int(6),
        start_tick: 100,
        duration_ticks: 4,
        ease: Ease::InQuad,
    };
    let sample = |tick| (tween.value_at(tick), tween.done(tick));
    let ticks = [99, 100, 102, 103, 104, u64::MAX];
    let expected = [
        (Fx::from_int(2), false),
        (Fx::from_int(2), false),
        (Fx::from_int(3), false),
        (Fx(278_528), false),
        (Fx::from_int(6), true),
        (Fx::from_int(6), true),
    ];
    assert_eq!(ticks.map(sample), expected);
    assert_eq!(ticks.map(sample).into_iter().rev().collect::<Vec<_>>(), {
        ticks.into_iter().rev().map(sample).collect::<Vec<_>>()
    });
}

#[test]
fn wide_values_and_end_ticks_do_not_wrap() {
    let tween = Tween {
        from: Fx(i32::MIN),
        to: Fx(i32::MAX),
        start_tick: u64::MAX - 2,
        duration_ticks: 4,
        ease: Ease::Linear,
    };
    assert_eq!(tween.value_at(u64::MAX), Fx(-1));
    assert!(!tween.done(u64::MAX));
    let overshoot = Tween {
        ease: Ease::OutBack,
        start_tick: 0,
        ..tween
    };
    assert_eq!(overshoot.value_at(3), Fx(i32::MAX));
}
