use fixed::{Fx, Vec2Fx, isqrt_u64};

#[test]
fn isqrt() {
    for (x, r) in [
        (0u64, 0u32),
        (1, 1),
        (3, 1),
        (4, 2),
        (8589934592, 92681),
        (u64::MAX, 4294967295),
    ] {
        assert_eq!(isqrt_u64(x), r);
    }
}

#[test]
fn fx_sqrt() {
    assert_eq!(Fx::from_int(4).sqrt(), Fx::from_int(2));
    assert_eq!(Fx::from_int(2).sqrt(), Fx(92681));
    assert_eq!(Fx::from_int(-4).sqrt(), Fx::ZERO);
}

#[test]
fn normalize() {
    let v = Vec2Fx::new(Fx::from_int(3), Fx::from_int(4));
    assert_eq!(v.length_raw(), 5 * 65536);
    assert_eq!(v.normalize_or_zero(), Vec2Fx::new(Fx(39321), Fx(52428)));
    assert_eq!(
        Vec2Fx::new(Fx::from_int(-3), Fx::from_int(4))
            .normalize_or_zero()
            .x,
        Fx(-39321)
    );
    assert_eq!(Vec2Fx::ZERO.normalize_or_zero(), Vec2Fx::ZERO);
}

proptest::proptest! {
    #[test]
    fn isqrt_is_floor(x: u64) {
        let r = isqrt_u64(x) as u128;
        proptest::prop_assert!(r * r <= x as u128 && (r + 1) * (r + 1) > x as u128);
    }
}
