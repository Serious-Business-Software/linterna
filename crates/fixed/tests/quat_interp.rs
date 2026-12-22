use fixed::{Angle, Fx, QuatFx, Vec3Fx};

#[test]
fn slerp_moves_at_constant_angular_speed() {
    let a = QuatFx::IDENTITY;
    let b = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(120));
    for step in 0..=4 {
        let q = a.slerp(b, Fx::ratio(step, 4));
        let expected = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(30 * step));
        let diff = q.angle_between(expected).to_degrees_fx();
        assert!(diff.abs() <= Fx::ratio(1, 50));
    }
}

#[test]
fn quat_slerp_handles_collinear_and_antipodal_inputs() {
    let q = QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(45));
    assert_eq!(q.slerp(q, Fx::ratio(1, 2)), q);
    // Rounded unit quaternion whose sum of squares exceeds 1 << 60 by 18_184_274 must not underflow 1 << 60 - dot^2.
    let over_unit = QuatFx::from_q30_normalized(759_250_125, 759_250_125, 0, 0);
    assert_eq!(over_unit.angle_between(over_unit), Angle::ZERO);
    assert_eq!(over_unit.slerp(over_unit, Fx::ratio(1, 2)), over_unit);
    // 180-degree 3D rotations (cos_half_q30 == 0, theta_half == 90deg on S^3) must preserve the exact rotation axis of `to`.
    for axis in [Vec3Fx::Y, Vec3Fx::Z] {
        let half = QuatFx::from_axis_angle(axis, Angle::HALF_TURN);
        let mid = QuatFx::IDENTITY.slerp(half, Fx::ratio(1, 2));
        let expected_quarter = QuatFx::from_axis_angle(axis, Angle::QUARTER_TURN);
        assert!(mid.angle_between(expected_quarter).to_degrees_fx() <= Fx::ratio(1, 50));
    }
}

#[test]
fn nlerp_and_angle_between_clamp_and_stay_symmetric() {
    let a = QuatFx::from_axis_angle(Vec3Fx::Z, Angle::from_degrees(15));
    let b = QuatFx::from_axis_angle(Vec3Fx::Z, Angle::from_degrees(105));
    assert_eq!(a.angle_between(b), b.angle_between(a));
    assert!((a.angle_between(b).to_degrees_fx() - Fx::from_int(90)).abs() <= Fx::ratio(1, 50));

    let half_y = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::HALF_TURN);
    assert_eq!(QuatFx::IDENTITY.angle_between(half_y), Angle::HALF_TURN);

    assert_eq!(a.slerp(b, Fx::from_int(-2)), a);
    assert_eq!(a.slerp(b, Fx::from_int(3)), b);
    assert_eq!(a.nlerp(b, Fx::from_int(-1)), a);
    assert_eq!(a.nlerp(b, Fx::from_int(2)), b);

    let mid_n = a.nlerp(b, Fx::ratio(1, 2));
    let expected = QuatFx::from_axis_angle(Vec3Fx::Z, Angle::from_degrees(60));
    assert!(mid_n.angle_between(expected).to_degrees_fx() <= Fx::ratio(1, 50));
}
