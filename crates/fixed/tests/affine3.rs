use fixed::{Affine3, Angle, Fx, QuatFx, Sat, Vec3Fx};

#[test]
fn affine3_trs_composition_and_inverse_roundtrip() {
    let parent = Affine3::from_trs(
        Vec3Fx::new(Fx::from_int(10), Fx::from_int(2), Fx::from_int(-4)),
        QuatFx::from_axis_angle(Vec3Fx::Y, Angle::QUARTER_TURN),
        Vec3Fx::splat(Fx::from_int(2)),
    );
    let child = Affine3::from_trs(
        Vec3Fx::new(Fx::from_int(1), Fx::ZERO, Fx::from_int(-3)),
        QuatFx::IDENTITY,
        Vec3Fx::ONE,
    );
    let world = parent.then(child);
    let p = Vec3Fx::new(Fx::ratio(3, 2), Fx::from_int(4), Fx::from_int(-1));
    assert_eq!(world.apply(p), parent.apply(child.apply(p)));
    let inv = parent.inverse().expect("invertible");
    let back = inv.apply(parent.apply(p));
    assert!((back.x.raw() - p.x.raw()).abs() <= 8);
    assert!((back.y.raw() - p.y.raw()).abs() <= 8);
    assert!((back.z.raw() - p.z.raw()).abs() <= 8);
}

#[test]
fn affine3_singular_returns_none_and_overflow_saturates() {
    let flat = Affine3::from_trs(
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
        Vec3Fx::new(Fx::ONE, Fx::ZERO, Fx::ONE),
    );
    assert!(flat.inverse().is_none());
    let mut sat = Sat::default();
    let huge = Affine3::from_trs(
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
        Vec3Fx::splat(Fx::from_int(1000)),
    );
    let _ = huge.then_c(huge, &mut sat);
    assert!(sat.0 > 0);
}

#[test]
fn affine3_apply_vector_and_identity_det() {
    assert_eq!(Affine3::default(), Affine3::IDENTITY);
    assert_eq!(Affine3::IDENTITY.det_raw(), 1i128 << 48);
    assert_eq!(Affine3::IDENTITY.inverse(), Some(Affine3::IDENTITY));

    let t = Affine3::from_trs(
        Vec3Fx::new(Fx::from_int(100), Fx::from_int(-50), Fx::from_int(25)),
        QuatFx::from_axis_angle(Vec3Fx::Y, Angle::QUARTER_TURN),
        Vec3Fx::new(Fx::from_int(2), Fx::from_int(3), Fx::from_int(4)),
    );
    // apply_vector ignores translation while rotating + scaling.
    let v = t.apply_vector(Vec3Fx::NEG_Z);
    assert!((v.x.raw() + Fx::from_int(4).raw()).abs() <= 8);
    assert!(v.y.raw().abs() <= 8);
    assert!(v.z.raw().abs() <= 8);
    assert_ne!(t.apply(Vec3Fx::NEG_Z), v);

    let mut sat = Sat::default();
    let min_x = Affine3::from_trs_c(
        Vec3Fx::ZERO,
        QuatFx::from_axis_angle(Vec3Fx::Y, Angle::HALF_TURN),
        Vec3Fx::new(Fx(i32::MIN), Fx::ONE, Fx::ONE),
        &mut sat,
    );
    assert_eq!(min_x.cols[0].x, Fx(i32::MAX));
    assert!(sat.0 >= 1);
}
