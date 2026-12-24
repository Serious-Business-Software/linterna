use fixed::{Fx, QuatFx, Ray3, Vec3Fx};
use geom3d::{Convex3, HeightField3, cast_convex3, contact_convex3, sphere_vs_obb};

#[test]
fn gjk_does_not_overflow_on_large_boxes_or_far_coordinates() {
    let cap = Convex3::CapsuleY {
        half_height: Fx::ratio(1, 2),
        radius: Fx::ratio(2, 5),
    };
    let floor_40 = Convex3::Box3 {
        half_extents: Vec3Fx::new(Fx::from_int(40), Fx::ratio(1, 2), Fx::from_int(40)),
    };
    let sep40 = contact_convex3(
        &cap,
        Vec3Fx::new(Fx::from_int(9), Fx::from_int(1), Fx::ZERO),
        QuatFx::IDENTITY,
        &floor_40,
        Vec3Fx::new(Fx::ZERO, Fx::ratio(-1, 2), Fx::ZERO),
        QuatFx::IDENTITY,
    );
    assert!(sep40.is_none());
    let c40 = contact_convex3(
        &cap,
        Vec3Fx::new(Fx::from_int(9), Fx::ratio(4, 5), Fx::ZERO),
        QuatFx::IDENTITY,
        &floor_40,
        Vec3Fx::new(Fx::ZERO, Fx::ratio(-1, 2), Fx::ZERO),
        QuatFx::IDENTITY,
    )
    .expect("capsule overlapping 40m box must collide without i128 overflow");
    assert!(c40.normal.y > Fx::ratio(9, 10));

    let box_500 = Convex3::Box3 {
        half_extents: Vec3Fx::new(Fx::from_int(500), Fx::ONE, Fx::from_int(500)),
    };
    let c500 = contact_convex3(
        &cap,
        Vec3Fx::new(Fx::from_int(1_000), Fx::from_int(1), Fx::from_int(1_000)),
        QuatFx::IDENTITY,
        &box_500,
        Vec3Fx::new(Fx::from_int(900), Fx::ZERO, Fx::from_int(900)),
        QuatFx::IDENTITY,
    )
    .expect("capsule touching 500m box at 1000m coords must collide without overflow");
    assert!(c500.normal.y > Fx::ratio(9, 10));

    let box_100 = Convex3::Box3 {
        half_extents: Vec3Fx::new(Fx::from_int(100), Fx::from_int(2), Fx::from_int(100)),
    };
    let far_cast = cast_convex3(
        &cap,
        Vec3Fx::new(
            Fx::from_int(-10_000),
            Fx::from_int(5),
            Fx::from_int(-10_000),
        ),
        QuatFx::IDENTITY,
        Vec3Fx::new(Fx::from_int(10_000), Fx::from_int(-4), Fx::from_int(10_000)),
        &box_100,
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
    );
    assert!(far_cast.is_some());
}

#[test]
fn epa_preserves_best_face_across_curved_pairs() {
    let mut pts_a = Vec::new();
    let mut pts_b = Vec::new();
    for i in 0..24 {
        let a = fixed::Angle::from_degrees(i * 15);
        let b = fixed::Angle::from_degrees(i * 15 + 7);
        let (sa, ca) = (a.sin(), a.cos());
        let (sb, cb) = (b.sin(), b.cos());
        pts_a.push(Vec3Fx::new(
            ca.mul_sat(Fx::from_int(2)),
            Fx::ratio(-1, 2),
            sa.mul_sat(Fx::from_int(2)),
        ));
        pts_a.push(Vec3Fx::new(ca, Fx::from_int(1), sa));
        pts_b.push(Vec3Fx::new(
            cb.mul_sat(Fx::from_int(2)),
            Fx::from_int(-1),
            sb.mul_sat(Fx::from_int(2)),
        ));
        pts_b.push(Vec3Fx::new(cb, Fx::ratio(1, 2), sb));
    }
    let ha = Convex3::Hull { points: pts_a };
    let hb = Convex3::Hull { points: pts_b };
    let c = contact_convex3(
        &ha,
        Vec3Fx::new(Fx::ratio(1, 2), Fx::ratio(1, 4), Fx::ZERO),
        QuatFx::IDENTITY,
        &hb,
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
    )
    .expect("dense overlapping curved hulls must report valid EPA contact");
    assert!(c.depth > Fx::ZERO && c.depth < Fx::from_int(2));
    assert!(c.normal.length_sq_raw() > 0);

    let mut big_a = Vec::new();
    let mut big_b = Vec::new();
    for lat in -3..=3 {
        let phi = fixed::Angle::from_degrees(lat * 20);
        for lon in 0..12 {
            let th = fixed::Angle::from_degrees(lon * 30);
            let r = phi.cos().mul_sat(Fx::from_int(500));
            big_a.push(Vec3Fx::new(
                r.mul_sat(th.cos()),
                phi.sin().mul_sat(Fx::from_int(500)),
                r.mul_sat(th.sin()),
            ));
            let th2 = fixed::Angle::from_degrees(lon * 30 + 15);
            big_b.push(Vec3Fx::new(
                r.mul_sat(th2.cos()),
                phi.sin().mul_sat(Fx::from_int(500)),
                r.mul_sat(th2.sin()),
            ));
        }
    }
    let big_c = contact_convex3(
        &Convex3::Hull { points: big_a },
        Vec3Fx::new(Fx::from_int(800), Fx::from_int(10), Fx::ZERO),
        QuatFx::IDENTITY,
        &Convex3::Hull { points: big_b },
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
    )
    .expect("500m dense curved hulls overlapping must not overflow bary_points or drop best face");
    assert!(big_c.depth > Fx::from_int(100) && big_c.normal.x > Fx::ratio(9, 10));
}

#[test]
fn sphere_vs_obb_rejects_non_positive_radius_and_heightfield_pt_saturates() {
    let box_center = Vec3Fx::ZERO;
    let half = Vec3Fx::splat(Fx::from_int(2));
    assert!(sphere_vs_obb(Vec3Fx::ZERO, Fx::ZERO, box_center, QuatFx::IDENTITY, half).is_none());
    assert!(sphere_vs_obb(Vec3Fx::ZERO, Fx(-100), box_center, QuatFx::IDENTITY, half).is_none());
    assert!(
        sphere_vs_obb(
            Vec3Fx::new(Fx::from_int(2), Fx::ZERO, Fx::ZERO),
            Fx::ZERO,
            box_center,
            QuatFx::IDENTITY,
            half
        )
        .is_none()
    );

    let hf = HeightField3::new(3, 3, Fx::from_int(20_000), vec![Fx::ZERO; 9]).expect("valid grid");
    assert_eq!(hf.bounds().max.x, Fx(i32::MAX));
    assert_eq!(hf.bounds().min.z, Fx(-i32::MAX));
    let ray = Ray3::new(
        Vec3Fx::new(Fx::from_int(25_000), Fx::from_int(5), Fx::from_int(-5_000)),
        Vec3Fx::new(Fx::ZERO, Fx::ONE.neg(), Fx::ZERO),
        Fx::from_int(10),
    )
    .expect("valid ray");
    let hit = hf
        .raycast(ray)
        .expect("raycast in cell 1 of huge heightfield must hit consistently with bounds");
    assert_eq!(hit.normal, Vec3Fx::Y);
}
