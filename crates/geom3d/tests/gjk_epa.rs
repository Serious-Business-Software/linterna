use fixed::{Angle, Fx, QuatFx, Vec3Fx};
use geom3d::{Convex3, EPA_MAX_FACES, GJK_MAX_ITERS, contact_convex3};

#[test]
fn gjk_epa_handles_concentric_overlap_and_degenerate_hulls_within_budget() {
    assert_eq!(GJK_MAX_ITERS, 32);
    assert_eq!(EPA_MAX_FACES, 64);

    let s = Convex3::Sphere { radius: Fx::ONE };
    let c = contact_convex3(
        &s,
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
        &s,
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
    )
    .expect("concentric spheres must separate");
    assert_eq!(c.depth, Fx::from_int(2));
    assert_eq!(c.normal.length(), Fx::ONE);

    let pyramid = Convex3::Hull {
        points: vec![
            Vec3Fx::new(Fx::from_int(-1), Fx::ZERO, Fx::from_int(-1)),
            Vec3Fx::new(Fx::from_int(1), Fx::ZERO, Fx::from_int(-1)),
            Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(1)),
            Vec3Fx::new(Fx::ZERO, Fx::from_int(2), Fx::ZERO),
        ],
    };
    let hit = contact_convex3(
        &pyramid,
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
        &s,
        Vec3Fx::new(Fx::ZERO, Fx::from_int(-1) + Fx::ratio(1, 4), Fx::ZERO),
        QuatFx::IDENTITY,
    )
    .expect("pyramid bottom touches sphere below");
    assert!(
        hit.normal.y > Fx::ratio(99, 100),
        "expected +Y contact normal, got {:?}",
        hit.normal
    );
    assert!(
        hit.depth >= Fx::ratio(1, 5) && hit.depth <= Fx::ratio(3, 10),
        "expected ~0.25 depth, got {:?}",
        hit.depth
    );

    // Separated rotated hulls must report None cleanly within budget.
    let rot = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(35));
    assert!(
        contact_convex3(
            &pyramid,
            Vec3Fx::new(Fx::from_int(4), Fx::ZERO, Fx::ZERO),
            rot,
            &pyramid,
            Vec3Fx::ZERO,
            QuatFx::IDENTITY,
        )
        .is_none()
    );

    // Concentric capsules and capsule-vs-box both separate deterministically.
    let cap = Convex3::CapsuleY {
        half_height: Fx::ONE,
        radius: Fx::ratio(1, 2),
    };
    let box3 = Convex3::Box3 {
        half_extents: Vec3Fx::ONE,
    };
    let cc = contact_convex3(
        &cap,
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
        &cap,
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
    )
    .expect("concentric capsules separate");
    assert!(cc.depth >= Fx::ratio(9, 10) && cc.normal.length() > Fx::ZERO);
    let cb = contact_convex3(
        &cap,
        Vec3Fx::new(Fx::ratio(5, 4), Fx::ZERO, Fx::ZERO),
        QuatFx::IDENTITY,
        &box3,
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
    )
    .expect("capsule overlaps box side");
    assert!(
        cb.normal.x > Fx::ratio(99, 100),
        "expected +X contact normal, got {:?}",
        cb.normal
    );
    assert!(cb.depth >= Fx::ratio(1, 5) && cb.depth <= Fx::ratio(3, 10));

    // Degenerate zero-volume collinear hull overlapping at origin terminates cleanly within budget.
    let line_hull = Convex3::Hull {
        points: vec![
            Vec3Fx::new(Fx::ONE.neg(), Fx::ZERO, Fx::ZERO),
            Vec3Fx::ZERO,
            Vec3Fx::new(Fx::ONE, Fx::ZERO, Fx::ZERO),
        ],
    };
    let deg = contact_convex3(
        &line_hull,
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
        &s,
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
    )
    .expect("degenerate collinear hull inside sphere separates");
    assert!(deg.depth > Fx::ZERO && deg.normal.length() > Fx::ZERO);

    let empty_hull = Convex3::Hull { points: Vec::new() };
    assert!(
        contact_convex3(
            &empty_hull,
            Vec3Fx::ZERO,
            QuatFx::IDENTITY,
            &s,
            Vec3Fx::ZERO,
            QuatFx::IDENTITY,
        )
        .is_none()
    );
}
