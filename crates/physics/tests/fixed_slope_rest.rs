use physics::*;
use std::sync::Arc;

const RAMP: Angle = Angle(238_609_294);

fn world(config: PhysicsConfig) -> PhysicsWorld {
    PhysicsWorld::new(
        Arc::new(FixedFactory::default()),
        fixed_backend_id(),
        config,
    )
    .unwrap()
}

fn dynamic(can_sleep: bool) -> BodyKind {
    BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd: false,
        can_sleep,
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

fn level_pose(x: Fx, y: Fx) -> Pose {
    Pose {
        position: WorldPos::from_units(x, y),
        ..Pose::default()
    }
}

fn ramp_pose(along: Fx, lift: Fx) -> Pose {
    let (sin, cos) = sin_cos(RAMP);
    let offset = rotate(Vec2Fx::new(along, lift), sin, cos);
    Pose {
        position: WorldPos::from_units(offset.x, offset.y),
        rotation: RAMP,
    }
}

fn level_world() -> PhysicsWorld {
    let mut world = world(PhysicsConfig::default());
    let half = Fx::ONE.div(Fx::from_int(2));
    world
        .step(&[
            body(1, BodyKind::Static, level_pose(Fx::ZERO, Fx::ONE.neg())),
            PhysicsCommand::InsertCollider(
                ColliderId(1),
                ColliderDef {
                    body: BodyId(1),
                    local_pose: LocalPose::default(),
                    shape: ColliderShape::Convex(ConvexShape::Aabb {
                        half_extents: Vec2Fx::new(Fx::from_int(8), half),
                    }),
                    filter: CollisionFilter::ALL,
                    material: Material::default(),
                    kind: ColliderKind::Solid,
                },
            ),
            body(2, dynamic(true), level_pose(Fx::ZERO, Fx::ZERO)),
            boxed(2, 2, Vec2Fx::new(half, half), Fx::ZERO),
        ])
        .unwrap();
    world
}

#[test]
fn a_box_resting_flat_on_a_level_floor_stays_still_and_sleeps() {
    let mut world = level_world();
    let start = world.body(BodyId(2)).unwrap();
    for _ in 0..600 {
        world.step(&[]).unwrap();
    }
    let end = world.body(BodyId(2)).unwrap();
    assert!(end.sleeping, "the box never slept");
    assert_eq!(end.pose.rotation, start.pose.rotation);
    assert!(start.pose.position.delta_to(end.pose.position).length_raw() <= Fx::ONE.raw() as u32);
}

#[test]
fn a_box_on_a_frictionless_ramp_slides_without_turning() {
    let half = Fx::ONE.div(Fx::from_int(2));
    let mut world = world(PhysicsConfig::default());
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
                    material: Material::default(),
                    kind: ColliderKind::Solid,
                },
            ),
            body(2, dynamic(false), ramp_pose(Fx::from_int(8), Fx::ONE)),
            boxed(2, 2, Vec2Fx::new(half, half), Fx::ZERO),
        ])
        .unwrap();
    let start = world.body(BodyId(2)).unwrap();
    for _ in 0..120 {
        world.step(&[]).unwrap();
    }
    let end = world.body(BodyId(2)).unwrap();
    assert!(
        end.pose.rotation.0.abs_diff(RAMP.0) <= 11_930_465,
        "rotation left the ramp by more than one degree"
    );
    assert!(
        start.pose.position.delta_to(end.pose.position).length_raw() > Fx::ONE.raw() as u32,
        "the box did not slide"
    );
}

#[test]
fn a_five_box_stack_settles_without_horizontal_creep_and_sleeps() {
    let mut world = level_world();
    let half = Fx::ONE.div(Fx::from_int(2));
    let mut commands = Vec::new();
    for id in 3..=7 {
        commands.push(body(
            id,
            dynamic(true),
            level_pose(Fx::ZERO, Fx::from_int(id as i32 - 2)),
        ));
        commands.push(boxed(id, id, Vec2Fx::new(half, half), Fx::ZERO));
    }
    world.step(&commands).unwrap();
    let start = world.body(BodyId(7)).unwrap();
    for _ in 0..600 {
        world.step(&[]).unwrap();
    }
    for id in 2..=7 {
        let state = world.body(BodyId(id)).unwrap();
        assert!(state.sleeping, "body {id} never slept");
        let moved = start.pose.position.delta_to(state.pose.position);
        assert!(
            moved.x.raw().abs() <= 3_277,
            "body {id} crept horizontally by {}",
            moved.x.raw()
        );
    }
}
