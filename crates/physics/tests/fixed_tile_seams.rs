//! Seam behaviour for a dynamic box sliding over a flat row of solid tiles.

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

fn half() -> Fx {
    Fx::ONE.div(Fx::from_int(2))
}

fn pose(x: Fx, y: Fx) -> Pose {
    Pose {
        position: WorldPos::from_units(x, y),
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

fn slide_world() -> PhysicsWorld {
    let at = TileCoord { x: 0, y: -1 };
    let solid = (0..10).map(|x| TileCoord { x, y: -1 }).collect::<Vec<_>>();
    let mut world = world();
    world
        .step(&[
            body(1, BodyKind::Static, pose(Fx::ZERO, Fx::ZERO)),
            PhysicsCommand::InsertCollider(
                ColliderId(1),
                ColliderDef {
                    body: BodyId(1),
                    local_pose: LocalPose::default(),
                    shape: ColliderShape::TileMap {
                        bounds: TileRect {
                            min: at,
                            size: [10, 1],
                        },
                        solid,
                    },
                    filter: CollisionFilter::ALL,
                    material: Material::default(),
                    kind: ColliderKind::Solid,
                },
            ),
            body(
                2,
                BodyKind::Dynamic {
                    mass: Fx::ONE,
                    inertia: Fx::ONE,
                    ccd: false,
                    can_sleep: true,
                },
                pose(half(), half()),
            ),
            PhysicsCommand::InsertCollider(
                ColliderId(2),
                ColliderDef {
                    body: BodyId(2),
                    local_pose: LocalPose::default(),
                    shape: ColliderShape::Convex(ConvexShape::Box {
                        half_extents: Vec2Fx::new(half(), half()),
                    }),
                    filter: CollisionFilter::ALL,
                    material: Material::default(),
                    kind: ColliderKind::Solid,
                },
            ),
            PhysicsCommand::SetVelocity(
                BodyId(2),
                Velocity {
                    linear: Vec2Fx::new(Fx::from_int(4), Fx::ZERO),
                    angular: Fx::ZERO,
                },
            ),
        ])
        .unwrap();
    world
}

fn position_x(world: &PhysicsWorld) -> Fx {
    let config = PhysicsConfig::default();
    let [x, _] = config
        .relative_raw(world.body(BodyId(2)).unwrap().pose.position)
        .unwrap();
    Fx(x as i32)
}

#[test]
fn a_box_slides_across_ten_tile_seams_without_a_vertical_kick_or_rotation() {
    let mut world = slide_world();
    let start = position_x(&world);
    let start_rotation = world.body(BodyId(2)).unwrap().pose.rotation;
    for tick in 0..120 {
        if tick > 0 {
            world.step(&[]).unwrap();
        }
        let state = world.body(BodyId(2)).unwrap();
        assert!(
            state.velocity.linear.y.raw().abs() <= 655,
            "tick {tick} vertical speed is {}",
            state.velocity.linear.y.raw()
        );
        assert_eq!(
            state.pose.rotation, start_rotation,
            "tick {tick} rotation changed"
        );
    }
    let moved = position_x(&world).sub(start);
    assert!(
        moved > Fx::from_int(7),
        "the box moved only {} units",
        moved.raw()
    );
}

#[test]
fn a_checkpoint_taken_mid_slide_restores_the_next_120_ticks_exactly() {
    let mut original = slide_world();
    for _ in 0..20 {
        original.step(&[]).unwrap();
    }
    let checkpoint = original.checkpoint();
    let mut restored = world();
    restored.restore(&checkpoint).unwrap();
    assert_eq!(restored.state_hash(), original.state_hash());
    for tick in 0..120 {
        original.step(&[]).unwrap();
        restored.step(&[]).unwrap();
        assert_eq!(
            original.state_hash(),
            restored.state_hash(),
            "hash differs at continuation tick {tick}"
        );
    }
}
