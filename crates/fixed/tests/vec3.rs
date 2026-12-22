use fixed::{Fx, Sat, Vec3Fx, isqrt_u128};

#[test]
fn right_handed_basis_cross_and_length() {
    assert_eq!(Vec3Fx::X.cross(Vec3Fx::Y), Vec3Fx::Z);
    assert_eq!(
        Vec3Fx::Y.cross(Vec3Fx::X),
        Vec3Fx::new(Fx::ZERO, Fx::ZERO, -Fx::ONE)
    );
    let v = Vec3Fx::new(Fx::from_int(2), Fx::from_int(3), Fx::from_int(6));
    assert_eq!(v.length(), Fx::from_int(7));
    let u = v.normalize_or_zero();
    assert!((u.length().raw() - Fx::ONE.raw()).abs() <= 2);
}

#[test]
fn vec3_extremes_do_not_panic_or_wrap_length() {
    let extreme = Vec3Fx::splat(Fx(i32::MIN));
    assert_eq!(extreme.length(), Fx(i32::MAX));
    let mut sat = Sat::default();
    let c = Vec3Fx::new(Fx(i32::MAX), Fx::ZERO, Fx::ZERO)
        .cross_c(Vec3Fx::new(Fx::ZERO, Fx(i32::MAX), Fx::ZERO), &mut sat);
    assert_eq!(c.z, Fx(i32::MAX));
    assert!(sat.0 >= 1);
    assert_eq!(isqrt_u128(u128::MAX), u64::MAX);
}

#[test]
fn isqrt_u128_exact_and_boundaries() {
    assert_eq!(isqrt_u128(0), 0);
    assert_eq!(isqrt_u128(1), 1);
    assert_eq!(isqrt_u128(3), 1);
    assert_eq!(isqrt_u128(4), 2);
    assert_eq!(isqrt_u128((1u128 << 64) - 1), (1u64 << 32) - 1);
    assert_eq!(isqrt_u128(1u128 << 64), 1u64 << 32);
    assert_eq!(isqrt_u128((1u128 << 120) - 1), (1u64 << 60) - 1);
    assert_eq!(isqrt_u128(1u128 << 120), 1u64 << 60);
    assert_eq!(isqrt_u128(u128::MAX - 1), u64::MAX);
}

#[test]
fn vec3_ops_dot_wide_saturating_and_normalize_q30() {
    assert_eq!(Vec3Fx::ZERO, Vec3Fx::default());
    assert_eq!(Vec3Fx::ONE, Vec3Fx::splat(Fx::ONE));
    assert_eq!(Vec3Fx::NEG_Z, -Vec3Fx::Z);

    let a = Vec3Fx::new(Fx::from_int(1), Fx::from_int(-2), Fx::from_int(3));
    let b = Vec3Fx::new(Fx::from_int(4), Fx::from_int(5), Fx::from_int(-6));
    assert_eq!(
        a + b,
        Vec3Fx::new(Fx::from_int(5), Fx::from_int(3), Fx::from_int(-3))
    );
    assert_eq!(
        a - b,
        Vec3Fx::new(Fx::from_int(-3), Fx::from_int(-7), Fx::from_int(9))
    );
    assert_eq!(
        a * Fx::from_int(2),
        Vec3Fx::new(Fx::from_int(2), Fx::from_int(-4), Fx::from_int(6))
    );
    assert_eq!(a.dot(b), Fx::from_int(-24));

    let mut c = a;
    c += b;
    c -= b;
    c *= Fx::from_int(2);
    assert_eq!(c, a.scale(Fx::from_int(2)));

    // Three i32::MIN * i32::MIN products equal 3 * 2^62, exceeding i64::MAX.
    let extreme = Vec3Fx::splat(Fx(i32::MIN));
    assert_eq!(extreme.dot_wide(extreme), 3i128 << 62);

    assert_eq!(
        Vec3Fx::splat(Fx(i32::MAX)).add_sat(Vec3Fx::ONE),
        Vec3Fx::splat(Fx(i32::MAX))
    );
    assert_eq!(
        Vec3Fx::splat(Fx(i32::MIN)).sub_sat(Vec3Fx::ONE),
        Vec3Fx::splat(Fx(i32::MIN))
    );
    assert_eq!(
        Vec3Fx::splat(Fx(i32::MAX)).scale_sat(Fx::from_int(2)),
        Vec3Fx::splat(Fx(i32::MAX))
    );

    assert_eq!(Vec3Fx::ZERO.normalize_or_zero(), Vec3Fx::ZERO);
    assert_eq!(Vec3Fx::ZERO.normalize_q30(), None);
    assert_eq!(Vec3Fx::Y.normalize_q30(), Some([0, 1 << 30, 0]));

    let small_q30 = Vec3Fx::new(Fx(1), Fx(1), Fx::ZERO)
        .normalize_q30()
        .expect("non-zero");
    let norm_sq: i128 = small_q30.into_iter().map(|v| i128::from(v).pow(2)).sum();
    assert!((norm_sq - (1i128 << 60)).abs() <= (1i128 << 32));
}
