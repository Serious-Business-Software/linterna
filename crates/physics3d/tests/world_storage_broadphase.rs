use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::Convex3;
use physics3d::{
    Body3dDef, BodyKind3d, Collider3dDef, ColliderShape3d, CollisionFilter, FixedPhysics3d,
    Physics3dConfig, Pose3, Velocity3,
};

#[test]
fn fixed_physics3d_storage_kinematic_displacement_and_broadphase_pairs() {
    let mut w = FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let mut bodies = Vec::new();
    let mut cols = Vec::new();
    for x in [0, 1, 10] {
        let b = w.add_body(Body3dDef {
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
        let c = w
            .add_collider(Collider3dDef {
                body: b,
                local_pos: Vec3Fx::ZERO,
                local_rot: QuatFx::IDENTITY,
                shape: ColliderShape3d::Convex(Convex3::Box3 {
                    half_extents: Vec3Fx::splat(Fx::ONE),
                }),
                filter: CollisionFilter::ALL,
                friction: Fx::ratio(1, 2),
                restitution: Fx::ZERO,
                is_sensor: false,
            })
            .expect("collider added");
        bodies.push(b);
        cols.push(c);
    }
    assert_eq!(w.broadphase_pairs(), vec![(cols[0], cols[1])]);

    assert!(w.set_kinematic_target(
        bodies[2],
        Pose3 {
            position: WorldPos3::from_units(Fx::from_int(12), Fx::ZERO, Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        }
    ));
    assert_eq!(
        w.body_frame_displacement(bodies[2]),
        Vec3Fx::new(Fx::from_int(2), Fx::ZERO, Fx::ZERO)
    );
    assert!(w.remove_body(bodies[0]));
    assert!(w.broadphase_pairs().is_empty());
}
