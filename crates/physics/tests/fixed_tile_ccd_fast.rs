//! Very fast circles against a two-tile-thick wall: a clamped hit must also stop (or bounce) the velocity into
//! the wall, or the next tick starts touching the wall with full speed and passes through.

use physics::*;
use std::sync::Arc;

fn world() -> PhysicsWorld {
    PhysicsWorld::new(
        Arc::new(FixedFactory::default()),
        fixed_backend_id(),
        PhysicsConfig::default(),
    )
    .unwrap()
}

fn pose(x: Fx, y: Fx) -> Pose {
    Pose {
        position: WorldPos::from_units(x, y),
        ..Pose::default()
    }
}

fn bullet_world(speed: i32, restitution: Fx) -> PhysicsWorld {
    let min = TileCoord { x: 4, y: -40 };
    let mut solid = (-40..40)
        .flat_map(|y| [TileCoord { x: 4, y }, TileCoord { x: 5, y }])
        .collect::<Vec<_>>();
    solid.sort();
    let mut world = world();
    world
        .step(&[
            PhysicsCommand::InsertBody(
                BodyId(1),
                BodyDef {
                    kind: BodyKind::Static,
                    pose: pose(Fx::ZERO, Fx::ZERO),
                    velocity: Velocity::default(),
                },
            ),
            PhysicsCommand::InsertCollider(
                ColliderId(1),
                ColliderDef {
                    body: BodyId(1),
                    local_pose: LocalPose::default(),
                    shape: ColliderShape::TileMap {
                        bounds: TileRect { min, size: [2, 80] },
                        solid,
                    },
                    filter: CollisionFilter::ALL,
                    material: Material::default(),
                    kind: ColliderKind::Solid,
                },
            ),
            PhysicsCommand::InsertBody(
                BodyId(2),
                BodyDef {
                    kind: BodyKind::Dynamic {
                        mass: Fx::ONE,
                        inertia: Fx::ONE,
                        ccd: false,
                        can_sleep: false,
                    },
                    pose: pose(Fx::ZERO, Fx::ONE.div(Fx::from_int(2))),
                    velocity: Velocity::default(),
                },
            ),
            PhysicsCommand::InsertCollider(
                ColliderId(2),
                ColliderDef {
                    body: BodyId(2),
                    local_pose: LocalPose::default(),
                    shape: ColliderShape::Convex(ConvexShape::Circle {
                        radius: Fx::ONE.div(Fx::from_int(4)),
                    }),
                    filter: CollisionFilter::ALL,
                    material: Material {
                        friction: Fx::ZERO,
                        restitution,
                    },
                    kind: ColliderKind::Solid,
                },
            ),
            PhysicsCommand::SetVelocity(
                BodyId(2),
                Velocity {
                    linear: Vec2Fx::new(Fx::from_int(speed), Fx::ZERO),
                    angular: Fx::ZERO,
                },
            ),
        ])
        .unwrap();
    world
}

fn centre_x(world: &PhysicsWorld) -> i64 {
    let config = PhysicsConfig::default();
    config
        .relative_raw(world.body(BodyId(2)).unwrap().pose.position)
        .unwrap()[0]
}

#[test]
fn a_circle_at_120_or_240_units_per_second_stops_at_a_two_tile_wall() {
    let near_side = 4 * i64::from(Fx::ONE.raw()) - i64::from(Fx::ONE.raw()) / 4;
    for speed in [120, 240] {
        let mut world = bullet_world(speed, Fx::ZERO);
        for tick in 0..120 {
            world.step(&[]).unwrap();
            let x = centre_x(&world);
            assert!(
                x <= near_side,
                "speed {speed} tick {tick} centre is {x}, past the wall's near side {near_side}"
            );
        }
    }
}

#[test]
fn a_bouncy_fast_circle_rebounds_off_the_wall() {
    let mut world = bullet_world(120, Fx::ONE.div(Fx::from_int(2)));
    for _ in 0..30 {
        world.step(&[]).unwrap();
    }
    let velocity = world.body(BodyId(2)).unwrap().velocity.linear;
    assert!(
        velocity.x < Fx::ZERO,
        "the circle should be moving away from the wall, not {velocity:?}"
    );
}
