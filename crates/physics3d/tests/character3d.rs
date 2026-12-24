use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{ColliderRole3d, SpatialShape3d, SpatialWorld3d};
use geom3d::Convex3;
use physics3d::{
    Body3dDef, BodyKind3d, Character3dConfig, Collider3dDef, ColliderShape3d, CollisionFilter,
    FixedPhysics3d, Physics3dBackend, Physics3dConfig, Pose3, Velocity3, conformance,
};

#[test]
fn character3d_climbs_stairs_rides_platforms_and_slides_steep_slopes() {
    let cfg = Character3dConfig {
        half_height: Fx::ratio(1, 2),
        radius: Fx::ratio(2, 5),
        max_slope: Angle::from_degrees(45),
        max_step_height: Fx::ratio(35, 100),
        snap_down: Fx::ratio(2, 5),
        skin_width: Fx::ratio(1, 50),
    };
    conformance::verify_character_stairs_platforms_walls_and_slopes::<FixedPhysics3d>(&cfg);
}

#[test]
fn fixed_physics3d_describes_spatial_colliders() {
    let mut w = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let dyn_b = w.add_body(Body3dDef {
        kind: BodyKind3d::Dynamic {
            mass: Fx::ONE,
            ccd: false,
            can_sleep: true,
        },
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::from_int(1), Fx::from_int(2), Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    w.add_collider(Collider3dDef {
        body: dyn_b,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape: ColliderShape3d::Convex(Convex3::Sphere { radius: Fx::ONE }),
        filter: CollisionFilter::ALL,
        friction: Fx::ratio(1, 2),
        restitution: Fx::ZERO,
        is_sensor: false,
    });
    let trig_b = w.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::from_int(4), Fx::ZERO, Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    w.add_collider(Collider3dDef {
        body: trig_b,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape: ColliderShape3d::Convex(Convex3::CapsuleY {
            half_height: Fx::ratio(1, 2),
            radius: Fx::ratio(1, 2),
        }),
        filter: CollisionFilter::ALL,
        friction: Fx::ZERO,
        restitution: Fx::ZERO,
        is_sensor: true,
    });
    let mut spatial = SpatialWorld3d::new();
    w.describe_spatial(&mut spatial);
    assert_eq!(spatial.bodies.len(), 2);
    assert_eq!(spatial.bodies[0].role, ColliderRole3d::Dynamic);
    assert!(matches!(
        spatial.bodies[0].shape,
        SpatialShape3d::Sphere { .. }
    ));
    assert_eq!(spatial.bodies[1].role, ColliderRole3d::Trigger);
    assert!(matches!(
        spatial.bodies[1].shape,
        SpatialShape3d::CapsuleY { .. }
    ));
}
