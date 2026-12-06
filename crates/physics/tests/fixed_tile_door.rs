//! The fixed solver declares tile contacts and a dynamic body obeys an edited door tile.

use physics::*;
use std::sync::Arc;

fn world() -> PhysicsWorld {
    PhysicsWorld::new(
        Arc::new(FixedFactory::default()),
        fixed_backend_id(),
        PhysicsConfig {
            gravity: Vec2Fx::ZERO,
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

fn tile(id: u64, at: TileCoord) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(id),
            local_pose: LocalPose::default(),
            shape: ColliderShape::TileMap {
                bounds: TileRect {
                    min: at,
                    size: [1, 1],
                },
                solid: vec![at],
            },
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    )
}

#[test]
fn the_fixed_factory_claims_tile_contacts() {
    assert!(FixedFactory::default().supports(Capability::TileContacts));
}

#[test]
fn a_door_tile_stops_the_body_only_while_it_is_solid() {
    let door = TileCoord { x: 1, y: 0 };
    for solid in [false, true] {
        let mut world = world();
        world
            .step(&[
                body(1, BodyKind::Static, Pose::default()),
                tile(1, door),
                body(
                    2,
                    BodyKind::Dynamic {
                        mass: Fx::ONE,
                        inertia: Fx::ONE,
                        ccd: false,
                        can_sleep: false,
                    },
                    Pose {
                        position: WorldPos::from_units(Fx::ZERO, Fx(32_768)),
                        ..Pose::default()
                    },
                ),
                circle(2, 2),
            ])
            .unwrap();
        world
            .step(&[
                PhysicsCommand::EditTiles(ColliderId(1), vec![TileEdit { at: door, solid }]),
                PhysicsCommand::SetVelocity(
                    BodyId(2),
                    Velocity {
                        linear: Vec2Fx::new(Fx::from_int(120), Fx::ZERO),
                        angular: Fx::ZERO,
                    },
                ),
            ])
            .unwrap();
        let [x, _] = PhysicsConfig::default()
            .relative_raw(world.body(BodyId(2)).unwrap().pose.position)
            .unwrap();
        assert_eq!(x <= 32_768 + 256, solid);
    }
}
