use fixed::{Angle, Fx, QuatFx, Vec3Fx};
use geom3d::{CAST3_STEP_BUDGET, Convex3, TriMesh3, cast_against_trimesh3, cast_convex3};

#[test]
fn cast_convex3_stops_at_exact_first_time_of_impact() {
    assert_eq!(CAST3_STEP_BUDGET, 32);

    let sphere = Convex3::Sphere { radius: Fx::ONE };
    let wall = Convex3::Box3 {
        half_extents: Vec3Fx::new(Fx::from_int(4), Fx::from_int(4), Fx::ONE),
    };
    let hit = cast_convex3(
        &sphere,
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
        Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-10)),
        &wall,
        Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-7)),
        QuatFx::IDENTITY,
    )
    .expect("hits front of wall at z = -6, sphere center z = -5 -> fraction 0.5");
    assert!((hit.fraction.raw() - Fx::ratio(1, 2).raw()).abs() <= 16);
    assert_eq!(hit.normal, Vec3Fx::Z);

    // Fast bullet anti-tunneling across thin 0.2m wall.
    let bullet = Convex3::Sphere {
        radius: Fx::ratio(1, 10),
    };
    let thin_wall = Convex3::Box3 {
        half_extents: Vec3Fx::new(Fx::from_int(4), Fx::from_int(4), Fx::ratio(1, 10)),
    };
    let fast = cast_convex3(
        &bullet,
        Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(2)),
        QuatFx::IDENTITY,
        Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-10)),
        &thin_wall,
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
    )
    .expect("fast sweep must catch thin 0.2m wall without tunneling");
    assert!(fast.fraction > Fx::ZERO && fast.fraction < Fx::ratio(1, 4));
    assert_eq!(fast.normal, Vec3Fx::Z);

    // Initial overlap returns fraction == 0, miss returns None.
    let overlap = cast_convex3(
        &sphere,
        Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-7)),
        QuatFx::IDENTITY,
        Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-5)),
        &wall,
        Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-7)),
        QuatFx::IDENTITY,
    )
    .expect("initial overlap returns fraction 0");
    assert_eq!(overlap.fraction, Fx::ZERO);

    let miss = cast_convex3(
        &sphere,
        Vec3Fx::new(Fx::from_int(10), Fx::ZERO, Fx::ZERO),
        QuatFx::IDENTITY,
        Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-10)),
        &wall,
        Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-7)),
        QuatFx::IDENTITY,
    );
    assert!(miss.is_none());

    // Rotated box cast against TriMesh3 floor stops on impact with +Y normal.
    let floor = TriMesh3::build(
        vec![
            Vec3Fx::new(Fx::from_int(-4), Fx::ZERO, Fx::from_int(-4)),
            Vec3Fx::new(Fx::from_int(4), Fx::ZERO, Fx::from_int(-4)),
            Vec3Fx::new(Fx::from_int(4), Fx::ZERO, Fx::from_int(4)),
            Vec3Fx::new(Fx::from_int(-4), Fx::ZERO, Fx::from_int(4)),
        ],
        vec![[0, 2, 1], [0, 3, 2]],
    )
    .unwrap();
    let cap = Convex3::CapsuleY {
        half_height: Fx::ratio(1, 2),
        radius: Fx::ratio(1, 2),
    };
    let thit = cast_against_trimesh3(
        &cap,
        Vec3Fx::new(Fx::ZERO, Fx::from_int(3), Fx::ZERO),
        QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(25)),
        Vec3Fx::new(Fx::ZERO, Fx::from_int(-4), Fx::ZERO),
        &floor,
    )
    .expect("capsule cast hits floor at y = 1.0 -> delta y = -2 -> fraction 0.5");
    assert!((thit.fraction.raw() - Fx::ratio(1, 2).raw()).abs() <= 32);
    assert_eq!(thit.normal, Vec3Fx::Y);
}
