//! Character movement against tile-map walls: stop at the skin and slide along the face.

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

fn tile_map(id: u64, owner: u64, bounds: TileRect, solid: Vec<TileCoord>) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(owner),
            local_pose: LocalPose::default(),
            shape: ColliderShape::TileMap { bounds, solid },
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

fn movement(delta: Vec2Fx) -> CharacterMove {
    CharacterMove {
        collider: ColliderId(2),
        delta,
        skin: Fx(128),
        min_ground_dot: Fx(46_341),
        max_step_height: Fx(32_768),
        min_step_depth: Fx(16_384),
        snap_down: Fx(8192),
        drop_through: None,
    }
}

fn walk(setup: Vec<PhysicsCommand>, delta: Vec2Fx) -> CharacterResult {
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    let state = CommandState::default()
        .stage(&config, &setup)
        .expect("valid setup")
        .state;
    move_character(&config, &state, &movement(delta)).expect("character moves")
}

fn wall_setup() -> Vec<PhysicsCommand> {
    let solid = (-2..=2).map(|y| TileCoord { x: 2, y }).collect::<Vec<_>>();
    vec![
        body(1, BodyKind::Static, units(0, 0)),
        body(2, BodyKind::Kinematic, raw(32_768, 32_768)),
        tile_map(
            1,
            1,
            TileRect {
                min: TileCoord { x: 2, y: -2 },
                size: [1, 5],
            },
            solid,
        ),
        circle(),
    ]
}

#[test]
fn a_tile_wall_stops_the_character_at_its_skin() {
    let result = walk(wall_setup(), Vec2Fx::new(Fx::from_int(4), Fx::ZERO));
    assert!(
        result.moved.x.0 <= 65_408 && result.moved.x.0 >= 65_400,
        "{:?}",
        result
    );
    assert_eq!(result.moved.y, Fx::ZERO, "{:?}", result);
}

#[test]
fn a_tile_wall_slides_the_character_tangentially() {
    let result = walk(wall_setup(), Vec2Fx::new(Fx::from_int(4), Fx::from_int(1)));
    assert!(
        result.moved.x.0 <= 65_408 && result.moved.x.0 >= 65_400,
        "{:?}",
        result
    );
    assert_eq!(result.moved.y, Fx::from_int(1), "{:?}", result);
}
