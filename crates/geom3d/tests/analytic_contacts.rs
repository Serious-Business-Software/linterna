use fixed::{Angle, Fx, QuatFx, Vec3Fx};
use geom3d::{Convex3, capsule_vs_sphere, obb_vs_obb_sat, sphere_vs_obb, sphere_vs_sphere};

#[test]
fn sphere_and_rotated_obb_contacts_report_exact_penetration() {
    let c = sphere_vs_obb(
        Vec3Fx::new(Fx::from_int(2), Fx::ZERO, Fx::ZERO),
        Fx::ratio(3, 4),
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
        Vec3Fx::splat(Fx::ratio(3, 2)),
    )
    .expect("touching penetration 0.25");
    assert_eq!(c.depth, Fx::ratio(1, 4));
    assert_eq!(c.normal, Vec3Fx::X);
    assert_eq!(c.point_a, Vec3Fx::new(Fx::ratio(5, 4), Fx::ZERO, Fx::ZERO));
    assert_eq!(c.point_b, Vec3Fx::new(Fx::ratio(3, 2), Fx::ZERO, Fx::ZERO));

    // Inside OBB center falls back deterministically to shallowest face exit (+Y).
    let deep = sphere_vs_obb(
        Vec3Fx::new(Fx::ZERO, Fx::ratio(1, 2), Fx::ZERO),
        Fx::ratio(1, 2),
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
        Vec3Fx::new(Fx::from_int(2), Fx::ONE, Fx::from_int(2)),
    )
    .expect("deep sphere inside OBB");
    assert_eq!(deep.normal, Vec3Fx::Y);
    assert_eq!(deep.depth, Fx::ONE);

    let ss = sphere_vs_sphere(Vec3Fx::ZERO, Fx::ONE, Vec3Fx::ZERO, Fx::ratio(1, 2))
        .expect("concentric spheres separate along +Y fallback");
    assert_eq!(ss.normal, Vec3Fx::Y);
    assert_eq!(ss.depth, Fx::ratio(3, 2));

    let cap = capsule_vs_sphere(
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
        Fx::ONE,
        Fx::ratio(1, 2),
        Vec3Fx::new(Fx::ZERO, Fx::ratio(7, 4), Fx::ZERO),
        Fx::ratio(1, 2),
    )
    .expect("capsule cap overlaps sphere");
    assert_eq!(cap.normal, Vec3Fx::new(Fx::ZERO, Fx::ONE.neg(), Fx::ZERO));
    assert_eq!(cap.depth, Fx::ratio(1, 4));

    let box_shape = Convex3::Box3 {
        half_extents: Vec3Fx::ONE,
    };
    assert_eq!(
        box_shape.support_point([1 << 30, -(1 << 30), 1 << 30]),
        Vec3Fx::new(Fx::ONE, Fx::ONE.neg(), Fx::ONE)
    );
    assert_eq!(box_shape.local_aabb().max, Vec3Fx::ONE);

    assert!(
        obb_vs_obb_sat(
            Vec3Fx::ZERO,
            QuatFx::IDENTITY,
            Vec3Fx::ONE,
            Vec3Fx::new(Fx::from_int(3), Fx::ZERO, Fx::ZERO),
            QuatFx::IDENTITY,
            Vec3Fx::ONE,
        )
        .is_none()
    );

    let rot_y = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(45));
    let obb = obb_vs_obb_sat(
        Vec3Fx::new(Fx::ratio(23, 10), Fx::ZERO, Fx::ZERO),
        rot_y,
        Vec3Fx::ONE,
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
        Vec3Fx::ONE,
    )
    .expect("45-deg rotated OBB touches axis-aligned OBB at x=2.3");
    assert_eq!(obb.normal, Vec3Fx::X);
    assert!(obb.depth > Fx::ZERO && obb.depth < Fx::ratio(1, 5));
}
