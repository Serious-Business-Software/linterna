use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::Convex3;
use physics3d::{
    Body3dDef, BodyKind3d, Collider3dDef, ColliderShape3d, CollisionFilter, FixedPhysics3d,
    Physics3dConfig, Pose3, Velocity3,
};

#[test]
fn broadphase_collects_sorted_manifold_pairs_deterministically() {
    let mut w = FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let pairs = w.insert_two_overlapping_boxes_and_collect_manifolds(Vec3Fx::new(
        Fx::ratio(1, 2),
        Fx::ZERO,
        Fx::ZERO,
    ));
    assert_eq!(pairs.len(), 1);
    assert!(pairs[0].a < pairs[0].b);
    assert!(!pairs[0].points.is_empty());
    assert!(pairs[0].normal.x < Fx::ZERO);

    let mut w2 = FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let mut ids = Vec::new();
    for x in [0, 1, 10] {
        let b = w2.add_body(Body3dDef {
            kind: BodyKind3d::Dynamic {
                mass: Fx::ONE,
                ccd: false,
                can_sleep: true,
            },
            pose: Pose3 {
                position: WorldPos3::from_units(Fx::from_int(x), Fx::ZERO, Fx::ZERO),
                rotation: QuatFx::IDENTITY,
            },
            velocity: Velocity3::default(),
        });
        let c = w2
            .add_collider(Collider3dDef {
                body: b,
                local_pos: Vec3Fx::ZERO,
                local_rot: QuatFx::IDENTITY,
                shape: ColliderShape3d::Convex(Convex3::Box3 {
                    half_extents: Vec3Fx::splat(Fx::from_int(1)),
                }),
                filter: CollisionFilter::ALL,
                friction: Fx::ratio(1, 2),
                restitution: Fx::ZERO,
                is_sensor: false,
            })
            .expect("collider added");
        ids.push((b, c));
    }
    let bp = w2.broadphase_pairs();
    assert_eq!(bp, vec![(ids[0].1, ids[1].1)]);

    assert!(w2.set_kinematic_target(
        ids[2].0,
        Pose3 {
            position: WorldPos3::from_units(Fx::from_int(12), Fx::ZERO, Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        }
    ));
    assert_eq!(
        w2.body_frame_displacement(ids[2].0),
        Vec3Fx::new(Fx::from_int(2), Fx::ZERO, Fx::ZERO)
    );
    assert!(w2.remove_body(ids[0].0));
    assert!(w2.broadphase_pairs().is_empty());

    let mut stack_w = FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let floor = stack_w.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::ZERO, Fx::ratio(-1, 2), Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    let box_b = stack_w.add_body(Body3dDef {
        kind: BodyKind3d::Dynamic {
            mass: Fx::ONE,
            ccd: false,
            can_sleep: true,
        },
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::ZERO, Fx::ratio(49, 100), Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    for (b, he) in [
        (
            floor,
            Vec3Fx::new(Fx::from_int(10), Fx::ratio(1, 2), Fx::from_int(10)),
        ),
        (box_b, Vec3Fx::splat(Fx::ratio(1, 2))),
    ] {
        stack_w.add_collider(Collider3dDef {
            body: b,
            local_pos: Vec3Fx::ZERO,
            local_rot: QuatFx::IDENTITY,
            shape: ColliderShape3d::Convex(Convex3::Box3 { half_extents: he }),
            filter: CollisionFilter::ALL,
            friction: Fx::ratio(1, 2),
            restitution: Fx::ZERO,
            is_sensor: false,
        });
    }
    let mfs = stack_w.collect_manifolds();
    assert_eq!(mfs.len(), 1);
    assert_eq!(mfs[0].points.len(), 4);
}
