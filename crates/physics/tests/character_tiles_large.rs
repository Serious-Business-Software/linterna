//! A large tile map must resolve a character request through the bounded range search.

use physics::*;

fn units(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn raw(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx(x), Fx(y))
}

fn body(id: u64, kind: BodyKind, at: WorldPos) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose: Pose {
                position: at,
                rotation: Angle(0),
            },
            velocity: Velocity::default(),
        },
    )
}

fn tile_map(id: u64, owner: u64, solid: Vec<TileCoord>) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(owner),
            local_pose: LocalPose::default(),
            shape: ColliderShape::TileMap {
                bounds: TileRect {
                    min: TileCoord { x: 0, y: 0 },
                    size: [256, 256],
                },
                solid,
            },
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    )
}

fn circle() -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(2),
        ColliderDef {
            body: BodyId(2),
            local_pose: LocalPose::default(),
            shape: ColliderShape::Convex(ConvexShape::Circle {
                radius: Fx(Fx::ONE.0 / 2),
            }),
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    )
}

fn movement() -> CharacterMove {
    CharacterMove {
        collider: ColliderId(2),
        delta: Vec2Fx::new(Fx::from_int(4), Fx::from_int(2)),
        skin: Fx(128),
        min_ground_dot: Fx(46_341),
        max_step_height: Fx(32_768),
        min_step_depth: Fx(16_384),
        snap_down: Fx(8192),
        drop_through: None,
    }
}

fn walk(solid: Vec<TileCoord>) -> CharacterResult {
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    let state = CommandState::default()
        .stage(
            &config,
            &[
                body(1, BodyKind::Static, units(0, 0)),
                body(2, BodyKind::Kinematic, raw(32_768, 98_432)),
                tile_map(1, 1, solid),
                circle(),
            ],
        )
        .expect("valid setup")
        .state;
    move_character(&config, &state, &movement()).expect("character moves")
}

fn full_map() -> Vec<TileCoord> {
    let mut solid = Vec::with_capacity(256 * 256);
    for x in 0..256 {
        for y in 0..256 {
            let carved = (0..=2).contains(&x) && (1..=4).contains(&y);
            if !carved {
                solid.push(TileCoord { x, y });
            }
        }
    }
    solid
}

fn nearby_cells() -> Vec<TileCoord> {
    let mut solid = (0..=5).map(|x| TileCoord { x, y: 0 }).collect::<Vec<_>>();
    solid.extend((0..=5).map(|y| TileCoord { x: 3, y }));
    solid.sort_unstable_by_key(|at| (at.x, at.y));
    solid.dedup();
    solid
}

#[test]
fn a_large_map_matches_a_map_with_only_the_nearby_cells() {
    let full = walk(full_map());
    let near = walk(nearby_cells());
    assert_eq!(full.moved, near.moved, "full: {:?}, near: {:?}", full, near);
    assert_eq!(
        full.ground, near.ground,
        "full: {:?}, near: {:?}",
        full, near
    );
    assert!(full.moved.x < Fx::from_int(4), "{:?}", full);
    assert_eq!(
        full.ground,
        Some(GroundHit {
            collider: ColliderId(1),
            normal: Vec2Fx::new(Fx::ZERO, Fx::ONE),
        }),
        "{:?}",
        full
    );
}
