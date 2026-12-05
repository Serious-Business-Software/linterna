//! Character ground, steps, snap-down, ordering, and filters against tile maps.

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

fn tile_map(
    id: u64,
    owner: u64,
    bounds: TileRect,
    solid: Vec<TileCoord>,
    kind: ColliderKind,
) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(owner),
            local_pose: LocalPose::default(),
            shape: ColliderShape::TileMap { bounds, solid },
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind,
        },
    )
}

fn solid(id: u64, owner: u64, at: Vec2Fx, shape: ConvexShape) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(owner),
            local_pose: LocalPose {
                offset: at,
                rotation: Angle(0),
            },
            shape: ColliderShape::Convex(shape),
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    )
}

fn circle() -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(9),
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

fn movement(delta: Vec2Fx, max_step_height: Fx, snap_down: Fx) -> CharacterMove {
    CharacterMove {
        collider: ColliderId(9),
        delta,
        skin: Fx(128),
        min_ground_dot: Fx(46_341),
        max_step_height,
        min_step_depth: Fx(8192),
        snap_down,
        drop_through: None,
    }
}

fn walk(setup: Vec<PhysicsCommand>, request: CharacterMove) -> CharacterResult {
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    let state = CommandState::default()
        .stage(&config, &setup)
        .expect("valid setup")
        .state;
    move_character(&config, &state, &request).expect("character moves")
}

fn floor_tiles(min_x: i32, max_x: i32, y: i32) -> Vec<TileCoord> {
    (min_x..=max_x).map(|x| TileCoord { x, y }).collect()
}

fn floor_map() -> PhysicsCommand {
    tile_map(
        1,
        1,
        TileRect {
            min: TileCoord { x: 0, y: 0 },
            size: [8, 1],
        },
        floor_tiles(0, 7, 0),
        ColliderKind::Solid,
    )
}

fn floor_setup(character_y: i32) -> Vec<PhysicsCommand> {
    vec![
        body(1, BodyKind::Static, units(0, 0)),
        body(2, BodyKind::Kinematic, raw(163_840, character_y)),
        floor_map(),
        circle(),
    ]
}

#[test]
fn standing_on_a_tile_floor_reports_the_tile_map_collider() {
    let result = walk(
        floor_setup(98_432),
        movement(Vec2Fx::ZERO, Fx(32_768), Fx(8192)),
    );
    assert_eq!(result.moved, Vec2Fx::ZERO, "{:?}", result);
    assert_eq!(
        result.ground,
        Some(GroundHit {
            collider: ColliderId(1),
            normal: Vec2Fx::new(Fx::ZERO, Fx::ONE),
        })
    );
}

fn step_setup(height: i32) -> Vec<PhysicsCommand> {
    let mut solid = floor_tiles(0, 7, 0);
    for y in 1..=height {
        solid.push(TileCoord { x: 2, y });
    }
    solid.sort_unstable_by_key(|at| (at.x, at.y));
    vec![
        body(1, BodyKind::Static, units(0, 0)),
        body(2, BodyKind::Kinematic, raw(32_768, 98_432)),
        tile_map(
            1,
            1,
            TileRect {
                min: TileCoord { x: 0, y: 0 },
                size: [8, height as u32 + 1],
            },
            solid,
            ColliderKind::Solid,
        ),
        circle(),
    ]
}

#[test]
fn a_one_tile_ledge_within_the_maximum_step_height_is_climbed() {
    let result = walk(
        step_setup(1),
        movement(Vec2Fx::new(Fx::from_int(2), Fx::ZERO), Fx(65_536), Fx(8192)),
    );
    assert_eq!(result.moved.y, Fx(65_536), "{:?}", result);
    assert!(result.moved.x > Fx(98_176), "{:?}", result);
    assert_eq!(result.ground.unwrap().collider, ColliderId(1));
}

#[test]
fn a_taller_ledge_is_refused() {
    let result = walk(
        step_setup(2),
        movement(Vec2Fx::new(Fx::from_int(2), Fx::ZERO), Fx(65_536), Fx(8192)),
    );
    assert_eq!(result.moved.y, Fx::ZERO, "{:?}", result);
    assert!(result.moved.x < Fx(98_176), "{:?}", result);
    assert_eq!(result.ground.unwrap().collider, ColliderId(1));
}

#[test]
fn the_character_snaps_down_onto_a_lower_tile_floor() {
    let mut solid = floor_tiles(-2, 0, 1);
    solid.extend(floor_tiles(1, 4, 0));
    solid.sort_unstable_by_key(|at| (at.x, at.y));
    let result = walk(
        vec![
            body(1, BodyKind::Static, units(0, 0)),
            body(2, BodyKind::Kinematic, raw(32_768, 163_968)),
            tile_map(
                1,
                1,
                TileRect {
                    min: TileCoord { x: -2, y: 0 },
                    size: [7, 2],
                },
                solid,
                ColliderKind::Solid,
            ),
            circle(),
        ],
        movement(Vec2Fx::new(Fx(98_304), Fx::ZERO), Fx(65_536), Fx(98_304)),
    );
    assert_eq!(result.moved.x, Fx(98_304), "{:?}", result);
    assert!(
        result.moved.y.0 <= -65_535 && result.moved.y.0 >= -65_536,
        "{:?}",
        result
    );
    assert_eq!(
        result.ground,
        Some(GroundHit {
            collider: ColliderId(1),
            normal: Vec2Fx::new(Fx::ZERO, Fx::ONE),
        })
    );
}

fn ordering_setup(tile_first: bool) -> Vec<PhysicsCommand> {
    let tile = tile_map(
        if tile_first { 1 } else { 2 },
        if tile_first { 1 } else { 3 },
        TileRect {
            min: TileCoord { x: 0, y: 0 },
            size: [8, 1],
        },
        floor_tiles(0, 7, 0),
        ColliderKind::Solid,
    );
    let floor = solid(
        if tile_first { 2 } else { 1 },
        if tile_first { 3 } else { 1 },
        Vec2Fx::new(Fx::ZERO, Fx(32_768)),
        ConvexShape::Box {
            half_extents: Vec2Fx::new(Fx::from_int(8), Fx(32_768)),
        },
    );
    let mut setup = vec![
        body(1, BodyKind::Static, units(0, 0)),
        body(2, BodyKind::Kinematic, raw(163_840, 98_432)),
        body(3, BodyKind::Static, units(0, 0)),
    ];
    if tile_first {
        setup.push(tile);
        setup.push(floor);
    } else {
        setup.push(floor);
        setup.push(tile);
    }
    setup.push(circle());
    setup
}

#[test]
fn simultaneous_tile_and_convex_contacts_order_by_collider_id() {
    for tile_first in [true, false] {
        let result = walk(
            ordering_setup(tile_first),
            movement(Vec2Fx::ZERO, Fx(32_768), Fx(8192)),
        );
        assert_eq!(
            result.ground,
            Some(GroundHit {
                collider: ColliderId(1),
                normal: Vec2Fx::new(Fx::ZERO, Fx::ONE),
            }),
            "tile_first={tile_first}: {:?}",
            result
        );
    }
}

#[test]
fn a_sensor_tile_map_does_not_block_the_character() {
    let solid = (-1..=1).map(|y| TileCoord { x: 2, y }).collect::<Vec<_>>();
    let result = walk(
        vec![
            body(1, BodyKind::Static, units(0, 0)),
            body(2, BodyKind::Kinematic, raw(32_768, 32_768)),
            tile_map(
                1,
                1,
                TileRect {
                    min: TileCoord { x: 2, y: -1 },
                    size: [1, 3],
                },
                solid,
                ColliderKind::Sensor,
            ),
            circle(),
        ],
        movement(Vec2Fx::new(Fx::from_int(2), Fx::ZERO), Fx(32_768), Fx(8192)),
    );
    assert_eq!(result.moved, Vec2Fx::new(Fx::from_int(2), Fx::ZERO));
    assert_eq!(result.ground, None);
}
