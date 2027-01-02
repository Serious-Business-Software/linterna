use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::Convex3;
use physics3d::*;

// Every interval overlaps along X. Exhaust the sweep budget between
// two touching pairs so grid recovery must both deduplicate and finish.
#[test]
fn grid_completes_a_partial_sweep_without_losing_or_repeating_contacts() {
    let mut world = FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let mut ids = Vec::new();
    for i in 0..320 {
        let x = match i {
            0 | 1 => -1,
            318 | 319 => 1,
            _ => 0,
        };
        let y = 4 * i - if i == 1 || i == 319 { 2 } else { 0 };
        let body = world.add_body(Body3dDef {
            kind: BodyKind3d::Dynamic {
                mass: Fx::ONE,
                can_sleep: false,
                ccd: false,
            },
            pose: Pose3 {
                position: WorldPos3::from_units(Fx::from_int(x), Fx::from_int(y), Fx::ZERO),
                rotation: QuatFx::IDENTITY,
            },
            velocity: Velocity3::default(),
        });
        ids.push(
            world
                .add_collider(Collider3dDef {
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
                .unwrap(),
        );
    }
    assert_eq!(
        world.broadphase_pairs(),
        [(ids[0], ids[1]), (ids[318], ids[319])]
    );
}
