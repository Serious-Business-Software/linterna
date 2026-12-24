use fixed::{Angle, Fx, QuatFx, Vec3Fx};
use geom3d::{Convex3, GJK_MAX_ITERS, intersects_convex3};

#[test]
fn gjk_overlap_separates_rotated_hulls_and_catches_degenerate_overlap() {
    assert_eq!(GJK_MAX_ITERS, 32);
    let s = Convex3::Sphere { radius: Fx::ONE };
    let pyramid = Convex3::Hull {
        points: vec![
            Vec3Fx::new(Fx::from_int(-1), Fx::ZERO, Fx::from_int(-1)),
            Vec3Fx::new(Fx::from_int(1), Fx::ZERO, Fx::from_int(-1)),
            Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(1)),
            Vec3Fx::new(Fx::ZERO, Fx::from_int(2), Fx::ZERO),
        ],
    };
    assert!(intersects_convex3(
        &pyramid,
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
        &s,
        Vec3Fx::new(Fx::ZERO, Fx::from_int(-1) + Fx::ratio(1, 4), Fx::ZERO),
        QuatFx::IDENTITY,
    ));

    let rot = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(35));
    assert!(!intersects_convex3(
        &pyramid,
        Vec3Fx::new(Fx::from_int(4), Fx::ZERO, Fx::ZERO),
        rot,
        &pyramid,
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
    ));

    let line_hull = Convex3::Hull {
        points: vec![
            Vec3Fx::new(Fx::ONE.neg(), Fx::ZERO, Fx::ZERO),
            Vec3Fx::ZERO,
            Vec3Fx::new(Fx::ONE, Fx::ZERO, Fx::ZERO),
        ],
    };
    assert!(intersects_convex3(
        &line_hull,
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
        &s,
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
    ));
    let empty_hull = Convex3::Hull { points: Vec::new() };
    assert!(!intersects_convex3(
        &empty_hull,
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
        &s,
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
    ));
}
