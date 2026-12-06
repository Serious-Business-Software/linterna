use physics::*;
use std::sync::Arc;

const RAMP: Angle = Angle(238_609_294);

fn world() -> PhysicsWorld {
    PhysicsWorld::new(
        Arc::new(FixedFactory::default()),
        fixed_backend_id(),
        PhysicsConfig::default(),
    )
    .unwrap()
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

fn ramp_world(friction: Fx) -> PhysicsWorld {
    let mut world = world();
    let half = Fx::ONE.div(Fx::from_int(2));
    world
        .step(&[
            body(1, BodyKind::Static, ramp_pose(Fx::ZERO, Fx::ZERO)),
            PhysicsCommand::InsertCollider(
                ColliderId(1),
                ColliderDef {
                    body: BodyId(1),
                    local_pose: LocalPose::default(),
                    shape: ColliderShape::Convex(ConvexShape::Box {
                        half_extents: Vec2Fx::new(Fx::from_int(16), half),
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
                BodyKind::Dynamic {
                    mass: Fx::ONE,
                    inertia: Fx::ONE,
                    ccd: false,
                    can_sleep: false,
                },
                ramp_pose(Fx::from_int(8), Fx::ONE),
            ),
            boxed(2, 2, Vec2Fx::new(half, half), friction),
        ])
        .unwrap();
    world
}

#[test]
fn friction_above_the_slope_tangent_holds_the_box_in_place() {
    let mut world = ramp_world(Fx::ONE);
    let start = world.body(BodyId(2)).unwrap();
    for _ in 0..300 {
        world.step(&[]).unwrap();
    }
    let end = world.body(BodyId(2)).unwrap();
    let moved = start.pose.position.delta_to(end.pose.position).length_raw();
    assert!(
        moved <= 3_277,
        "the box moved {moved} raw units instead of holding"
    );
}

#[test]
fn a_smaller_friction_coefficient_slides_further() {
    let mut slippery = ramp_world(Fx(13_107));
    let mut rough = ramp_world(Fx(19_660));
    let start = slippery.body(BodyId(2)).unwrap();
    for _ in 0..120 {
        slippery.step(&[]).unwrap();
        rough.step(&[]).unwrap();
    }
    let slippery_end = slippery.body(BodyId(2)).unwrap();
    let rough_end = rough.body(BodyId(2)).unwrap();
    let slippery_moved = start
        .pose
        .position
        .delta_to(slippery_end.pose.position)
        .length_raw();
    let rough_moved = start
        .pose
        .position
        .delta_to(rough_end.pose.position)
        .length_raw();
    assert!(
        slippery_moved > rough_moved,
        "friction 0.2 moved {slippery_moved} and friction 0.3 moved {rough_moved}"
    );
}
