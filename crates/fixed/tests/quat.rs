use fixed::{Angle, Fx, QuatFx, Vec3Fx};

#[test]
fn quat_canonicalizes_antipodal_and_zero_w_ties() {
    let q1 = QuatFx::from_q30_normalized(0, 0, 0, -QuatFx::ONE_Q30);
    assert_eq!(q1, QuatFx::IDENTITY);
    let half_x_pos = QuatFx::from_q30_normalized(QuatFx::ONE_Q30, 0, 0, 0);
    let half_x_neg = QuatFx::from_q30_normalized(-QuatFx::ONE_Q30, 0, 0, 0);
    assert_eq!(half_x_pos, half_x_neg);
    let turned = QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(37));
    assert_eq!(
        QuatFx::from_q30_exact(turned.components_q30()),
        Some(turned)
    );
    assert_eq!(QuatFx::from_q30_exact([0, 0, 0, -QuatFx::ONE_Q30]), None);
    assert_eq!(QuatFx::from_q30_exact([0, 0, 0, 0]), None);
    assert!(half_x_pos.x_q30() > 0);
    // Small unscaled components must pre-shift before isqrt_u128 so unit norm holds within 2 Q30 ulps.
    let small = QuatFx::from_q30_normalized(1, 1, 0, 0);
    let norm_sq: i128 = small
        .components_q30()
        .into_iter()
        .map(|c| i128::from(c).pow(2))
        .sum();
    assert!((norm_sq - (1i128 << 60)).abs() <= (1i128 << 32));
}

#[test]
fn axis_angle_and_look_rotation_follow_right_handed_neg_z_forward() {
    let turn_left = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::QUARTER_TURN);
    let f = turn_left.rotate(Vec3Fx::NEG_Z);
    assert!((f.x.raw() + Fx::ONE.raw()).abs() <= 4);
    assert!(f.z.raw().abs() <= 4);
}

#[test]
fn look_rotation_handles_parallel_up_and_opposite_forward() {
    // Looking straight +Z (180 deg from rest -Z) must turn around +Y without collapsing to zero.
    let back = QuatFx::look_rotation(Vec3Fx::Z, Vec3Fx::Y);
    let r = back.rotate(Vec3Fx::NEG_Z);
    assert!((r.z.raw() - Fx::ONE.raw()).abs() <= 8);
    // Looking straight up (+Y) with parallel up (+Y) must pick a valid fallback up and stay unit-length.
    let up_q = QuatFx::look_rotation(Vec3Fx::Y, Vec3Fx::Y);
    let r_up = up_q.rotate(Vec3Fx::NEG_Z);
    assert!((r_up.y.raw() - Fx::ONE.raw()).abs() <= 8);
}

#[test]
fn quat_ypr_mul_conjugate_and_dot_q30() {
    assert_eq!(QuatFx::default(), QuatFx::IDENTITY);
    assert_eq!(
        QuatFx::IDENTITY.dot_q30(QuatFx::IDENTITY),
        i64::from(QuatFx::ONE_Q30)
    );
    assert_eq!(
        QuatFx::from_axis_angle(Vec3Fx::ZERO, Angle::QUARTER_TURN),
        QuatFx::IDENTITY
    );

    let yaw = Angle::QUARTER_TURN;
    let pitch = Angle::from_degrees(30);
    let roll = Angle::from_degrees(-15);
    let ypr = QuatFx::from_yaw_pitch_roll(yaw, pitch, roll);
    let seq = QuatFx::from_axis_angle(Vec3Fx::Y, yaw)
        * QuatFx::from_axis_angle(Vec3Fx::X, pitch)
        * QuatFx::from_axis_angle(Vec3Fx::Z, roll);
    for (a, b) in ypr.components_q30().into_iter().zip(seq.components_q30()) {
        assert!((a - b).abs() <= 4);
    }

    let v = Vec3Fx::new(Fx::from_int(3), Fx::from_int(-2), Fx::from_int(5));
    let roundtrip = ypr.conjugate() * (ypr * v);
    assert!((roundtrip.x.raw() - v.x.raw()).abs() <= 4);
    assert!((roundtrip.y.raw() - v.y.raw()).abs() <= 4);
    assert!((roundtrip.z.raw() - v.z.raw()).abs() <= 4);

    // 180-degree rotation's conjugate remains in the canonical hemisphere.
    let half_x = QuatFx::from_axis_angle(Vec3Fx::X, Angle::HALF_TURN);
    assert_eq!(half_x.w_q30(), 0);
    assert_eq!(half_x.conjugate(), half_x);
    assert_eq!(
        QuatFx::from_q30_exact(half_x.conjugate().components_q30()),
        Some(half_x)
    );
}
