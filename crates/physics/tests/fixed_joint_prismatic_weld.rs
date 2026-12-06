//! Prismatic and weld joints, plus the collide-connected switch, in the fixed solver.

use physics::*;
use std::sync::Arc;

const DRIFT: i32 = 655;
const HALF_DEGREE: u32 = 5_965_232;

fn world(gravity: Vec2Fx) -> PhysicsWorld {
    PhysicsWorld::new(
        Arc::new(FixedFactory::default()),
        fixed_backend_id(),
        PhysicsConfig {
            gravity,
            ..PhysicsConfig::default()
        },
    )
    .unwrap()
}

fn body(id: u64, kind: BodyKind, at: Pose) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose: at,
            velocity: Velocity::default(),
        },
    )
}

fn dynamic() -> BodyKind {
    BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd: false,
        can_sleep: false,
    }
}

fn pose(x: Fx, y: Fx) -> Pose {
    Pose {
        position: WorldPos::from_units(x, y),
        ..Pose::default()
    }
}

fn circle(id: u64, owner: u64) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(owner),
            local_pose: LocalPose::default(),
            shape: ColliderShape::Convex(ConvexShape::Circle { radius: Fx(32_768) }),
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    )
}

fn boxed(id: u64, owner: u64) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(owner),
            local_pose: LocalPose::default(),
            shape: ColliderShape::Convex(ConvexShape::Box {
                half_extents: Vec2Fx::new(Fx(32_768), Fx(32_768)),
            }),
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    )
}

fn joint(bodies: [u64; 2], anchors: [Vec2Fx; 2], collide: bool, kind: JointKind) -> PhysicsCommand {
    PhysicsCommand::InsertJoint(
        JointId(1),
        JointDef {
            bodies: [BodyId(bodies[0]), BodyId(bodies[1])],
            anchors,
            collide_connected: collide,
            kind,
        },
    )
}

fn relative(world: &PhysicsWorld, id: u64) -> Vec2Fx {
    let state = world.body(BodyId(id)).unwrap();
    let [x, y] = PhysicsConfig::default()
        .relative_raw(state.pose.position)
        .unwrap();
    Vec2Fx::new(Fx(x as i32), Fx(y as i32))
}

fn push(world: &mut PhysicsWorld, x: i32) {
    world
        .step(&[PhysicsCommand::SetVelocity(
            BodyId(2),
            Velocity {
                linear: Vec2Fx::new(Fx::from_int(x), Fx::ZERO),
                angular: Fx::ZERO,
            },
        )])
        .unwrap();
}

#[test]
fn a_prismatic_joint_stays_on_its_axis_does_not_turn_and_stops_at_both_limits() {
    let mut world = world(Vec2Fx::new(Fx::ZERO, Fx::from_int(-10)));
    world
        .step(&[
            body(1, BodyKind::Static, pose(Fx::ZERO, Fx::ZERO)),
            body(2, dynamic(), pose(Fx::ONE, Fx::ZERO)),
            joint(
                [1, 2],
                [Vec2Fx::ZERO; 2],
                false,
                JointKind::Prismatic {
                    local_axis_a: Vec2Fx::new(Fx::ONE, Fx::ZERO),
                    reference_angle: Angle(0),
                    travel: Some([Fx::ZERO, Fx::from_int(2)]),
                },
            ),
        ])
        .unwrap();
    push(&mut world, 3);
    for _ in 0..90 {
        world.step(&[]).unwrap();
        let state = world.body(BodyId(2)).unwrap();
        assert!(relative(&world, 2).y.raw().abs() <= DRIFT);
        assert_eq!(state.pose.rotation, Angle(0));
    }
    let high = relative(&world, 2).x;
    assert!((high.raw() - Fx::from_int(2).raw()).abs() <= DRIFT);
    push(&mut world, -3);
    for _ in 0..120 {
        world.step(&[]).unwrap();
        let state = world.body(BodyId(2)).unwrap();
        assert!(relative(&world, 2).y.raw().abs() <= DRIFT);
        assert_eq!(state.pose.rotation, Angle(0));
    }
    let low = relative(&world, 2).x;
    assert!(low.raw().abs() <= DRIFT);
}

#[test]
fn a_weld_joint_keeps_the_pair_pose_while_it_falls_and_lands() {
    let mut world = world(Vec2Fx::new(Fx::ZERO, Fx::from_int(-10)));
    world
        .step(&[
            body(1, BodyKind::Static, pose(Fx::ZERO, Fx::ONE.neg())),
            PhysicsCommand::InsertCollider(
                ColliderId(1),
                ColliderDef {
                    body: BodyId(1),
                    local_pose: LocalPose::default(),
                    shape: ColliderShape::Convex(ConvexShape::Aabb {
                        half_extents: Vec2Fx::new(Fx::from_int(8), Fx(32_768)),
                    }),
                    filter: CollisionFilter::ALL,
                    material: Material::default(),
                    kind: ColliderKind::Solid,
                },
            ),
            body(2, dynamic(), pose(Fx::ZERO, Fx::from_int(2))),
            body(3, dynamic(), pose(Fx::ONE, Fx::from_int(2))),
            boxed(2, 2),
            boxed(3, 3),
            joint(
                [2, 3],
                [
                    Vec2Fx::new(Fx(32_768), Fx::ZERO),
                    Vec2Fx::new(Fx(-32_768), Fx::ZERO),
                ],
                false,
                JointKind::Weld {
                    reference_angle: Angle(0),
                },
            ),
        ])
        .unwrap();
    let start = relative(&world, 3).sub(relative(&world, 2));
    world
        .step(&[
            PhysicsCommand::SetVelocity(
                BodyId(2),
                Velocity {
                    linear: Vec2Fx::new(Fx::from_int(-2), Fx::ZERO),
                    angular: Fx::ONE,
                },
            ),
            PhysicsCommand::SetVelocity(
                BodyId(3),
                Velocity {
                    linear: Vec2Fx::new(Fx::from_int(2), Fx::ZERO),
                    angular: Fx::ONE.neg(),
                },
            ),
        ])
        .unwrap();
    for _ in 0..180 {
        world.step(&[]).unwrap();
        let offset = relative(&world, 3).sub(relative(&world, 2));
        assert!(
            offset.sub(start).length_raw() <= DRIFT as u32,
            "weld offset moved by {} raw units",
            offset.sub(start).length_raw()
        );
        let first = world.body(BodyId(2)).unwrap().pose.rotation;
        let second = world.body(BodyId(3)).unwrap().pose.rotation;
        assert!(second.0.wrapping_sub(first.0) <= HALF_DEGREE);
        assert!(first.0.wrapping_sub(second.0) <= HALF_DEGREE);
    }
}

#[test]
fn collide_connected_false_lets_jointed_bodies_overlap_and_true_pushes_them_apart() {
    for collide in [false, true] {
        let mut world = world(Vec2Fx::ZERO);
        world
            .step(&[
                body(1, BodyKind::Static, pose(Fx::ZERO, Fx::ZERO)),
                body(2, dynamic(), pose(Fx(49_152), Fx::ZERO)),
                circle(1, 1),
                circle(2, 2),
                joint(
                    [1, 2],
                    [Vec2Fx::ZERO; 2],
                    collide,
                    JointKind::Prismatic {
                        local_axis_a: Vec2Fx::new(Fx::ONE, Fx::ZERO),
                        reference_angle: Angle(0),
                        travel: None,
                    },
                ),
            ])
            .unwrap();
        for _ in 0..60 {
            world.step(&[]).unwrap();
        }
        let x = relative(&world, 2).x;
        if collide {
            assert!(x.raw() >= Fx::ONE.raw() - DRIFT);
        } else {
            assert!((x.raw() - 49_152).abs() <= DRIFT);
        }
    }
}
