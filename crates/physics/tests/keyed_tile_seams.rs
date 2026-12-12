//! Test 9 (shapes and maps contract, fixed rule 7): adjacent tile colliders on a keyed body share
//! their seams, so a sliding box and a walking character cross them exactly as if the cells were
//! one map; different filters still meet at a real face, and game bodies keep today's rule.

use physics::keyed::{STREAM_BODY, chunk_tiles};
use physics::*;
use world::ChunkCoord;

const BOX_FILTER: CollisionFilter = CollisionFilter::ALL;
const OTHER: CollisionFilter = CollisionFilter {
    layers: 1,
    mask: u32::MAX,
};

fn backend() -> Box<dyn PhysicsBackend> {
    let factory = FixedFactory::default();
    let id = factory.id().clone();
    let mut registry = Registry::default();
    registry.register(id.clone(), &factory).unwrap();
    registry.create(&id, &PhysicsConfig::default()).unwrap()
}

fn half() -> Fx {
    Fx::ONE.div(Fx::from_int(2))
}

fn insert_body(id: BodyId, kind: BodyKind, x: Fx, y: Fx, velocity: Fx) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        id,
        BodyDef {
            kind,
            pose: Pose {
                position: WorldPos::from_units(x, y),
                rotation: Angle(0),
            },
            velocity: Velocity {
                linear: Vec2Fx::new(velocity, Fx::ZERO),
                angular: Fx::ZERO,
            },
        },
    )
}

fn cells(from: i32, to: i32) -> ColliderShape {
    ColliderShape::TileMap {
        bounds: TileRect {
            min: TileCoord { x: from, y: -1 },
            size: [(to - from) as u32, 1],
        },
        solid: (from..to).map(|x| TileCoord { x, y: -1 }).collect(),
    }
}

fn tiles(
    id: ColliderId,
    owner: BodyId,
    shape: ColliderShape,
    filter: CollisionFilter,
) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        id,
        ColliderDef {
            body: owner,
            local_pose: LocalPose::default(),
            shape,
            filter,
            material: Material {
                friction: Fx::ZERO,
                restitution: Fx::ZERO,
            },
            kind: ColliderKind::Solid,
        },
    )
}

/// The floor from x = -16 to 16, as one map or split at x = 0 into two maps.
#[derive(Clone, Copy)]
enum Floor {
    /// One map on the keyed stream body.
    Whole,
    /// Two keyed chunk maps on the stream body with equal filters.
    Keyed,
    /// Two keyed chunk maps on the stream body, the right one with another filter.
    KeyedOtherFilter,
    /// Two maps on a game body, as before this contract.
    Game,
}

fn floor(layout: Floor) -> Vec<PhysicsCommand> {
    let left = chunk_tiles(0, ChunkCoord { x: -1, y: -1 }).unwrap();
    let right = chunk_tiles(0, ChunkCoord { x: 0, y: -1 }).unwrap();
    let ground = |owner| insert_body(owner, BodyKind::Static, Fx::ZERO, Fx::ZERO, Fx::ZERO);
    match layout {
        Floor::Whole => vec![
            ground(STREAM_BODY),
            tiles(left, STREAM_BODY, cells(-16, 16), BOX_FILTER),
        ],
        Floor::Keyed | Floor::KeyedOtherFilter => {
            let filter = match layout {
                Floor::Keyed => BOX_FILTER,
                _ => OTHER,
            };
            vec![
                ground(STREAM_BODY),
                tiles(left, STREAM_BODY, cells(-16, 0), BOX_FILTER),
                tiles(right, STREAM_BODY, cells(0, 16), filter),
            ]
        }
        Floor::Game => vec![
            ground(BodyId(10)),
            // The right map gets the lower ID, as the keyed chunk IDs order them (x = 0 encodes
            // below x = -1), so the solver meets the contacts in the same order.
            tiles(ColliderId(10), BodyId(10), cells(0, 16), BOX_FILTER),
            tiles(ColliderId(11), BodyId(10), cells(-16, 0), BOX_FILTER),
        ],
    }
}

/// A unit box at x = -3 whose bottom is `lift` above the floor.
fn mover(kind: BodyKind, velocity: Fx, lift: Fx) -> Vec<PhysicsCommand> {
    let y = half().add(lift);
    vec![
        insert_body(BodyId(1), kind, Fx::from_int(-3), y, velocity),
        PhysicsCommand::InsertCollider(
            ColliderId(1),
            ColliderDef {
                body: BodyId(1),
                local_pose: LocalPose::default(),
                shape: ColliderShape::Convex(ConvexShape::Box {
                    half_extents: Vec2Fx::new(half(), half()),
                }),
                filter: BOX_FILTER,
                material: Material {
                    friction: Fx::ZERO,
                    restitution: Fx::ZERO,
                },
                kind: ColliderKind::Solid,
            },
        ),
    ]
}

/// A dynamic box pushed right across the seam: its pose and velocity every tick.
fn slide(layout: Floor) -> Vec<BodyState> {
    let mut world = backend();
    let kind = BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd: false,
        can_sleep: false,
    };
    // Slightly sunk into the floor, so its lower corners press on the seam.
    let mut setup = mover(kind, Fx::from_int(6), Fx(-64));
    setup.extend(floor(layout));
    world.step(&setup).unwrap();
    (0..90)
        .map(|_| {
            world.step(&[]).unwrap();
            world.body(BodyId(1)).unwrap()
        })
        .collect()
}

/// A character walking right across the seam through `move_character` on the staged topology:
/// each tick's motion (the ground collider's ID differs between layouts by design).
fn walk(layout: Floor) -> Vec<Vec2Fx> {
    let config = PhysicsConfig::default();
    // Resting at its skin above the floor.
    let mut setup = mover(BodyKind::Kinematic, Fx::ZERO, Fx(64));
    setup.extend(floor(layout));
    let mut state = CommandState::default()
        .stage(&config, &setup)
        .unwrap()
        .state;
    let request = CharacterMove {
        collider: ColliderId(1),
        delta: Vec2Fx::new(Fx(16_384), Fx(-4_096)),
        skin: Fx(64),
        min_ground_dot: Fx(46_341),
        max_step_height: Fx::ZERO,
        min_step_depth: Fx::ZERO,
        snap_down: Fx(8_192),
        drop_through: None,
    };
    (0..24)
        .map(|_| {
            let result = move_character(&config, &state, &request).unwrap();
            let mut pose = state.body(BodyId(1)).unwrap().pose;
            pose.position = pose.position.offset(result.moved);
            state.commit_pose(&config, BodyId(1), pose).unwrap();
            result.moved
        })
        .collect()
}

#[test]
fn keyed_tile_colliders_share_seams() {
    // The box crosses x = 0 and keeps its speed, exactly as over one map.
    let whole = slide(Floor::Whole);
    let config = PhysicsConfig::default();
    let end = config
        .relative_raw(whole.last().unwrap().pose.position)
        .unwrap();
    assert!(end[0] > 2 * i64::from(Fx::ONE.raw()), "{end:?}");
    assert_eq!(slide(Floor::Keyed), whole);
    for state in &whole {
        assert!(state.velocity.linear.x > Fx::from_int(5), "{state:?}");
    }
    // Different filters, and game bodies, keep the seam a real face.
    let game = slide(Floor::Game);
    assert_ne!(game, whole);
    assert_eq!(slide(Floor::KeyedOtherFilter), game);

    // The character walks across the seam exactly as over one map.
    let whole = walk(Floor::Whole);
    assert_eq!(walk(Floor::Keyed), whole);
    for moved in &whole {
        assert_eq!(moved.x, Fx(16_384), "{moved:?}");
    }
    // A character resting at its skin meets a seam's corner only along the floor's normal, so
    // here the old rule happens to give the same walk; the layouts must still agree.
    assert_eq!(walk(Floor::Game), whole);
    assert_eq!(walk(Floor::KeyedOtherFilter), whole);
}
