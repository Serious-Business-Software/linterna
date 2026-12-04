//! Tile edits commit through the command path before collision reads them.

use physics::*;

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn half() -> Fx {
    Fx::ONE.div(Fx::from_int(2))
}

fn quarter() -> Fx {
    Fx::ONE.div(Fx::from_int(4))
}

fn tile(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

fn circle(center: Vec2Fx, radius: Fx) -> Convex {
    place_shape(
        &ConvexShape::Circle { radius },
        center,
        Angle(0),
        LocalPose::default(),
    )
}

fn door_setup(door: TileCoord) -> Vec<PhysicsCommand> {
    vec![
        PhysicsCommand::InsertBody(
            BodyId(1),
            BodyDef {
                kind: BodyKind::Static,
                pose: Pose::default(),
                velocity: Velocity::default(),
            },
        ),
        PhysicsCommand::InsertCollider(
            ColliderId(1),
            ColliderDef {
                body: BodyId(1),
                local_pose: LocalPose::default(),
                shape: ColliderShape::TileMap {
                    bounds: TileRect {
                        min: door,
                        size: [1, 1],
                    },
                    solid: vec![door],
                },
                filter: CollisionFilter::ALL,
                material: Material::default(),
                kind: ColliderKind::Solid,
            },
        ),
    ]
}

fn edit(at: TileCoord, solid: bool) -> PhysicsCommand {
    PhysicsCommand::EditTiles(ColliderId(1), vec![TileEdit { at, solid }])
}

#[test]
fn opening_and_closing_a_door_changes_contacts_and_casts_on_commit() {
    let door = tile(1, 0);
    let config = PhysicsConfig::default();
    let mut state = CommandState::default();
    state = state.stage(&config, &door_setup(door)).unwrap().state;

    let moving = circle(Vec2Fx::new(half(), half()), quarter());
    let step = Vec2Fx::new(Fx::ONE, Fx::ZERO);
    let closed = state.tile_collider(ColliderId(1)).expect("tile view");
    assert_eq!(
        closed
            .cast(&moving, step)
            .map(|hit| (hit.tile, hit.hit.toi)),
        Some((door, quarter()))
    );
    assert!(closed.overlaps(&circle(Vec2Fx::new(Fx(81_920), half()), half())));

    let opened = state.stage(&config, &[edit(door, false)]).unwrap().state;
    let view = opened.tile_collider(ColliderId(1)).expect("tile view");
    assert_eq!(view.cast(&moving, step), None);
    assert!(!view.overlaps(&circle(Vec2Fx::new(Fx(81_920), half()), half())));

    let reclosed = opened.stage(&config, &[edit(door, true)]).unwrap().state;
    let view = reclosed.tile_collider(ColliderId(1)).expect("tile view");
    assert_eq!(view.cast(&moving, step).map(|hit| hit.tile), Some(door));
    assert_eq!(
        view.contact(&circle(Vec2Fx::new(Fx(81_920), half()), half()))
            .map(|hit| hit.tile),
        Some(door)
    );
}

#[test]
fn sorted_edits_apply_together_and_invalid_edits_leave_the_state_unchanged() {
    let door = tile(1, 0);
    let window = tile(1, 1);
    let config = PhysicsConfig::default();
    let mut state = CommandState::default();
    state = state
        .stage(
            &config,
            &[
                door_setup(door)[0].clone(),
                PhysicsCommand::InsertCollider(
                    ColliderId(1),
                    match door_setup(door)[1].clone() {
                        PhysicsCommand::InsertCollider(_, mut def) => {
                            def.shape = ColliderShape::TileMap {
                                bounds: TileRect {
                                    min: door,
                                    size: [1, 2],
                                },
                                solid: vec![door, window],
                            };
                            def
                        }
                        _ => unreachable!(),
                    },
                ),
            ],
        )
        .unwrap()
        .state;
    let before = state.clone();
    let opened = state
        .stage(
            &config,
            &[PhysicsCommand::EditTiles(
                ColliderId(1),
                vec![
                    TileEdit {
                        at: door,
                        solid: false,
                    },
                    TileEdit {
                        at: window,
                        solid: false,
                    },
                ],
            )],
        )
        .unwrap()
        .state;
    let view = opened.tile_collider(ColliderId(1)).unwrap();
    assert!(view.solid.is_empty());

    let bad = [
        PhysicsCommand::EditTiles(
            ColliderId(1),
            vec![
                TileEdit {
                    at: window,
                    solid: false,
                },
                TileEdit {
                    at: door,
                    solid: false,
                },
            ],
        ),
        PhysicsCommand::EditTiles(
            ColliderId(1),
            vec![
                TileEdit {
                    at: door,
                    solid: false,
                },
                TileEdit {
                    at: door,
                    solid: true,
                },
            ],
        ),
        edit(tile(9, 9), false),
        PhysicsCommand::EditTiles(ColliderId(99), vec![]),
    ];
    for command in bad {
        assert!(state.stage(&config, &[command]).is_err());
        assert_eq!(state, before);
    }
}

#[test]
fn tile_occupancy_stays_inside_the_scene_extent_and_cell_limit() {
    let config = PhysicsConfig {
        limits: PhysicsLimits {
            max_tile_cells: 1,
            ..PhysicsConfig::default().limits
        },
        ..PhysicsConfig::default()
    };
    let far = TileCoord { x: 16_384, y: 0 };
    let setup = vec![
        PhysicsCommand::InsertBody(
            BodyId(1),
            BodyDef {
                kind: BodyKind::Static,
                pose: Pose::default(),
                velocity: Velocity::default(),
            },
        ),
        PhysicsCommand::InsertCollider(
            ColliderId(1),
            ColliderDef {
                body: BodyId(1),
                local_pose: LocalPose::default(),
                shape: ColliderShape::TileMap {
                    bounds: TileRect {
                        min: far,
                        size: [1, 1],
                    },
                    solid: vec![far],
                },
                filter: CollisionFilter::ALL,
                material: Material::default(),
                kind: ColliderKind::Solid,
            },
        ),
    ];
    assert!(CommandState::default().stage(&config, &setup).is_err());

    let too_wide = PhysicsCommand::InsertCollider(
        ColliderId(1),
        ColliderDef {
            body: BodyId(1),
            local_pose: LocalPose::default(),
            shape: ColliderShape::TileMap {
                bounds: TileRect {
                    min: tile(0, 0),
                    size: [2, 1],
                },
                solid: vec![],
            },
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    );
    assert!(
        CommandState::default()
            .stage(&config, &[setup[0].clone(), too_wide])
            .is_err()
    );

    let map = world::TileMap::new(1, 1, |_seed, _coord| {
        world::Chunk::filled(world::Tile::EMPTY)
    });
    let shape = tile_map_shape(
        &map,
        TileRect {
            min: tile(-2, -2),
            size: [2, 2],
        },
    );
    let ColliderShape::TileMap { solid, .. } = shape else {
        panic!("tile shape");
    };
    assert!(solid.is_empty());
    assert_eq!(v(2, 2).x, Fx::from_int(2));
}
