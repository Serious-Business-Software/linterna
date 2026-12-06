//! CCD bodies stop at static convex walls and at other moving CCD bodies.

use physics::*;
use std::sync::Arc;

const SPEED: i32 = 300;

fn world() -> PhysicsWorld {
    PhysicsWorld::new(
        Arc::new(FixedFactory::default()),
        fixed_backend_id(),
        PhysicsConfig::default(),
    )
    .unwrap()
}

fn pose(x: i32, y: i32) -> Pose {
    Pose {
        position: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
        ..Pose::default()
    }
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

fn dynamic(ccd: bool) -> BodyKind {
    BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd,
        can_sleep: false,
    }
}

fn collider(id: u64, shape: ConvexShape) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(id),
            local_pose: LocalPose::default(),
            shape: ColliderShape::Convex(shape),
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    )
}

fn circle() -> ConvexShape {
    ConvexShape::Circle { radius: Fx(6_554) }
}

fn boxed(half: Vec2Fx) -> ConvexShape {
    ConvexShape::Box { half_extents: half }
}

fn relative_x(world: &PhysicsWorld, id: u64) -> i64 {
    PhysicsConfig::default()
        .relative_raw(world.body(BodyId(id)).unwrap().pose.position)
        .unwrap()[0]
}

#[test]
fn a_fast_ccd_circle_stops_at_a_thin_static_convex_wall() {
    let wall_x = 6;
    let wall_half = Fx::ONE.div(Fx::from_int(10));
    let mut world = world();
    world
        .step(&[
            body(1, BodyKind::Static, pose(wall_x, 0)),
            collider(1, boxed(Vec2Fx::new(wall_half, Fx::from_int(10)))),
            body(2, dynamic(true), pose(0, 0)),
            collider(2, circle()),
            PhysicsCommand::SetVelocity(
                BodyId(2),
                Velocity {
                    linear: Vec2Fx::new(Fx::from_int(SPEED), Fx::ZERO),
                    angular: Fx::ZERO,
                },
            ),
        ])
        .unwrap();
    let far_face = i64::from(wall_x) * i64::from(Fx::ONE.raw()) + i64::from(wall_half.raw())
        - i64::from(Fx(6_554).raw());
    let mut reached = false;
    for tick in 0..60 {
        if tick > 0 {
            world.step(&[]).unwrap();
        }
        let x = relative_x(&world, 2);
        reached |= x > 4 * i64::from(Fx::ONE.raw());
        assert!(x <= far_face, "tick {tick} centre {x} passed {far_face}");
    }
    assert!(reached, "the circle never reached the wall");
}

#[test]
fn two_ccd_bodies_moving_together_do_not_pass_each_other() {
    let wall_half = Fx::ONE.div(Fx::from_int(2));
    let mut world = world();
    world
        .step(&[
            body(1, dynamic(true), pose(-2, 0)),
            collider(1, circle()),
            body(2, dynamic(true), pose(2, 0)),
            collider(2, boxed(Vec2Fx::new(wall_half, wall_half))),
        ])
        .unwrap();
    world
        .step(&[
            PhysicsCommand::SetVelocity(
                BodyId(1),
                Velocity {
                    linear: Vec2Fx::new(Fx::from_int(SPEED), Fx::ZERO),
                    angular: Fx::ZERO,
                },
            ),
            PhysicsCommand::SetVelocity(
                BodyId(2),
                Velocity {
                    linear: Vec2Fx::new(Fx::from_int(-SPEED), Fx::ZERO),
                    angular: Fx::ZERO,
                },
            ),
        ])
        .unwrap();
    for tick in 1..60 {
        world.step(&[]).unwrap();
        let circle = relative_x(&world, 1);
        let boxed = relative_x(&world, 2);
        let box_left = boxed - i64::from(wall_half.raw());
        assert!(
            circle <= box_left + 256,
            "tick {tick} circle {circle} crossed the box left face {box_left}"
        );
    }
}
