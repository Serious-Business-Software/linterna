use physics::*;
use std::sync::Arc;

const RAMP: Angle = Angle(238_609_294);
const FLOOR_TOP: i32 = -262_144;

fn world() -> PhysicsWorld {
    PhysicsWorld::new(
        Arc::new(FixedFactory::default()),
        fixed_backend_id(),
        PhysicsConfig::default(),
    )
    .unwrap()
}

fn dynamic() -> BodyKind {
    BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd: false,
        can_sleep: true,
    }
}

fn body(id: u64, kind: BodyKind, pose: Pose) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose,
            velocity: Velocity::default(),
        },
    )
}

fn boxed(id: u64, body_id: u64, half: Vec2Fx, friction: Fx) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(body_id),
            local_pose: LocalPose::default(),
            shape: ColliderShape::Convex(ConvexShape::Box { half_extents: half }),
            filter: CollisionFilter::ALL,
            material: Material {
                friction,
                restitution: Fx::ZERO,
            },
            kind: ColliderKind::Solid,
        },
    )
}

fn ramp_pose(along: Fx, lift: Fx) -> Pose {
    let (sin, cos) = sin_cos(RAMP);
    let offset = rotate(Vec2Fx::new(along, lift), sin, cos);
    Pose {
        position: WorldPos::from_units(offset.x, offset.y),
        rotation: RAMP,
    }
}

fn corner_world() -> PhysicsWorld {
    let mut world = world();
    let half = Fx::ONE.div(Fx::from_int(2));
    let friction = Fx::ZERO;
    let mut commands = vec![
        body(1, BodyKind::Static, ramp_pose(Fx::ZERO, Fx::ZERO)),
        PhysicsCommand::InsertCollider(
            ColliderId(1),
            ColliderDef {
                body: BodyId(1),
                local_pose: LocalPose::default(),
                shape: ColliderShape::Convex(ConvexShape::Box {
                    half_extents: Vec2Fx::new(Fx::from_int(8), half),
                }),
                filter: CollisionFilter::ALL,
                material: Material {
                    friction,
                    restitution: Fx::ZERO,
                },
                kind: ColliderKind::Solid,
            },
        ),
        body(
            2,
            BodyKind::Static,
            Pose {
                position: WorldPos::from_units(Fx(-406_323), Fx(-65_536)),
                ..Pose::default()
            },
        ),
        boxed(2, 2, Vec2Fx::new(half, Fx::from_int(4)), friction),
        body(
            3,
            BodyKind::Static,
            Pose {
                position: WorldPos::from_units(Fx::ZERO, Fx(-294_912)),
                ..Pose::default()
            },
        ),
        PhysicsCommand::InsertCollider(
            ColliderId(3),
            ColliderDef {
                body: BodyId(3),
                local_pose: LocalPose::default(),
                shape: ColliderShape::Convex(ConvexShape::Aabb {
                    half_extents: Vec2Fx::new(Fx::from_int(20), half),
                }),
                filter: CollisionFilter::ALL,
                material: Material {
                    friction,
                    restitution: Fx::ZERO,
                },
                kind: ColliderKind::Solid,
            },
        ),
    ];
    for (index, along) in [4, 5, 6].into_iter().enumerate() {
        let id = index as u64 + 4;
        commands.push(body(id, dynamic(), ramp_pose(Fx::from_int(along), Fx::ONE)));
        commands.push(boxed(id, id, Vec2Fx::new(half, half), friction));
    }
    world.step(&commands).unwrap();
    world
}

#[test]
fn boxes_piled_in_a_ramp_corner_come_to_rest_above_the_floor() {
    let mut world = corner_world();
    for _ in 0..600 {
        world.step(&[]).unwrap();
    }
    for id in 4..=6 {
        let state = world.body(BodyId(id)).unwrap();
        assert!(
            state.velocity.linear.length_raw() <= 32_768,
            "body {id} still moves at {} raw units per second",
            state.velocity.linear.length_raw()
        );
        assert!(
            WorldPos::from_units(Fx::ZERO, Fx::ZERO)
                .delta_to(state.pose.position)
                .y
                .raw()
                > FLOOR_TOP,
            "body {id} fell below the floor"
        );
    }
}
