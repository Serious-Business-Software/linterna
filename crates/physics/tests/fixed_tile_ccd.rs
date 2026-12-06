//! Fast dynamic circles against one-tile-thick tile-map walls.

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

fn bullet_world(speed: i32) -> PhysicsWorld {
    let min = TileCoord { x: 4, y: -40 };
    let solid = (-40..40).map(|y| TileCoord { x: 4, y }).collect::<Vec<_>>();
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
                        bounds: TileRect { min, size: [1, 80] },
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
                    pose: pose(Fx(235_930), Fx::ONE.div(Fx::from_int(2))),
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
                    material: Material::default(),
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
fn a_fast_circle_never_passes_a_one_tile_wall_at_30_or_60_units_per_second() {
    for speed in [30, 60] {
        let mut world = bullet_world(speed);
        let far_face = 5 * i64::from(Fx::ONE.raw());
        let mut farthest = i64::MIN;
        for tick in 0..120 {
            if tick > 0 {
                world.step(&[]).unwrap();
            }
            let x = centre_x(&world);
            farthest = farthest.max(x);
            assert!(
                x <= far_face,
                "speed {speed} tick {tick} centre is {x} past the far face {far_face}"
            );
        }
        assert!(
            farthest > 3 * i64::from(Fx::ONE.raw()),
            "speed {speed} never reached the wall"
        );
    }
}
