use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::Convex3;
use physics3d::*;

fn pose(x: i32, y: i32) -> Pose3 {
    Pose3 {
        position: WorldPos3::from_units(Fx::from_int(x), Fx::from_int(y), Fx::ZERO),
        rotation: QuatFx::IDENTITY,
    }
}
fn add(w: &mut FixedPhysics3d, p: Pose3) -> Body3dId {
    let body = w.add_body(Body3dDef {
        kind: BodyKind3d::Kinematic,
        pose: p,
        velocity: Velocity3::default(),
    });
    w.add_collider(Collider3dDef {
        body,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape: ColliderShape3d::Convex(Convex3::Box3 {
            half_extents: Vec3Fx::splat(Fx::ONE),
        }),
        filter: CollisionFilter::ALL,
        friction: Fx::ONE,
        restitution: Fx::ZERO,
        is_sensor: false,
    })
    .unwrap();
    body
}
fn check(w: &FixedPhysics3d, expected: Option<Body3dId>) {
    let bytes = serde_json::to_vec(w).unwrap();
    let ray = || {
        w.raycast(
            WorldPos3::ORIGIN,
            Vec3Fx::X,
            Fx::from_int(10),
            CollisionFilter::ALL,
        )
    };
    let cast = || {
        w.shape_cast(
            &Convex3::Box3 {
                half_extents: Vec3Fx::splat(Fx::ONE),
            },
            pose(0, 0),
            Vec3Fx::X.scale_sat(Fx::from_int(10)),
            CollisionFilter::ALL,
        )
    };
    let baseline = (ray(), cast());
    assert_eq!(baseline.0.map(|h| h.body), expected);
    assert_eq!(baseline.1.map(|h| h.body), expected);
    for _ in 0..20 {
        assert_eq!((ray(), cast()), baseline);
    }
    assert_eq!(serde_json::to_vec(w).unwrap(), bytes);
    assert_eq!(*w, w.clone());
}
#[test]
fn indexed_casts_match_scans_across_edits_and_ties() {
    let mut w = FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    for i in 0..96 {
        add(&mut w, pose(i * 3, 10));
    }
    check(&w, None);
    let first = add(&mut w, pose(5, 0));
    check(&w, Some(first));
    let second = add(&mut w, pose(5, 0));
    check(&w, Some(first));
    w.set_kinematic_target(first, pose(20, 0));
    check(&w, Some(second));
    w.remove_body(second);
    check(&w, None);
}
